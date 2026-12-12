//! Vertex fetch, primitive assembly, homogeneous clipping and the draw loop.

use alloc::vec::Vec;

use crate::glsl::{FragmentResult, ShaderProgram};
use crate::object::{Buffer, Texture, Vao};
use crate::raster::{
    blend_equation, blend_factor, compare_f32, compare_u8, edge, is_top_left, stencil_apply,
};
use crate::texture::{encode_byte, floor_i32, sample};
use crate::{
    BuiltinProgram, Context, CullFace, CullState, Error, Format, FrontFace, IndexType, Mode,
};

#[derive(Clone, Copy)]
struct ClipVertex {
    clip: [f32; 4],
    v0: [f32; 4],
    v1: [f32; 4],
}

#[derive(Clone, Copy)]
struct ScreenVertex {
    x: f32,
    y: f32,
    /// Window-space depth in `0..=1`.
    z: f32,
    /// Reciprocal clip-space `w`, used for perspective-correct varyings.
    inv_w: f32,
    v0: [f32; 4],
    v1: [f32; 4],
}

struct ColorBuf {
    data: Vec<u8>,
    offset: usize,
    format: Format,
}

struct FragmentEnv<'a> {
    colors: &'a mut [Option<ColorBuf>; 4],
    depth: &'a mut [f32],
    stencil: &'a mut [u8],
    /// Pixel offset into the depth/stencil storage (array layer).
    depth_offset: usize,
    width: usize,
    blend: crate::BlendState,
    depth_state: crate::DepthState,
    stencil_state: crate::StencilState,
    color_mask: [bool; 4],
    textures: &'a [Texture],
    shader: Option<&'a ShaderProgram>,
    kind: BuiltinProgram,
    sampled_texture: usize,
    layer: u32,
    counters: &'a mut crate::Counters,
}

fn mul4(matrix: &[f32; 16], value: [f32; 4]) -> [f32; 4] {
    let mut out = [0.0f32; 4];
    for row in 0..4 {
        out[row] = matrix[row] * value[0]
            + matrix[4 + row] * value[1]
            + matrix[8 + row] * value[2]
            + matrix[12 + row] * value[3];
    }
    out
}

/// Screen-space linear interpolation. This is the exact path used by
/// orthographic `w == 1` workloads and is retained deliberately so existing
/// pinned hashes do not drift.
fn interpolate(a: [f32; 4], b: [f32; 4], c: [f32; 4], wa: f32, wb: f32, wc: f32) -> [f32; 4] {
    [
        a[0] * wa + b[0] * wb + c[0] * wc,
        a[1] * wa + b[1] * wb + c[1] * wc,
        a[2] * wa + b[2] * wb + c[2] * wc,
        a[3] * wa + b[3] * wb + c[3] * wc,
    ]
}

fn mix(a: [f32; 4], b: [f32; 4], fa: f32, fb: f32) -> [f32; 4] {
    [
        a[0] * fa + b[0] * fb,
        a[1] * fa + b[1] * fb,
        a[2] * fa + b[2] * fb,
        a[3] * fa + b[3] * fb,
    ]
}

/// Interpolate the two varying slots of a triangle. When every vertex has
/// `w == 1` the historical screen-space path is used unchanged. Otherwise the
/// 1/w perspective correction is applied.
fn interpolate_triangle(
    a: &ScreenVertex,
    b: &ScreenVertex,
    c: &ScreenVertex,
    w0: f32,
    w1: f32,
    w2: f32,
) -> ([f32; 4], [f32; 4]) {
    if a.inv_w == 1.0 && b.inv_w == 1.0 && c.inv_w == 1.0 {
        return (
            interpolate(a.v0, b.v0, c.v0, w0, w1, w2),
            interpolate(a.v1, b.v1, c.v1, w0, w1, w2),
        );
    }
    let denominator = w0 * a.inv_w + w1 * b.inv_w + w2 * c.inv_w;
    if denominator == 0.0 || !denominator.is_finite() {
        return (
            interpolate(a.v0, b.v0, c.v0, w0, w1, w2),
            interpolate(a.v1, b.v1, c.v1, w0, w1, w2),
        );
    }
    let c0 = w0 * a.inv_w / denominator;
    let c1 = w1 * b.inv_w / denominator;
    let c2 = w2 * c.inv_w / denominator;
    (
        interpolate(a.v0, b.v0, c.v0, c0, c1, c2),
        interpolate(a.v1, b.v1, c.v1, c0, c1, c2),
    )
}

fn interpolate_line(a: &ScreenVertex, b: &ScreenVertex, t: f32) -> ([f32; 4], [f32; 4]) {
    if a.inv_w == 1.0 && b.inv_w == 1.0 {
        let s = 1.0 - t;
        return (mix(a.v0, b.v0, s, t), mix(a.v1, b.v1, s, t));
    }
    let denominator = (1.0 - t) * a.inv_w + t * b.inv_w;
    if denominator == 0.0 || !denominator.is_finite() {
        let s = 1.0 - t;
        return (mix(a.v0, b.v0, s, t), mix(a.v1, b.v1, s, t));
    }
    let ca = (1.0 - t) * a.inv_w / denominator;
    let cb = t * b.inv_w / denominator;
    (mix(a.v0, b.v0, ca, cb), mix(a.v1, b.v1, ca, cb))
}

