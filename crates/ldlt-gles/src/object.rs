//! Object storage: buffers, vertex arrays, textures and framebuffers.

use alloc::vec;
use alloc::vec::Vec;

use crate::{BufferId, Error, Filter, Format, TextureId, Usage, Wrap};

pub(crate) struct Buffer {
    pub(crate) data: Vec<u8>,
    pub(crate) usage: Usage,
}

#[derive(Clone, Copy)]
pub(crate) struct VertexAttrib {
    pub(crate) buffer: BufferId,
    pub(crate) size: u32,
    pub(crate) stride: u32,
    pub(crate) offset: u32,
    pub(crate) divisor: u32,
}

pub(crate) struct Vao {
    pub(crate) attribs: Vec<Option<VertexAttrib>>,
}

impl Vao {
    pub(crate) fn new() -> Self {
        Vao {
            attribs: vec![None; 16],
        }
    }
}

/// One allocated level above level zero of a colour texture.
pub(crate) struct MipLevel {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) pixels: Vec<u8>,
}

pub(crate) struct Texture {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) layers: u32,
    pub(crate) format: Format,
    pub(crate) min_filter: Filter,
    pub(crate) mag_filter: Filter,
    pub(crate) wrap: Wrap,
    /// Level-zero storage for colour formats.
    pub(crate) pixels: Vec<u8>,
    /// Levels `1..level_count`, allocated by the `*_levels` constructors and
    /// filled by [`crate::Context::generate_mipmap`].
    pub(crate) mips: Vec<MipLevel>,
    /// Depth storage for depth formats; always level zero.
    pub(crate) depth: Vec<f32>,
    /// Stencil storage for `Rgba`-style depth/stencil formats; always level
    /// zero.
    pub(crate) stencil: Vec<u8>,
}

impl Texture {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        width: u32,
        height: u32,
        layers: u32,
        format: Format,
        levels: u32,
        min_filter: Filter,
        mag_filter: Filter,
        wrap: Wrap,
    ) -> Self {
        let level_count = levels.max(1).min(max_level_count(width, height));
        let mut mips = Vec::new();
        if format.is_color() {
            for level in 1..level_count {
                let (w, h) = mip_dimensions(width, height, level);
                let len = storage_len(w, h, layers, format);
                mips.push(MipLevel {
                    width: w,
                    height: h,
                    pixels: vec![0u8; len],
                });
            }
        }
        let pixels = if format.is_color() {
            vec![0u8; storage_len(width, height, layers, format)]
        } else {
            Vec::new()
        };
        let depth = if format.is_depth() {
            vec![
                1.0f32;
                (width as usize)
                    .saturating_mul(height as usize)
                    .saturating_mul(layers as usize)
            ]
        } else {
            Vec::new()
        };
        let stencil = if format.has_stencil() {
            vec![
                0u8;
                (width as usize)
                    .saturating_mul(height as usize)
                    .saturating_mul(layers as usize)
            ]
        } else {
            Vec::new()
        };
        Texture {
            width,
            height,
            layers,
            format,
            min_filter,
            mag_filter,
            wrap,
            pixels,
            mips,
            depth,
            stencil,
        }
    }

    pub(crate) fn level_count(&self) -> u32 {
        if self.format.is_color() {
            1 + self.mips.len() as u32
        } else {
            1
        }
    }

    /// Dimensions of an allocated level, or `None` if the level is absent.
    pub(crate) fn level_dimensions(&self, level: u32) -> Option<(u32, u32)> {
        if !self.format.is_color() {
            return if level == 0 {
                Some((self.width, self.height))
            } else {
                None
            };
        }
        if level == 0 {
            return Some((self.width, self.height));
        }
        self.mips
            .get(level as usize - 1)
            .map(|mip| (mip.width, mip.height))
    }

    pub(crate) fn level_pixels(&self, level: u32) -> Option<&[u8]> {
        if !self.format.is_color() || level >= self.level_count() {
            return None;
        }
        if level == 0 {
            Some(&self.pixels)
        } else {
            self.mips
                .get(level as usize - 1)
                .map(|mip| mip.pixels.as_slice())
        }
    }

    pub(crate) fn level_pixels_mut(&mut self, level: u32) -> Option<&mut [u8]> {
        if !self.format.is_color() || level >= self.level_count() {
            return None;
        }
        if level == 0 {
            Some(&mut self.pixels)
        } else {
            self.mips
                .get_mut(level as usize - 1)
                .map(|mip| mip.pixels.as_mut_slice())
        }
    }

    pub(crate) fn layer_len(&self) -> usize {
        storage_len(self.width, self.height, 1, self.format)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn sub_image(
        &mut self,
        level: u32,
        layer: u32,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        data: &[u8],
    ) -> Result<(), Error> {
        if !self.format.is_color() {
            return Err(Error::UnsupportedFormat);
        }
        if level >= self.level_count() {
            return Err(Error::UnsupportedLevel);
        }
        let (level_w, level_h) = self
            .level_dimensions(level)
            .ok_or(Error::UnsupportedLevel)?;
        if layer >= self.layers || level_w == 0 || level_h == 0 {
            return Err(Error::InvalidParameter);
        }
        if x.checked_add(w).is_none_or(|end| end > level_w)
            || y.checked_add(h).is_none_or(|end| end > level_h)
        {
            return Err(Error::InvalidSubImage);
        }
        let bpp = self.format.bytes_per_pixel();
        let needed = (w as usize)
            .checked_mul(h as usize)
            .and_then(|n| n.checked_mul(bpp))
            .ok_or(Error::InvalidSubImage)?;
        if data.len() < needed {
            return Err(Error::InvalidSubImage);
        }
        if w == 0 || h == 0 {
            return Ok(());
        }
        let level_layer_len = storage_len(level_w, level_h, 1, self.format);
        let layer_offset = (layer as usize)
            .checked_mul(level_layer_len)
            .ok_or(Error::InvalidSubImage)?;
        let row_bytes = w as usize * bpp;
        let dst_stride = level_w as usize * bpp;
        let pixels = self
            .level_pixels_mut(level)
            .ok_or(Error::UnsupportedLevel)?;
        for row in 0..h as usize {
            let src = row * row_bytes;
            let dst = layer_offset + (y as usize + row) * dst_stride + x as usize * bpp;
            let end = dst.checked_add(row_bytes).ok_or(Error::InvalidSubImage)?;
            if end > pixels.len() {
                return Err(Error::InvalidSubImage);
            }
            pixels[dst..end].copy_from_slice(&data[src..src + row_bytes]);
        }
        Ok(())
    }
}

