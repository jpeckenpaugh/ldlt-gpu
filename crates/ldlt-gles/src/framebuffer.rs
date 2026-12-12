//! Framebuffer attachments, clear, readback, blit and invalidate.

use alloc::vec::Vec;

use crate::texture::{clear_color_bytes, decode_texel, encode_texel, floor_f32};
use crate::{BlitMask, ClearMask, Context, Error, Filter, Format, InvalidateMask};

fn checked_pixel_count(width: u32, height: u32) -> Option<usize> {
    (width as usize).checked_mul(height as usize)
}

impl Context {
    /// Clear the bound framebuffer. The colour is interpreted as linear RGBA
    /// and encoded appropriately for every selected colour attachment.
    ///
    /// Colour clears respect [`Context::draw_buffers`]; depth and stencil clears
    /// affect the attached depth/stencil storage (texture or implicit).
    pub fn clear(
        &mut self,
        mask: ClearMask,
        color: [f32; 4],
        depth: f32,
        stencil: u8,
    ) -> Result<(), Error> {
        let fbi = self.bound_framebuffer.0 as usize;
        if fbi >= self.framebuffers.len() {
            return Err(Error::InvalidHandle);
        }
        let mut bytes_written: u64 = 0;
        if fbi == 0 {
            let fb = self.framebuffers.get_mut(0).ok_or(Error::InvalidHandle)?;
            if mask.color && self.draw_buffers[0] {
                let mut pixel = [0u8; 4];
                clear_color_bytes(Format::Rgba8, color, &mut pixel);
                for chunk in fb.surface.as_chunks_mut::<4>().0 {
                    chunk.copy_from_slice(&pixel);
                }
                bytes_written += fb.surface.len() as u64;
            }
            if mask.depth {
                fb.depth.fill(depth);
                bytes_written += (fb.depth.len() * 4) as u64;
            }
            if mask.stencil {
                fb.stencil.fill(stencil);
                bytes_written += fb.stencil.len() as u64;
            }
        } else {
            let depth_attachment = self.framebuffers[fbi].depth_attachment;
            {
                let (framebuffers, textures) = (&mut self.framebuffers, &mut self.textures);
                let fb = framebuffers.get_mut(fbi).ok_or(Error::InvalidHandle)?;
                if mask.color {
                    for (i, slot) in fb.attachments.iter().enumerate() {
                        if !self.draw_buffers[i] {
                            continue;
                        }
                        if let Some(slot) = slot {
                            let texture = textures
                                .get_mut(slot.texture.0 as usize)
                                .ok_or(Error::InvalidHandle)?;
                            if !texture.format.is_color() || slot.layer >= texture.layers {
                                return Err(Error::IncompleteFramebuffer);
                            }
                            let bpp = texture.format.bytes_per_pixel();
                            let mut pixel = [0u8; 4];
                            clear_color_bytes(texture.format, color, &mut pixel);
                            let layer_len = texture.layer_len();
                            let start = slot.layer as usize * layer_len;
                            let end = start
                                .checked_add(layer_len)
                                .ok_or(Error::IncompleteFramebuffer)?;
                            if end > texture.pixels.len() {
                                return Err(Error::IncompleteFramebuffer);
                            }
                            let mut offset = start;
                            while offset + bpp <= end {
                                texture.pixels[offset..offset + bpp].copy_from_slice(&pixel[..bpp]);
                                offset += bpp;
                            }
                            bytes_written += layer_len as u64;
                        }
                    }
                }
            }
            if mask.depth || mask.stencil {
                if let Some(attachment) = depth_attachment {
                    let texture = self
                        .textures
                        .get_mut(attachment.texture.0 as usize)
                        .ok_or(Error::InvalidHandle)?;
                    let pixels = checked_pixel_count(texture.width, texture.height)
                        .ok_or(Error::IncompleteFramebuffer)?;
                    let start = attachment.layer as usize * pixels;
                    let end = start
                        .checked_add(pixels)
                        .ok_or(Error::IncompleteFramebuffer)?;
                    if end > texture.depth.len() {
                        return Err(Error::IncompleteFramebuffer);
                    }
                    if mask.depth {
                        texture.depth[start..end].fill(depth);
                        bytes_written += (pixels * 4) as u64;
                    }
                    if mask.stencil && texture.format.has_stencil() {
                        texture.stencil[start..end].fill(stencil);
                        bytes_written += pixels as u64;
                    }
                    if mask.stencil && !texture.format.has_stencil() {
                        let fb = self.framebuffers.get_mut(fbi).ok_or(Error::InvalidHandle)?;
                        fb.stencil.fill(stencil);
                        bytes_written += fb.stencil.len() as u64;
                    }
                } else {
                    let fb = self.framebuffers.get_mut(fbi).ok_or(Error::InvalidHandle)?;
                    if mask.depth {
                        fb.depth.fill(depth);
                        bytes_written += (fb.depth.len() * 4) as u64;
                    }
                    if mask.stencil {
                        fb.stencil.fill(stencil);
                        bytes_written += fb.stencil.len() as u64;
                    }
                }
            }
        }
        self.counters.bytes_written += bytes_written;
        self.counters.simulated_cycles += 1 + bytes_written.div_ceil(4);
        Ok(())
    }