fn fetch_attribute(
    buffers: &[Buffer],
    vao: &Vao,
    index: usize,
    vertex: u32,
    instance: u32,
) -> Result<[f32; 4], Error> {
    let attrib = match vao.attribs.get(index).and_then(|slot| *slot) {
        Some(attrib) => attrib,
        None => return Ok([0.0, 0.0, 0.0, 1.0]),
    };
    let buffer = buffers
        .get(attrib.buffer.0 as usize)
        .ok_or(Error::InvalidHandle)?;
    let element = instance.checked_div(attrib.divisor).unwrap_or(vertex) as usize;
    let relative = element
        .checked_mul(attrib.stride as usize)
        .ok_or(Error::BufferOutOfBounds)?;
    let base = (attrib.offset as usize)
        .checked_add(relative)
        .ok_or(Error::BufferOutOfBounds)?;
    let mut out = [0.0f32, 0.0, 0.0, 1.0];
    for (channel, slot) in out.iter_mut().take(attrib.size.min(4) as usize).enumerate() {
        let start = base
            .checked_add(channel * 4)
            .ok_or(Error::BufferOutOfBounds)?;
        let end = start.checked_add(4).ok_or(Error::BufferOutOfBounds)?;
        if end > buffer.data.len() {
            return Err(Error::BufferOutOfBounds);
        }
        *slot = f32::from_le_bytes([
            buffer.data[start],
            buffer.data[start + 1],
            buffer.data[start + 2],
            buffer.data[start + 3],
        ]);
    }
    Ok(out)
}

fn has_attribute(vao: &Vao, index: usize) -> bool {
    matches!(vao.attribs.get(index), Some(Some(_)))
}

#[allow(clippy::too_many_arguments)]
fn fetch_clip_vertex(
    buffers: &[Buffer],
    vao: &Vao,
    shader: Option<&ShaderProgram>,
    kind: BuiltinProgram,
    mvp: &[f32; 16],
    tex_matrix: &[f32; 16],
    uniform_color: [f32; 4],
    vertex: u32,
    instance: u32,
) -> Result<ClipVertex, Error> {
    let a0 = fetch_attribute(buffers, vao, 0, vertex, instance)?;
    let a1 = fetch_attribute(buffers, vao, 1, vertex, instance)?;
    let a2 = fetch_attribute(buffers, vao, 2, vertex, instance)?;
    let a3 = fetch_attribute(buffers, vao, 3, vertex, instance)?;
    let (clip, v0, v1) = if let Some(shader) = shader {
        let result = shader
            .vertex
            .run_vertex(&shader.uniforms, &[a0, a1, a2, a3])?;
        (result.position, result.varyings[0], result.varyings[1])
    } else {
        let pixel = [a0[0] + a2[0], a0[1] + a2[1], 0.0, 1.0];
        let (v0, v1) = match kind {
            BuiltinProgram::Solid => {
                let color = if has_attribute(vao, 3) {
                    a3
                } else {
                    uniform_color
                };
                (color, [0.0; 4])
            }
            BuiltinProgram::Textured | BuiltinProgram::Blit => {
                let uv = mul4(tex_matrix, [a1[0], a1[1], 0.0, 1.0]);
                ([uv[0], uv[1], 0.0, 1.0], uniform_color)
            }
            BuiltinProgram::Sprite => (a1, uniform_color),
        };
        (mul4(mvp, pixel), v0, v1)
    };
    Ok(ClipVertex { clip, v0, v1 })
}

fn plane_distance(clip: [f32; 4], plane: usize) -> f32 {
    match plane {
        0 => clip[0] + clip[3],
        1 => clip[3] - clip[0],
        2 => clip[1] + clip[3],
        3 => clip[3] - clip[1],
        4 => clip[2] + clip[3],
        _ => clip[3] - clip[2],
    }
}

fn finite_vertex(vertex: &ClipVertex) -> bool {
    vertex.clip.iter().all(|value| value.is_finite())
        && vertex.v0.iter().all(|value| value.is_finite())
        && vertex.v1.iter().all(|value| value.is_finite())
}

fn fully_inside(vertex: &ClipVertex) -> bool {
    vertex.clip[3] > 0.0
        && finite_vertex(vertex)
        && (0..6).all(|plane| plane_distance(vertex.clip, plane) >= 0.0)
}

fn lerp_vertex(a: &ClipVertex, b: &ClipVertex, t: f32) -> ClipVertex {
    let l = |x: f32, y: f32| x + (y - x) * t;
    ClipVertex {
        clip: [
            l(a.clip[0], b.clip[0]),
            l(a.clip[1], b.clip[1]),
            l(a.clip[2], b.clip[2]),
            l(a.clip[3], b.clip[3]),
        ],
        v0: [
            l(a.v0[0], b.v0[0]),
            l(a.v0[1], b.v0[1]),
            l(a.v0[2], b.v0[2]),
            l(a.v0[3], b.v0[3]),
        ],
        v1: [
            l(a.v1[0], b.v1[0]),
            l(a.v1[1], b.v1[1]),
            l(a.v1[2], b.v1[2]),
            l(a.v1[3], b.v1[3]),
        ],
    }
}

fn clip_polygon(input: &[ClipVertex], plane: usize) -> Vec<ClipVertex> {
    let mut output = Vec::with_capacity(input.len() + 1);
    if input.is_empty() {
        return output;
    }
    for index in 0..input.len() {
        let current = &input[index];
        let next = &input[(index + 1) % input.len()];
        let dc = plane_distance(current.clip, plane);
        let dn = plane_distance(next.clip, plane);
        let current_inside = dc >= 0.0;
        let next_inside = dn >= 0.0;
        if current_inside {
            output.push(*current);
        }
        if current_inside != next_inside {
            let denominator = dc - dn;
            if denominator != 0.0 {
                let t = dc / denominator;
                output.push(lerp_vertex(current, next, t));
            }
        }
    }
    output
}