pub(crate) fn mip_dimensions(width: u32, height: u32, level: u32) -> (u32, u32) {
    (
        (width >> level.min(31)).max(1),
        (height >> level.min(31)).max(1),
    )
}

/// Full mip-chain level count for a base size (`floor(log2(max)) + 1`).
pub(crate) fn max_level_count(width: u32, height: u32) -> u32 {
    let max = width.max(height).max(1);
    (u32::BITS - max.leading_zeros()).max(1)
}

fn storage_len(width: u32, height: u32, layers: u32, format: Format) -> usize {
    (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(layers as usize)
        .saturating_mul(format.bytes_per_pixel())
}

#[derive(Clone, Copy)]
pub(crate) struct TextureAttachment {
    pub(crate) texture: TextureId,
    pub(crate) layer: u32,
}

pub(crate) struct Framebuffer {
    pub(crate) attachments: [Option<TextureAttachment>; 4],
    /// Optional depth or depth/stencil texture attachment.
    pub(crate) depth_attachment: Option<TextureAttachment>,
    /// Non-empty only for the default framebuffer.
    pub(crate) surface: Vec<u8>,
    pub(crate) depth: Vec<f32>,
    pub(crate) stencil: Vec<u8>,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl Framebuffer {
    pub(crate) fn empty() -> Self {
        Framebuffer {
            attachments: [None; 4],
            depth_attachment: None,
            surface: Vec::new(),
            depth: Vec::new(),
            stencil: Vec::new(),
            width: 0,
            height: 0,
        }
    }

    pub(crate) fn resize_buffers(&mut self) {
        let len = self.width as usize * self.height as usize;
        if self.depth.len() != len {
            self.depth = vec![1.0f32; len];
        }
        if self.stencil.len() != len {
            self.stencil = vec![0u8; len];
        }
    }
}