    /// Deterministically discard the contents of selected attachments.
    ///
    /// Unlike an ES driver, invalidation has defined contents: colour bytes are
    /// zeroed, depth becomes `1.0` and stencil becomes `0`. Counters are not
    /// changed because invalidation is not a render or transfer operation.
    pub fn invalidate_framebuffer(&mut self, mask: InvalidateMask) -> Result<(), Error> {
        let fbi = self.bound_framebuffer.0 as usize;
        if fbi >= self.framebuffers.len() {
            return Err(Error::InvalidHandle);
        }
        if fbi == 0 {
            let fb = self.framebuffers.get_mut(0).ok_or(Error::InvalidHandle)?;
            if mask.color {
                fb.surface.fill(0);
            }
            if mask.depth {
                fb.depth.fill(1.0);
            }
            if mask.stencil {
                fb.stencil.fill(0);
            }
            return Ok(());
        }
        let depth_attachment = self.framebuffers[fbi].depth_attachment;
        let attachments = self.framebuffers[fbi].attachments;
        if mask.color {
            for slot in attachments.iter().flatten() {
                let texture = self
                    .textures
                    .get_mut(slot.texture.0 as usize)
                    .ok_or(Error::InvalidHandle)?;
                let layer_len = texture.layer_len();
                let start = slot.layer as usize * layer_len;
                let end = start
                    .checked_add(layer_len)
                    .ok_or(Error::IncompleteFramebuffer)?;
                if end > texture.pixels.len() {
                    return Err(Error::IncompleteFramebuffer);
                }
                texture.pixels[start..end].fill(0);
            }
        }
        if mask.depth || mask.stencil {
            if let Some(attachment) = depth_attachment {
                let texture = self
                    .textures
                    .get_mut(attachment.texture.0 as usize)
                    .ok_or(Error::InvalidHandle)?;
                let pixels = checked_pixel_count(texture.width, texture.height)
                    .ok_or(Error::IncompleteFramebuffer)?;
                let start = attachment.layer as usize * pixels;
                let end = start
                    .checked_add(pixels)
                    .ok_or(Error::IncompleteFramebuffer)?;
                if end > texture.depth.len() {
                    return Err(Error::IncompleteFramebuffer);
                }
                if mask.depth {
                    texture.depth[start..end].fill(1.0);
                }
                if mask.stencil && texture.format.has_stencil() {
                    if end > texture.stencil.len() {
                        return Err(Error::IncompleteFramebuffer);
                    }
                    texture.stencil[start..end].fill(0);
                }
                if mask.stencil && !texture.format.has_stencil() {
                    let fb = self.framebuffers.get_mut(fbi).ok_or(Error::InvalidHandle)?;
                    fb.stencil.fill(0);
                }
            } else {
                let fb = self.framebuffers.get_mut(fbi).ok_or(Error::InvalidHandle)?;
                if mask.depth {
                    fb.depth.fill(1.0);
                }
                if mask.stencil {
                    fb.stencil.fill(0);
                }
            }
        }
        Ok(())
    }