fn clip_triangle(a: &ClipVertex, b: &ClipVertex, c: &ClipVertex) -> Vec<ClipVertex> {
    let mut polygon = Vec::with_capacity(9);
    polygon.push(*a);
    polygon.push(*b);
    polygon.push(*c);
    for plane in 0..6 {
        if polygon.is_empty() {
            break;
        }
        polygon = clip_polygon(&polygon, plane);
    }
    polygon
}

/// Clip a line segment against the six clip planes, returning the surviving
/// parameter range as two interpolated vertices.
fn clip_line(a: ClipVertex, b: ClipVertex) -> Option<(ClipVertex, ClipVertex)> {
    if !finite_vertex(&a) || !finite_vertex(&b) {
        return None;
    }
    let mut start = a;
    let mut end = b;
    for plane in 0..6 {
        let ds = plane_distance(start.clip, plane);
        let de = plane_distance(end.clip, plane);
        if ds < 0.0 && de < 0.0 {
            return None;
        }
        if ds >= 0.0 && de >= 0.0 {
            continue;
        }
        let denominator = ds - de;
        if denominator == 0.0 || !denominator.is_finite() {
            return None;
        }
        let t = ds / denominator;
        if ds < 0.0 {
            start = lerp_vertex(&start, &end, t);
        } else {
            end = lerp_vertex(&start, &end, t);
        }
    }
    if start.clip[3] <= 0.0 || end.clip[3] <= 0.0 {
        return None;
    }
    Some((start, end))
}

fn clip_point(vertex: &ClipVertex) -> bool {
    vertex.clip[3] > 0.0
        && finite_vertex(vertex)
        && (0..6).all(|plane| plane_distance(vertex.clip, plane) >= 0.0)
}

fn project(vertex: &ClipVertex, viewport: [i32; 4]) -> Option<ScreenVertex> {
    let w = vertex.clip[3];
    if w <= 0.0 || !w.is_finite() {
        return None;
    }
    let inv_w = 1.0 / w;
    let ndc_x = vertex.clip[0] * inv_w;
    let ndc_y = vertex.clip[1] * inv_w;
    let ndc_z = vertex.clip[2] * inv_w;
    let x = viewport[0] as f32 + (ndc_x * 0.5 + 0.5) * viewport[2] as f32;
    let y = viewport[1] as f32 + (ndc_y * 0.5 + 0.5) * viewport[3] as f32;
    let z = ndc_z * 0.5 + 0.5;
    if !x.is_finite() || !y.is_finite() || !z.is_finite() {
        return None;
    }
    Some(ScreenVertex {
        x,
        y,
        z,
        inv_w,
        v0: vertex.v0,
        v1: vertex.v1,
    })
}