    /// Read tightly packed RGBA8 from colour attachment 0 of the bound
    /// framebuffer, with a top-left origin. `R8`/`RG8` sources are expanded
    /// with zeroes and an opaque alpha. `RGBA8`/`RGBA8_SRGB` bytes are copied
    /// exactly (sRGB sources therefore return encoded bytes).
    pub fn read_pixels(&self, x: u32, y: u32, w: u32, h: u32, out: &mut [u8]) -> Result<(), Error> {
        if w == 0 || h == 0 {
            return Err(Error::InvalidDimensions);
        }
        let needed = (w as usize)
            .checked_mul(h as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or(Error::InvalidDimensions)?;
        if out.len() < needed {
            return Err(Error::InvalidSubImage);
        }
        let fbi = self.bound_framebuffer.0 as usize;
        let fb = self.framebuffers.get(fbi).ok_or(Error::InvalidHandle)?;
        let (source_w, source_h, source_format, source_pixels, layer_len, layer) = if fbi == 0 {
            (
                fb.width,
                fb.height,
                Format::Rgba8,
                fb.surface.as_slice(),
                0usize,
                0u32,
            )
        } else {
            let attachment = fb
                .attachments
                .iter()
                .flatten()
                .next()
                .copied()
                .ok_or(Error::IncompleteFramebuffer)?;
            let texture = self
                .textures
                .get(attachment.texture.0 as usize)
                .ok_or(Error::InvalidHandle)?;
            if attachment.layer >= texture.layers {
                return Err(Error::InvalidParameter);
            }
            (
                texture.width,
                texture.height,
                texture.format,
                texture.pixels.as_slice(),
                texture.layer_len(),
                attachment.layer,
            )
        };
        if x.checked_add(w).is_none_or(|end| end > source_w)
            || y.checked_add(h).is_none_or(|end| end > source_h)
        {
            return Err(Error::InvalidSubImage);
        }
        let bpp = source_format.bytes_per_pixel();
        let row_bytes = (w as usize)
            .checked_mul(bpp)
            .ok_or(Error::InvalidSubImage)?;
        let stride = (source_w as usize)
            .checked_mul(bpp)
            .ok_or(Error::InvalidSubImage)?;
        let layer_offset = (layer as usize)
            .checked_mul(layer_len)
            .ok_or(Error::IncompleteFramebuffer)?;
        for line in 0..h as usize {
            let src = layer_offset
                .checked_add((y as usize + line) * stride)
                .and_then(|value| value.checked_add(x as usize * bpp))
                .ok_or(Error::InvalidSubImage)?;
            let src_end = src.checked_add(row_bytes).ok_or(Error::InvalidSubImage)?;
            if src_end > source_pixels.len() {
                return Err(Error::InvalidSubImage);
            }
            let dst = line * (w as usize * 4);
            if bpp == 4 && source_format.color_channels() == 4 {
                out[dst..dst + w as usize * 4].copy_from_slice(&source_pixels[src..src_end]);
            } else {
                for col in 0..w as usize {
                    let offset = col * bpp;
                    let texel = decode_texel(
                        source_format,
                        &source_pixels[src + offset..src + offset + bpp],
                    );
                    let dst_offset = dst + col * 4;
                    for (channel, value) in texel.iter().enumerate() {
                        out[dst_offset + channel] =
                            crate::texture::encode_byte(Format::Rgba8, channel, *value);
                    }
                }
            }
        }
        Ok(())
    }

    /// Read the bound framebuffer depth buffer as `f32` values in `0..=1`,
    /// top-left origin. Reads either an implicit buffer or a depth texture
    /// attachment.
    pub fn read_depth_pixels(
        &self,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        out: &mut [f32],
    ) -> Result<(), Error> {
        if w == 0 || h == 0 {
            return Err(Error::InvalidDimensions);
        }
        let needed = (w as usize)
            .checked_mul(h as usize)
            .ok_or(Error::InvalidDimensions)?;
        if out.len() < needed {
            return Err(Error::InvalidSubImage);
        }
        let fbi = self.bound_framebuffer.0 as usize;
        let fb = self.framebuffers.get(fbi).ok_or(Error::InvalidHandle)?;
        let (width, height, layer_offset) = if fbi == 0 {
            (fb.width, fb.height, 0usize)
        } else if let Some(attachment) = fb.depth_attachment {
            let texture = self
                .textures
                .get(attachment.texture.0 as usize)
                .ok_or(Error::InvalidHandle)?;
            if attachment.layer >= texture.layers {
                return Err(Error::InvalidParameter);
            }
            (
                texture.width,
                texture.height,
                attachment.layer as usize * texture.width as usize * texture.height as usize,
            )
        } else {
            (fb.width, fb.height, 0usize)
        };
        if x.checked_add(w).is_none_or(|end| end > width)
            || y.checked_add(h).is_none_or(|end| end > height)
        {
            return Err(Error::InvalidSubImage);
        }
        let source = if fbi == 0 || fb.depth_attachment.is_none() {
            fb.depth.as_slice()
        } else {
            let attachment = fb.depth_attachment.ok_or(Error::IncompleteFramebuffer)?;
            self.textures
                .get(attachment.texture.0 as usize)
                .ok_or(Error::InvalidHandle)?
                .depth
                .as_slice()
        };
        for line in 0..h as usize {
            let src = layer_offset + (y as usize + line) * width as usize + x as usize;
            let dst = line * w as usize;
            let src_end = src.checked_add(w as usize).ok_or(Error::InvalidSubImage)?;
            if src_end > source.len() {
                return Err(Error::InvalidSubImage);
            }
            out[dst..dst + w as usize].copy_from_slice(&source[src..src_end]);
        }
        Ok(())
    }

    /// Read the bound framebuffer stencil buffer, top-left origin. Depth-only
    /// attachments fall back to the framebuffer's implicit stencil storage.
    pub fn read_stencil_pixels(
        &self,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        out: &mut [u8],
    ) -> Result<(), Error> {
        if w == 0 || h == 0 {
            return Err(Error::InvalidDimensions);
        }
        let needed = (w as usize)
            .checked_mul(h as usize)
            .ok_or(Error::InvalidDimensions)?;
        if out.len() < needed {
            return Err(Error::InvalidSubImage);
        }
        let fbi = self.bound_framebuffer.0 as usize;
        let fb = self.framebuffers.get(fbi).ok_or(Error::InvalidHandle)?;
        let (width, height, layer_offset, has_texture_stencil) = if fbi == 0 {
            (fb.width, fb.height, 0usize, false)
        } else if let Some(attachment) = fb.depth_attachment {
            let texture = self
                .textures
                .get(attachment.texture.0 as usize)
                .ok_or(Error::InvalidHandle)?;
            if attachment.layer >= texture.layers {
                return Err(Error::InvalidParameter);
            }
            (
                texture.width,
                texture.height,
                attachment.layer as usize * texture.width as usize * texture.height as usize,
                texture.format.has_stencil(),
            )
        } else {
            (fb.width, fb.height, 0usize, false)
        };
        if x.checked_add(w).is_none_or(|end| end > width)
            || y.checked_add(h).is_none_or(|end| end > height)
        {
            return Err(Error::InvalidSubImage);
        }
        let source = if has_texture_stencil {
            let attachment = fb.depth_attachment.ok_or(Error::IncompleteFramebuffer)?;
            self.textures
                .get(attachment.texture.0 as usize)
                .ok_or(Error::InvalidHandle)?
                .stencil
                .as_slice()
        } else {
            fb.stencil.as_slice()
        };
        for line in 0..h as usize {
            let src = layer_offset + (y as usize + line) * width as usize + x as usize;
            let dst = line * w as usize;
            let src_end = src.checked_add(w as usize).ok_or(Error::InvalidSubImage)?;
            if src_end > source.len() {
                return Err(Error::InvalidSubImage);
            }
            out[dst..dst + w as usize].copy_from_slice(&source[src..src_end]);
        }
        Ok(())
    }
}

impl Context {
    fn source_color_pixel(&self, fbi: usize, x: i32, y: i32) -> Result<[f32; 4], Error> {
        let fb = self.framebuffers.get(fbi).ok_or(Error::InvalidHandle)?;
        let x = x.clamp(0, fb.width as i32 - 1) as usize;
        let y = y.clamp(0, fb.height as i32 - 1) as usize;
        if fbi == 0 {
            let index = (y * fb.width as usize + x) * 4;
            return Ok(decode_texel(Format::Rgba8, &fb.surface[index..index + 4]));
        }
        let attachment = fb
            .attachments
            .iter()
            .flatten()
            .next()
            .copied()
            .ok_or(Error::IncompleteFramebuffer)?;
        let texture = self
            .textures
            .get(attachment.texture.0 as usize)
            .ok_or(Error::InvalidHandle)?;
        let bpp = texture.format.bytes_per_pixel();
        let layer_len = texture.layer_len();
        let index = attachment.layer as usize * layer_len + (y * texture.width as usize + x) * bpp;
        Ok(decode_texel(
            texture.format,
            &texture.pixels[index..index + bpp],
        ))
    }