impl FragmentEnv<'_> {
    fn shade(
        &mut self,
        vary0: [f32; 4],
        vary1: [f32; 4],
        frag_coord: [f32; 4],
        deriv: [f32; 4],
    ) -> Result<Option<FragmentResult>, Error> {
        let lod = match self.textures.get(self.sampled_texture) {
            Some(texture) => crate::texture::lod_from_derivatives(
                texture, deriv[0], deriv[1], deriv[2], deriv[3],
            ),
            None => 0.0,
        };
        if let Some(shader) = self.shader {
            let texture = if shader.has_sampler {
                Some(&self.textures[self.sampled_texture])
            } else {
                None
            };
            return shader.fragment.run_fragment(
                &shader.uniforms,
                &[vary0, vary1],
                frag_coord,
                self.layer,
                lod,
                texture,
                self.counters,
            );
        }
        let source = match self.kind {
            BuiltinProgram::Solid => Some(vary0),
            BuiltinProgram::Sprite => {
                let ix = floor_i32(vary0[0]);
                let iy = floor_i32(vary0[1]);
                let dx = 2 * ix - 15;
                let dy = 2 * iy - 15;
                if dx * dx + dy * dy <= 100 {
                    Some(vary1)
                } else {
                    None
                }
            }
            BuiltinProgram::Textured | BuiltinProgram::Blit => {
                let texture = &self.textures[self.sampled_texture];
                let texel = sample(texture, vary0[0], vary0[1], self.layer, lod, self.counters)?;
                Some([
                    texel[0] * vary1[0],
                    texel[1] * vary1[1],
                    texel[2] * vary1[2],
                    texel[3] * vary1[3],
                ])
            }
        };
        Ok(source.map(|source| {
            let mut values = [[0.0; 4]; 4];
            values[0] = source;
            FragmentResult { values, count: 1 }
        }))
    }

    fn write_pixel(
        &mut self,
        x: i32,
        y: i32,
        fractional_depth: f32,
        source: &FragmentResult,
    ) -> Result<(), Error> {
        let index = self.depth_offset + y as usize * self.width + x as usize;
        if index >= self.depth.len() || index >= self.stencil.len() {
            return Ok(());
        }

        let stencil_pass = if self.stencil_state.enabled {
            let reference = self.stencil_state.reference & self.stencil_state.value_mask;
            let current = self.stencil[index] & self.stencil_state.value_mask;
            compare_u8(self.stencil_state.func, reference, current)
        } else {
            true
        };
        if !stencil_pass {
            let updated = stencil_apply(
                self.stencil_state.fail,
                self.stencil[index],
                self.stencil_state.reference,
            );
            self.stencil[index] = (updated & self.stencil_state.write_mask)
                | (self.stencil[index] & !self.stencil_state.write_mask);
            self.counters.bytes_written += 1;
            return Ok(());
        }

        let depth_pass = if self.depth_state.enabled {
            compare_f32(self.depth_state.func, fractional_depth, self.depth[index])
        } else {
            true
        };
        if !depth_pass {
            if self.stencil_state.enabled {
                let updated = stencil_apply(
                    self.stencil_state.depth_fail,
                    self.stencil[index],
                    self.stencil_state.reference,
                );
                self.stencil[index] = (updated & self.stencil_state.write_mask)
                    | (self.stencil[index] & !self.stencil_state.write_mask);
                self.counters.bytes_written += 1;
            }
            return Ok(());
        }

        if self.depth_state.enabled && self.depth_state.write {
            self.depth[index] = fractional_depth;
            self.counters.bytes_written += 4;
        }
        if self.stencil_state.enabled {
            let updated = stencil_apply(
                self.stencil_state.pass,
                self.stencil[index],
                self.stencil_state.reference,
            );
            self.stencil[index] = (updated & self.stencil_state.write_mask)
                | (self.stencil[index] & !self.stencil_state.write_mask);
            self.counters.bytes_written += 1;
        }

        for (attachment, color) in self.colors.iter_mut().enumerate() {
            let Some(color) = color else {
                continue;
            };
            // A single declared output is replicated to every selected
            // attachment, preserving the M0-M4 behaviour. With distinct MRT
            // outputs, attachment `i` reads output `i`.
            let source_value = if source.count <= 1 {
                source.values[0]
            } else {
                source.values[attachment.min(3)]
            };
            let bpp = color.format.bytes_per_pixel();
            let channels = color.format.color_channels();
            let offset = color.offset + index * bpp;
            let old = &color.data[offset..offset + bpp];
            let destination = crate::texture::decode_texel(color.format, old);
            let blended = if self.blend.enabled {
                let src_factor = blend_factor(
                    self.blend.src,
                    source_value,
                    destination,
                    self.blend.constant,
                );
                let dst_factor = blend_factor(
                    self.blend.dst,
                    source_value,
                    destination,
                    self.blend.constant,
                );
                let rgb = blend_equation(
                    self.blend.equation,
                    source_value,
                    destination,
                    src_factor,
                    dst_factor,
                );
                let src_alpha_factor = blend_factor(
                    self.blend.src_alpha,
                    source_value,
                    destination,
                    self.blend.constant,
                );
                let dst_alpha_factor = blend_factor(
                    self.blend.dst_alpha,
                    source_value,
                    destination,
                    self.blend.constant,
                );
                let alpha = blend_equation(
                    self.blend.alpha_equation,
                    source_value,
                    destination,
                    src_alpha_factor,
                    dst_alpha_factor,
                );
                [rgb[0], rgb[1], rgb[2], alpha[3]]
            } else {
                source_value
            };
            let mut written = 0u64;
            for (channel, value) in blended.iter().enumerate().take(channels) {
                if self.color_mask[channel] {
                    color.data[offset + channel] = encode_byte(color.format, channel, *value);
                    written += 1;
                }
            }
            self.counters.bytes_written += written;
        }
        Ok(())
    }
}

fn raster_triangle(
    env: &mut FragmentEnv<'_>,
    a: ScreenVertex,
    mut b: ScreenVertex,
    mut c: ScreenVertex,
    bounds: [i32; 4],
    cull: CullState,
) -> Result<(), Error> {
    let mut area = edge(a.x, a.y, b.x, b.y, c.x, c.y);
    if area == 0.0 || !area.is_finite() {
        return Ok(());
    }
    let winding = if area > 0.0 {
        FrontFace::Ccw
    } else {
        FrontFace::Cw
    };
    if cull.enabled {
        let is_front = winding == cull.front_face;
        let discard = match cull.face {
            CullFace::Front => is_front,
            CullFace::Back => !is_front,
        };
        if discard {
            return Ok(());
        }
    }
    if area < 0.0 {
        core::mem::swap(&mut b, &mut c);
        area = -area;
    }
    let inv_area = 1.0 / area;
    let d0x = b.y - c.y;
    let d1x = c.y - a.y;
    let d2x = a.y - b.y;
    let d0y = c.x - b.x;
    let d1y = a.x - c.x;
    let d2y = b.x - a.x;
    let du_dx = (d0x * a.v0[0] + d1x * b.v0[0] + d2x * c.v0[0]) * inv_area;
    let dv_dx = (d0x * a.v0[1] + d1x * b.v0[1] + d2x * c.v0[1]) * inv_area;
    let du_dy = (d0y * a.v0[0] + d1y * b.v0[0] + d2y * c.v0[0]) * inv_area;
    let dv_dy = (d0y * a.v0[1] + d1y * b.v0[1] + d2y * c.v0[1]) * inv_area;
    let deriv = [du_dx, dv_dx, du_dy, dv_dy];
    env.counters.primitive_tests += 1;
    env.counters.simulated_cycles += 1;

    let [left, top, right, bottom] = bounds;
    if left >= right || top >= bottom {
        return Ok(());
    }

    let min_x = a.x.min(b.x).min(c.x);
    let max_x = a.x.max(b.x).max(c.x);
    let min_y = a.y.min(b.y).min(c.y);
    let max_y = a.y.max(b.y).max(c.y);
    let x_start = floor_i32(min_x).max(left);
    let x_end = floor_i32(max_x).min(right - 1);
    let y_start = floor_i32(min_y).max(top);
    let y_end = floor_i32(max_y).min(bottom - 1);
    if x_start > x_end || y_start > y_end {
        return Ok(());
    }

    for y in y_start..=y_end {
        let py = y as f32 + 0.5;
        for x in x_start..=x_end {
            let px = x as f32 + 0.5;
            let w0 = edge(b.x, b.y, c.x, c.y, px, py);
            let w1 = edge(c.x, c.y, a.x, a.y, px, py);
            let w2 = edge(a.x, a.y, b.x, b.y, px, py);
            // Epsilon-biased top-left rule. For a shared edge exactly one
            // direction is top-left, so a narrow band around the edge is
            // covered by exactly one triangle. This closes cracks from f32
            // projection error without double-shading.
            let eps0 = 1e-4 + 1e-3 * ((b.x - c.x).abs() + (b.y - c.y).abs());
            let eps1 = 1e-4 + 1e-3 * ((c.x - a.x).abs() + (c.y - a.y).abs());
            let eps2 = 1e-4 + 1e-3 * ((a.x - b.x).abs() + (a.y - b.y).abs());
            let inside0 = if is_top_left(b.x, b.y, c.x, c.y) {
                w0 >= -eps0
            } else {
                w0 > eps0
            };
            let inside1 = if is_top_left(c.x, c.y, a.x, a.y) {
                w1 >= -eps1
            } else {
                w1 > eps1
            };
            let inside2 = if is_top_left(a.x, a.y, b.x, b.y) {
                w2 >= -eps2
            } else {
                w2 > eps2
            };
            if !(inside0 && inside1 && inside2) {
                continue;
            }
            let b0 = w0 / area;
            let b1 = w1 / area;
            let b2 = w2 / area;
            let fractional_depth = b0 * a.z + b1 * b.z + b2 * c.z;
            let (vary0, vary1) = interpolate_triangle(&a, &b, &c, b0, b1, b2);
            let inv_w = b0 * a.inv_w + b1 * b.inv_w + b2 * c.inv_w;
            env.counters.fragments += 1;
            env.counters.simulated_cycles += 2;
            if let Some(source) =
                env.shade(vary0, vary1, [px, py, fractional_depth, inv_w], deriv)?
            {
                env.write_pixel(x, y, fractional_depth, &source)?;
            }
        }
    }
    Ok(())
}