    fn source_depth_pixel(&self, fbi: usize, x: i32, y: i32) -> Result<f32, Error> {
        let fb = self.framebuffers.get(fbi).ok_or(Error::InvalidHandle)?;
        let (width, height, layer_offset) = if fbi == 0 {
            (fb.width, fb.height, 0usize)
        } else if let Some(attachment) = fb.depth_attachment {
            let texture = self
                .textures
                .get(attachment.texture.0 as usize)
                .ok_or(Error::InvalidHandle)?;
            (
                texture.width,
                texture.height,
                attachment.layer as usize * texture.width as usize * texture.height as usize,
            )
        } else {
            (fb.width, fb.height, 0usize)
        };
        let x = x.clamp(0, width as i32 - 1) as usize;
        let y = y.clamp(0, height as i32 - 1) as usize;
        let index = layer_offset + y * width as usize + x;
        if fbi == 0 || fb.depth_attachment.is_none() {
            fb.depth
                .get(index)
                .copied()
                .ok_or(Error::IncompleteFramebuffer)
        } else {
            let attachment = fb.depth_attachment.ok_or(Error::IncompleteFramebuffer)?;
            self.textures
                .get(attachment.texture.0 as usize)
                .ok_or(Error::InvalidHandle)?
                .depth
                .get(index)
                .copied()
                .ok_or(Error::IncompleteFramebuffer)
        }
    }

    fn source_stencil_pixel(&self, fbi: usize, x: i32, y: i32) -> Result<u8, Error> {
        let fb = self.framebuffers.get(fbi).ok_or(Error::InvalidHandle)?;
        let (width, height, layer_offset, texture_stencil) = if fbi == 0 {
            (fb.width, fb.height, 0usize, false)
        } else if let Some(attachment) = fb.depth_attachment {
            let texture = self
                .textures
                .get(attachment.texture.0 as usize)
                .ok_or(Error::InvalidHandle)?;
            (
                texture.width,
                texture.height,
                attachment.layer as usize * texture.width as usize * texture.height as usize,
                texture.format.has_stencil(),
            )
        } else {
            (fb.width, fb.height, 0usize, false)
        };
        let x = x.clamp(0, width as i32 - 1) as usize;
        let y = y.clamp(0, height as i32 - 1) as usize;
        let index = layer_offset + y * width as usize + x;
        if texture_stencil {
            let attachment = fb.depth_attachment.ok_or(Error::IncompleteFramebuffer)?;
            self.textures
                .get(attachment.texture.0 as usize)
                .ok_or(Error::InvalidHandle)?
                .stencil
                .get(index)
                .copied()
                .ok_or(Error::IncompleteFramebuffer)
        } else {
            fb.stencil
                .get(index)
                .copied()
                .ok_or(Error::IncompleteFramebuffer)
        }
    }

    fn destination_color_pixel(
        &mut self,
        fbi: usize,
        x: usize,
        y: usize,
        value: [f32; 4],
    ) -> Result<u64, Error> {
        let mut written = 0u64;
        if fbi == 0 {
            if !self.draw_buffers[0] {
                return Ok(0);
            }
            let fb = self.framebuffers.get_mut(0).ok_or(Error::InvalidHandle)?;
            let index = (y * fb.width as usize + x) * 4;
            let end = index.checked_add(4).ok_or(Error::IncompleteFramebuffer)?;
            if end > fb.surface.len() {
                return Err(Error::IncompleteFramebuffer);
            }
            encode_texel(Format::Rgba8, value, &mut fb.surface[index..end]);
            written += 4;
            return Ok(written);
        }
        let attachments = self.framebuffers[fbi].attachments;
        for (i, slot) in attachments.iter().enumerate() {
            if !self.draw_buffers[i] {
                continue;
            }
            let Some(slot) = slot else { continue };
            let texture = self
                .textures
                .get_mut(slot.texture.0 as usize)
                .ok_or(Error::InvalidHandle)?;
            let bpp = texture.format.bytes_per_pixel();
            let layer_len = texture.layer_len();
            let index = (slot.layer as usize * layer_len)
                .checked_add((y * texture.width as usize + x) * bpp)
                .ok_or(Error::IncompleteFramebuffer)?;
            let end = index.checked_add(bpp).ok_or(Error::IncompleteFramebuffer)?;
            if end > texture.pixels.len() {
                return Err(Error::IncompleteFramebuffer);
            }
            encode_texel(texture.format, value, &mut texture.pixels[index..end]);
            written += bpp as u64;
        }
        Ok(written)
    }