fn draw_clip_triangle(
    env: &mut FragmentEnv<'_>,
    a: ClipVertex,
    b: ClipVertex,
    c: ClipVertex,
    viewport: [i32; 4],
    bounds: [i32; 4],
    cull: CullState,
) -> Result<(), Error> {
    if fully_inside(&a) && fully_inside(&b) && fully_inside(&c) {
        if let (Some(sa), Some(sb), Some(sc)) = (
            project(&a, viewport),
            project(&b, viewport),
            project(&c, viewport),
        ) {
            return raster_triangle(env, sa, sb, sc, bounds, cull);
        }
        return Ok(());
    }
    let polygon = clip_triangle(&a, &b, &c);
    if polygon.len() < 3 {
        return Ok(());
    }
    let projected: Vec<Option<ScreenVertex>> = polygon
        .iter()
        .map(|vertex| project(vertex, viewport))
        .collect();
    let Some(first) = projected[0] else {
        return Ok(());
    };
    for index in 1..projected.len() - 1 {
        let (Some(second), Some(third)) = (projected[index], projected[index + 1]) else {
            continue;
        };
        raster_triangle(env, first, second, third, bounds, cull)?;
    }
    Ok(())
}

fn draw_clip_point(
    env: &mut FragmentEnv<'_>,
    vertex: ClipVertex,
    viewport: [i32; 4],
    bounds: [i32; 4],
) -> Result<(), Error> {
    if !clip_point(&vertex) {
        return Ok(());
    }
    let Some(point) = project(&vertex, viewport) else {
        return Ok(());
    };
    let [left, top, right, bottom] = bounds;
    let x = floor_i32(point.x);
    let y = floor_i32(point.y);
    if x < left || x >= right || y < top || y >= bottom {
        return Ok(());
    }
    env.counters.primitive_tests += 1;
    env.counters.simulated_cycles += 1;
    env.counters.fragments += 1;
    env.counters.simulated_cycles += 2;
    if let Some(source) = env.shade(
        point.v0,
        point.v1,
        [x as f32 + 0.5, y as f32 + 0.5, point.z, point.inv_w],
        [0.0; 4],
    )? {
        env.write_pixel(x, y, point.z, &source)?;
    }
    Ok(())
}

fn draw_clip_line(
    env: &mut FragmentEnv<'_>,
    a: ClipVertex,
    b: ClipVertex,
    viewport: [i32; 4],
    bounds: [i32; 4],
) -> Result<(), Error> {
    let Some((start, end)) = clip_line(a, b) else {
        return Ok(());
    };
    let (Some(start), Some(end)) = (project(&start, viewport), project(&end, viewport)) else {
        return Ok(());
    };
    let [left, top, right, bottom] = bounds;
    let x0 = floor_i32(start.x) as i64;
    let y0 = floor_i32(start.y) as i64;
    let x1 = floor_i32(end.x) as i64;
    let y1 = floor_i32(end.y) as i64;
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let steps = dx.max(-dy);
    let mut x = x0;
    let mut y = y0;
    let mut err = dx + dy;
    let mut step = 0i64;
    env.counters.primitive_tests += 1;
    env.counters.simulated_cycles += 1;
    loop {
        if x >= left as i64 && x < right as i64 && y >= top as i64 && y < bottom as i64 {
            let t = if steps == 0 {
                0.0
            } else {
                step as f32 / steps as f32
            };
            let (vary0, vary1) = interpolate_line(&start, &end, t);
            let depth = start.z + (end.z - start.z) * t;
            let inv_w = (1.0 - t) * start.inv_w + t * end.inv_w;
            env.counters.fragments += 1;
            env.counters.simulated_cycles += 2;
            if let Some(source) = env.shade(
                vary0,
                vary1,
                [x as f32 + 0.5, y as f32 + 0.5, depth, inv_w],
                [0.0; 4],
            )? {
                env.write_pixel(x as i32, y as i32, depth, &source)?;
            }
        }
        if x == x1 && y == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
        step += 1;
        if step > steps {
            break;
        }
    }
    Ok(())
}

fn primitive_count(mode: Mode, count: usize) -> usize {
    match mode {
        Mode::Points => count,
        Mode::Lines => count / 2,
        Mode::LineStrip => count.saturating_sub(1),
        Mode::LineLoop => {
            if count >= 2 {
                count
            } else {
                0
            }
        }
        Mode::Triangles => count / 3,
        Mode::TriangleStrip | Mode::TriangleFan => count.saturating_sub(2),
    }
}

/// Lazy index source. Array draws are generated on demand so an absurd `count`
/// cannot force a large allocation before bounds are checked.
#[derive(Clone, Copy)]
enum IndexSource<'a> {
    Arrays { first: u32, count: u32 },
    Elements(&'a [u32]),
}

impl IndexSource<'_> {
    fn len(&self) -> usize {
        match self {
            IndexSource::Arrays { count, .. } => *count as usize,
            IndexSource::Elements(indices) => indices.len(),
        }
    }

    fn get(&self, index: usize) -> Result<u32, Error> {
        match self {
            IndexSource::Arrays { first, .. } => first
                .checked_add(index as u32)
                .ok_or(Error::BufferOutOfBounds),
            IndexSource::Elements(indices) => {
                indices.get(index).copied().ok_or(Error::BufferOutOfBounds)
            }
        }
    }
}

fn resolve_element_indices(
    data: &[u8],
    count: u32,
    index_type: IndexType,
) -> Result<Vec<u32>, Error> {
    let size = index_type.size();
    let bytes = (count as usize)
        .checked_mul(size)
        .ok_or(Error::BufferOutOfBounds)?;
    if bytes > data.len() {
        return Err(Error::BufferOutOfBounds);
    }
    let mut indices = Vec::with_capacity(count as usize);
    for index in 0..count as usize {
        let start = index * size;
        let value = match index_type {
            IndexType::U16 => u16::from_le_bytes([data[start], data[start + 1]]) as u32,
            IndexType::U32 => u32::from_le_bytes([
                data[start],
                data[start + 1],
                data[start + 2],
                data[start + 3],
            ]),
        };
        indices.push(value);
    }
    Ok(indices)
}

impl Context {
    /// Draw `count` vertices from `first` with one instance.
    pub fn draw_arrays(&mut self, mode: Mode, first: u32, count: u32) -> Result<(), Error> {
        self.draw_arrays_instanced(mode, first, count, 1)
    }

    /// Draw `count` vertices, repeating the assembled primitives `instances`
    /// times. Attributes with a non-zero divisor advance per instance.
    pub fn draw_arrays_instanced(
        &mut self,
        mode: Mode,
        first: u32,
        count: u32,
        instances: u32,
    ) -> Result<(), Error> {
        if instances == 0 || primitive_count(mode, count as usize) == 0 {
            return Ok(());
        }
        self.draw_impl(mode, IndexSource::Arrays { first, count }, instances)
    }

    /// Draw `count` indices from the bound element buffer with one instance.
    pub fn draw_elements(
        &mut self,
        mode: Mode,
        count: u32,
        index_type: IndexType,
    ) -> Result<(), Error> {
        self.draw_elements_instanced(mode, count, index_type, 1)
    }

    /// Draw `count` indices from the bound element buffer, repeating the
    /// assembled primitives `instances` times. The index data begins at byte
    /// offset zero of the bound element buffer.
    pub fn draw_elements_instanced(
        &mut self,
        mode: Mode,
        count: u32,
        index_type: IndexType,
        instances: u32,
    ) -> Result<(), Error> {
        if instances == 0 || primitive_count(mode, count as usize) == 0 {
            return Ok(());
        }
        let buffer_id = self.bound_element_buffer.ok_or(Error::MissingBinding)?;
        let buffer = self
            .buffers
            .get(buffer_id.0 as usize)
            .ok_or(Error::InvalidHandle)?;
        let indices = resolve_element_indices(&buffer.data, count, index_type)?;
        self.draw_impl(mode, IndexSource::Elements(&indices), instances)
    }