    fn destination_depth_pixel(
        &mut self,
        fbi: usize,
        x: usize,
        y: usize,
        value: f32,
    ) -> Result<(), Error> {
        let fb = self.framebuffers.get(fbi).ok_or(Error::InvalidHandle)?;
        if fbi == 0 || fb.depth_attachment.is_none() {
            let fb = self.framebuffers.get_mut(fbi).ok_or(Error::InvalidHandle)?;
            let index = y * fb.width as usize + x;
            let slot = fb
                .depth
                .get_mut(index)
                .ok_or(Error::IncompleteFramebuffer)?;
            *slot = value;
        } else {
            let attachment = fb.depth_attachment.ok_or(Error::IncompleteFramebuffer)?;
            let texture = self
                .textures
                .get_mut(attachment.texture.0 as usize)
                .ok_or(Error::InvalidHandle)?;
            let pixels = texture.width as usize * texture.height as usize;
            let index = attachment.layer as usize * pixels + y * texture.width as usize + x;
            let slot = texture
                .depth
                .get_mut(index)
                .ok_or(Error::IncompleteFramebuffer)?;
            *slot = value;
        }
        Ok(())
    }

    fn destination_stencil_pixel(
        &mut self,
        fbi: usize,
        x: usize,
        y: usize,
        value: u8,
    ) -> Result<(), Error> {
        let fb = self.framebuffers.get(fbi).ok_or(Error::InvalidHandle)?;
        if fbi != 0 {
            if let Some(attachment) = fb.depth_attachment {
                let texture = self
                    .textures
                    .get(attachment.texture.0 as usize)
                    .ok_or(Error::InvalidHandle)?;
                if texture.format.has_stencil() {
                    let pixels = texture.width as usize * texture.height as usize;
                    let index = attachment.layer as usize * pixels + y * texture.width as usize + x;
                    let texture = self
                        .textures
                        .get_mut(attachment.texture.0 as usize)
                        .ok_or(Error::InvalidHandle)?;
                    let slot = texture
                        .stencil
                        .get_mut(index)
                        .ok_or(Error::IncompleteFramebuffer)?;
                    *slot = value;
                    return Ok(());
                }
            }
        }
        let fb = self.framebuffers.get_mut(fbi).ok_or(Error::InvalidHandle)?;
        let index = y * fb.width as usize + x;
        let slot = fb
            .stencil
            .get_mut(index)
            .ok_or(Error::IncompleteFramebuffer)?;
        *slot = value;
        Ok(())
    }
}

impl Context {
    /// Copy a rectangle from `src` into the bound framebuffer.
    ///
    /// `src_rect`/`dst_rect` are `[x, y, width, height]` in top-left pixels.
    /// Destination pixels outside the target are skipped; source coordinates
    /// are clamped to the source framebuffer. `Filter::Nearest` copies the
    /// nearest texel; `Filter::Linear` bilinearly samples colour. Depth and
    /// stencil blits require nearest filtering and are supported where both
    /// sides expose the attachment.
    pub fn blit_framebuffer(
        &mut self,
        src: crate::FramebufferId,
        src_rect: [i32; 4],
        dst_rect: [i32; 4],
        mask: BlitMask,
        filter: Filter,
    ) -> Result<(), Error> {
        let src_index = src.0 as usize;
        if src_index >= self.framebuffers.len() {
            return Err(Error::InvalidHandle);
        }
        let dst_index = self.bound_framebuffer.0 as usize;
        if dst_index >= self.framebuffers.len() {
            return Err(Error::InvalidHandle);
        }
        let dst_width = self.framebuffers[dst_index].width;
        let dst_height = self.framebuffers[dst_index].height;
        let [src_x, src_y, src_w, src_h] = src_rect;
        let [dst_x, dst_y, dst_w, dst_h] = dst_rect;
        if src_w <= 0 || src_h <= 0 || dst_w <= 0 || dst_h <= 0 {
            return Ok(());
        }
        if (mask.depth || mask.stencil) && filter != Filter::Nearest {
            return Err(Error::InvalidParameter);
        }
        let src_width = self.framebuffers[src_index].width as i32;
        let src_height = self.framebuffers[src_index].height as i32;
        if src_width <= 0 || src_height <= 0 {
            return Ok(());
        }
        let x_start = dst_x.max(0);
        let y_start = dst_y.max(0);
        let x_end = (dst_x + dst_w).min(dst_width as i32);
        let y_end = (dst_y + dst_h).min(dst_height as i32);
        if x_start >= x_end || y_start >= y_end {
            return Ok(());
        }
        if mask.stencil {
            let source_has = src_index == 0
                || self.framebuffers[src_index]
                    .depth_attachment
                    .is_some_and(|att| {
                        self.textures
                            .get(att.texture.0 as usize)
                            .is_some_and(|texture| texture.format.has_stencil())
                    })
                || self.framebuffers[src_index].depth_attachment.is_none();
            let dest_has = dst_index == 0
                || self.framebuffers[dst_index]
                    .depth_attachment
                    .is_some_and(|att| {
                        self.textures
                            .get(att.texture.0 as usize)
                            .is_some_and(|texture| texture.format.has_stencil())
                    })
                || self.framebuffers[dst_index].depth_attachment.is_none();
            if !source_has || !dest_has {
                return Err(Error::InvalidParameter);
            }
        }

        let pixel_count = (x_end - x_start) as usize * (y_end - y_start) as usize;
        let mut colors = Vec::with_capacity(if mask.color { pixel_count } else { 0 });
        let mut depths = Vec::with_capacity(if mask.depth { pixel_count } else { 0 });
        let mut stencils = Vec::with_capacity(if mask.stencil { pixel_count } else { 0 });
        for y in y_start..y_end {
            for x in x_start..x_end {
                let tx = (x - dst_x) as f32 / dst_w as f32;
                let ty = (y - dst_y) as f32 / dst_h as f32;
                let sx = src_x as f32 + tx * src_w as f32;
                let sy = src_y as f32 + ty * src_h as f32;
                if mask.color {
                    let value = if filter == Filter::Nearest {
                        let px = (floor_f32(sx) as i32).clamp(0, src_width - 1);
                        let py = (floor_f32(sy) as i32).clamp(0, src_height - 1);
                        self.source_color_pixel(src_index, px, py)?
                    } else {
                        let fx = (sx - 0.5).clamp(-1.0, src_width as f32);
                        let fy = (sy - 0.5).clamp(-1.0, src_height as f32);
                        let x0 = floor_f32(fx) as i32;
                        let y0 = floor_f32(fy) as i32;
                        let ax = fx - x0 as f32;
                        let ay = fy - y0 as f32;
                        let c00 = self.source_color_pixel(src_index, x0, y0)?;
                        let c10 = self.source_color_pixel(src_index, x0 + 1, y0)?;
                        let c01 = self.source_color_pixel(src_index, x0, y0 + 1)?;
                        let c11 = self.source_color_pixel(src_index, x0 + 1, y0 + 1)?;
                        let mut out = [0.0f32; 4];
                        for (channel, value) in out.iter_mut().enumerate() {
                            let top = c00[channel] * (1.0 - ax) + c10[channel] * ax;
                            let bottom = c01[channel] * (1.0 - ax) + c11[channel] * ax;
                            *value = top * (1.0 - ay) + bottom * ay;
                        }
                        out
                    };
                    colors.push(value);
                }
                if mask.depth {
                    let px = (floor_f32(sx) as i32).clamp(0, src_width - 1);
                    let py = (floor_f32(sy) as i32).clamp(0, src_height - 1);
                    depths.push(self.source_depth_pixel(src_index, px, py)?);
                }
                if mask.stencil {
                    let px = (floor_f32(sx) as i32).clamp(0, src_width - 1);
                    let py = (floor_f32(sy) as i32).clamp(0, src_height - 1);
                    stencils.push(self.source_stencil_pixel(src_index, px, py)?);
                }
            }
        }

        let mut bytes_written = 0u64;
        let mut index = 0usize;
        for y in y_start..y_end {
            for x in x_start..x_end {
                if mask.color {
                    bytes_written += self.destination_color_pixel(
                        dst_index,
                        x as usize,
                        y as usize,
                        colors[index],
                    )?;
                }
                if mask.depth {
                    self.destination_depth_pixel(dst_index, x as usize, y as usize, depths[index])?;
                    bytes_written += 4;
                }
                if mask.stencil {
                    self.destination_stencil_pixel(
                        dst_index,
                        x as usize,
                        y as usize,
                        stencils[index],
                    )?;
                    bytes_written += 1;
                }
                index += 1;
            }
        }
        self.counters.bytes_written += bytes_written;
        self.counters.simulated_cycles += 1 + bytes_written.div_ceil(4);
        Ok(())
    }
}