    fn draw_impl(
        &mut self,
        mode: Mode,
        indices: IndexSource<'_>,
        instances: u32,
    ) -> Result<(), Error> {
        if instances == 0 || primitive_count(mode, indices.len()) == 0 {
            return Ok(());
        }
        let program_id = self.bound_program.ok_or(Error::MissingBinding)?;
        let vao_id = self.bound_vao.ok_or(Error::MissingBinding)?;
        let program = self
            .programs
            .get(program_id.0 as usize)
            .ok_or(Error::InvalidHandle)?;
        let vao = self
            .vaos
            .get(vao_id.0 as usize)
            .ok_or(Error::InvalidHandle)?;
        let kind = program.kind;
        let mvp = program.mvp;
        let tex_matrix = program.tex_matrix;
        let uniform_color = program.color;
        let layer = program.layer;
        let shader = program.shader.as_ref();

        let fbi = self.bound_framebuffer.0 as usize;
        let is_default = fbi == 0;
        if fbi >= self.framebuffers.len() {
            return Err(Error::InvalidHandle);
        }

        // Resolve target dimensions, attachment formats and layer offsets.
        let (width, height) = if is_default {
            (self.width, self.height)
        } else {
            let fb = &self.framebuffers[fbi];
            (fb.width, fb.height)
        };
        if width == 0 || height == 0 {
            return Err(Error::IncompleteFramebuffer);
        }
        let mut attachment_texture = [usize::MAX; 4];
        let mut attachment_layer = [0u32; 4];
        let mut attachment_format = [Format::Rgba8; 4];
        let mut attachment_present = [false; 4];
        let depth_attachment = if is_default {
            None
        } else {
            self.framebuffers[fbi].depth_attachment
        };
        if is_default {
            attachment_present[0] = true;
        } else {
            let fb = &self.framebuffers[fbi];
            for (i, slot) in fb.attachments.iter().enumerate() {
                if let Some(att) = slot {
                    let texture = self
                        .textures
                        .get(att.texture.0 as usize)
                        .ok_or(Error::InvalidHandle)?;
                    if texture.width != width || texture.height != height {
                        return Err(Error::IncompleteFramebuffer);
                    }
                    attachment_texture[i] = att.texture.0 as usize;
                    attachment_layer[i] = att.layer;
                    attachment_format[i] = texture.format;
                    attachment_present[i] = true;
                }
            }
            if !attachment_present.iter().any(|present| *present) && depth_attachment.is_none() {
                return Err(Error::IncompleteFramebuffer);
            }
            for i in 0..4 {
                for j in (i + 1)..4 {
                    if attachment_present[i]
                        && attachment_present[j]
                        && attachment_texture[i] == attachment_texture[j]
                    {
                        // M0 detaches each backing texture once per draw, so a
                        // texture may not be attached to two slots at once.
                        return Err(Error::IncompleteFramebuffer);
                    }
                }
            }
            if let Some(att) = depth_attachment {
                let texture = self
                    .textures
                    .get(att.texture.0 as usize)
                    .ok_or(Error::InvalidHandle)?;
                if texture.width != width || texture.height != height {
                    return Err(Error::IncompleteFramebuffer);
                }
                if !texture.format.is_depth() {
                    return Err(Error::IncompleteFramebuffer);
                }
                if attachment_present
                    .iter()
                    .enumerate()
                    .any(|(i, present)| *present && attachment_texture[i] == att.texture.0 as usize)
                {
                    return Err(Error::IncompleteFramebuffer);
                }
            }
        }

        let needs_texture = matches!(kind, BuiltinProgram::Textured | BuiltinProgram::Blit)
            || shader.is_some_and(|program| program.has_sampler);
        let mut sampled_texture = usize::MAX;
        if needs_texture {
            let texture_id = self
                .bound_textures
                .first()
                .and_then(|slot| *slot)
                .ok_or(Error::MissingBinding)?;
            let index = texture_id.0 as usize;
            let texture = self.textures.get(index).ok_or(Error::InvalidHandle)?;
            if layer >= texture.layers || texture.width == 0 || texture.height == 0 {
                return Err(Error::InvalidParameter);
            }
            if attachment_present
                .iter()
                .enumerate()
                .any(|(i, present)| *present && !is_default && attachment_texture[i] == index)
            {
                return Err(Error::InvalidParameter);
            }
            sampled_texture = index;
        }

        // Detach target storage so rasterisation can hold mutable slices while
        // still sampling other textures immutably.
        let draw_buffers = self.draw_buffers;
        let mut colors: [Option<ColorBuf>; 4] = [None, None, None, None];
        if is_default {
            if draw_buffers[0] {
                let surface = core::mem::take(&mut self.framebuffers[0].surface);
                colors[0] = Some(ColorBuf {
                    data: surface,
                    offset: 0,
                    format: Format::Rgba8,
                });
            }
        } else {
            for i in 0..4 {
                if attachment_present[i] && draw_buffers[i] {
                    let texture = &mut self.textures[attachment_texture[i]];
                    let data = core::mem::take(&mut texture.pixels);
                    let offset = attachment_layer[i] as usize * texture.layer_len();
                    colors[i] = Some(ColorBuf {
                        data,
                        offset,
                        format: attachment_format[i],
                    });
                }
            }
        }
        let needed_pixels = width as usize * height as usize;
        let mut depth_offset = 0usize;
        let mut depth_texture = usize::MAX;
        let mut stencil_texture = false;
        let (mut depth_buffer, mut stencil_buffer) = if let Some(att) = depth_attachment {
            let index = att.texture.0 as usize;
            let texture = &mut self.textures[index];
            depth_texture = index;
            depth_offset = (att.layer as usize)
                .checked_mul(needed_pixels)
                .ok_or(Error::IncompleteFramebuffer)?;
            let depth = core::mem::take(&mut texture.depth);
            let stencil = if texture.format.has_stencil() {
                stencil_texture = true;
                core::mem::take(&mut texture.stencil)
            } else {
                core::mem::take(&mut self.framebuffers[fbi].stencil)
            };
            (depth, stencil)
        } else {
            (
                core::mem::take(&mut self.framebuffers[fbi].depth),
                core::mem::take(&mut self.framebuffers[fbi].stencil),
            )
        };
        let required = depth_offset
            .checked_add(needed_pixels)
            .ok_or(Error::IncompleteFramebuffer)?;
        if depth_buffer.len() < required {
            depth_buffer.resize(required, 1.0);
        }
        if stencil_buffer.len() < required {
            stencil_buffer.resize(required, 0);
        }

        let blend = self.blend;
        let depth_state = self.depth;
        let stencil_state = self.stencil;
        let cull = self.cull;
        let color_mask = self.color_mask;
        let viewport = self.viewport;
        let scissor_enabled = self.scissor_enabled;
        let scissor = self.scissor;
        let mut counters = self.counters;

        counters.draws += 1;
        counters.vertices += indices.len() as u64 * instances as u64;
        counters.simulated_cycles += 8;

        let mut left = 0i32.max(viewport[0]);
        let mut top = 0i32.max(viewport[1]);
        let mut right = (width as i32).min(viewport[0] + viewport[2]);
        let mut bottom = (height as i32).min(viewport[1] + viewport[3]);
        if scissor_enabled {
            left = left.max(scissor[0]);
            top = top.max(scissor[1]);
            right = right.min(scissor[0] + scissor[2]);
            bottom = bottom.min(scissor[1] + scissor[3]);
        }
        let bounds = [left, top, right, bottom];

        let textures = &self.textures;
        let buffers = &self.buffers;

        let result = (|| -> Result<(), Error> {
            let mut env = FragmentEnv {
                colors: &mut colors,
                depth: &mut depth_buffer,
                stencil: &mut stencil_buffer,
                depth_offset,
                width: width as usize,
                blend,
                depth_state,
                stencil_state,
                color_mask,
                textures,
                shader,
                kind,
                sampled_texture,
                layer,
                counters: &mut counters,
            };

            for instance in 0..instances {
                let fetch = |vertex: u32| {
                    fetch_clip_vertex(
                        buffers,
                        vao,
                        shader,
                        kind,
                        &mvp,
                        &tex_matrix,
                        uniform_color,
                        vertex,
                        instance,
                    )
                };
                let len = indices.len();
                match mode {
                    Mode::Points => {
                        for index in 0..len {
                            let vertex = fetch(indices.get(index)?)?;
                            draw_clip_point(&mut env, vertex, viewport, bounds)?;
                        }
                    }
                    Mode::Lines => {
                        for base in (0..len).step_by(2) {
                            if base + 1 >= len {
                                break;
                            }
                            let a = fetch(indices.get(base)?)?;
                            let b = fetch(indices.get(base + 1)?)?;
                            draw_clip_line(&mut env, a, b, viewport, bounds)?;
                        }
                    }
                    Mode::LineStrip => {
                        for index in 0..len.saturating_sub(1) {
                            let a = fetch(indices.get(index)?)?;
                            let b = fetch(indices.get(index + 1)?)?;
                            draw_clip_line(&mut env, a, b, viewport, bounds)?;
                        }
                    }
                    Mode::LineLoop => {
                        for index in 0..len.saturating_sub(1) {
                            let a = fetch(indices.get(index)?)?;
                            let b = fetch(indices.get(index + 1)?)?;
                            draw_clip_line(&mut env, a, b, viewport, bounds)?;
                        }
                        if len >= 2 {
                            let a = fetch(indices.get(len - 1)?)?;
                            let b = fetch(indices.get(0)?)?;
                            draw_clip_line(&mut env, a, b, viewport, bounds)?;
                        }
                    }
                    Mode::Triangles => {
                        for base in (0..len).step_by(3) {
                            if base + 2 >= len {
                                break;
                            }
                            let a = fetch(indices.get(base)?)?;
                            let b = fetch(indices.get(base + 1)?)?;
                            let c = fetch(indices.get(base + 2)?)?;
                            draw_clip_triangle(&mut env, a, b, c, viewport, bounds, cull)?;
                        }
                    }
                    Mode::TriangleStrip => {
                        for index in 0..len.saturating_sub(2) {
                            let (i0, i1, i2) = if index % 2 == 0 {
                                (index, index + 1, index + 2)
                            } else {
                                (index + 1, index, index + 2)
                            };
                            let a = fetch(indices.get(i0)?)?;
                            let b = fetch(indices.get(i1)?)?;
                            let c = fetch(indices.get(i2)?)?;
                            draw_clip_triangle(&mut env, a, b, c, viewport, bounds, cull)?;
                        }
                    }
                    Mode::TriangleFan => {
                        for index in 1..len.saturating_sub(1) {
                            let a = fetch(indices.get(0)?)?;
                            let b = fetch(indices.get(index)?)?;
                            let c = fetch(indices.get(index + 1)?)?;
                            draw_clip_triangle(&mut env, a, b, c, viewport, bounds, cull)?;
                        }
                    }
                }
            }
            Ok(())
        })();

        // Reattach target storage even if the draw reported an error.
        if is_default {
            if let Some(color) = colors[0].take() {
                self.framebuffers[0].surface = color.data;
            }
        } else {
            for i in 0..4 {
                if attachment_present[i] {
                    if let Some(color) = colors[i].take() {
                        self.textures[attachment_texture[i]].pixels = color.data;
                    }
                }
            }
        }
        if depth_texture != usize::MAX {
            let texture = &mut self.textures[depth_texture];
            texture.depth = depth_buffer;
            if stencil_texture {
                texture.stencil = stencil_buffer;
            } else {
                self.framebuffers[fbi].stencil = stencil_buffer;
            }
        } else {
            self.framebuffers[fbi].depth = depth_buffer;
            self.framebuffers[fbi].stencil = stencil_buffer;
        }
        self.counters = counters;
        result
    }
}
