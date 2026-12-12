//! Texture sampling, filters, mip levels, array layers and exact piecewise sRGB.

use crate::object::{mip_dimensions, Texture};
use crate::{Counters, Error, Filter, Format, Wrap};

const LN2: f32 = core::f32::consts::LN_2;
const INV_LN2: f32 = core::f32::consts::LOG2_E;
const SQRT_2: f32 = core::f32::consts::SQRT_2;

/// Deterministic floor for ordinary magnitudes. Used instead of `f32::floor`,
/// which lives in `std`.
pub(crate) fn floor_f32(value: f32) -> f32 {
    if !value.is_finite() {
        return value;
    }
    let truncated = value as i64 as f32;
    if truncated > value {
        truncated - 1.0
    } else {
        truncated
    }
}

pub(crate) fn floor_i32(value: f32) -> i32 {
    floor_f32(value) as i32
}

fn round_i32(value: f32) -> i32 {
    floor_f32(value + 0.5) as i32
}

fn ln(value: f32) -> f32 {
    if value <= 0.0 || value.is_nan() {
        return f32::NEG_INFINITY;
    }
    let bits = value.to_bits();
    let mut exponent = ((bits >> 23) & 0xff) as i32 - 127;
    let mut mantissa = f32::from_bits((bits & 0x007f_ffff) | 0x3f80_0000);
    // Reduce to [1, sqrt(2)] so the atanh series argument is small.
    if mantissa > SQRT_2 {
        mantissa *= 0.5;
        exponent += 1;
    }
    let z = (mantissa - 1.0) / (mantissa + 1.0);
    let z2 = z * z;
    let mut term = z;
    let mut sum = z;
    let mut k = 1;
    while k <= 10 {
        term *= z2;
        sum += term / (2 * k + 1) as f32;
        k += 1;
    }
    2.0 * sum + exponent as f32 * LN2
}

fn exp(value: f32) -> f32 {
    let value = value.clamp(-80.0, 80.0);
    let k = floor_f32(value * INV_LN2 + 0.5);
    let r = value - k * LN2;
    let mut sum = 1.0f32;
    let mut term = 1.0f32;
    let mut n = 1;
    while n <= 12 {
        term *= r / n as f32;
        sum += term;
        n += 1;
    }
    let ki = k as i32;
    if ki < -126 {
        return 0.0;
    }
    let scale = f32::from_bits(((ki + 127) as u32) << 23);
    scale * sum
}

fn powf(base: f32, exponent: f32) -> f32 {
    if base <= 0.0 {
        0.0
    } else {
        exp(ln(base) * exponent)
    }
}

pub(crate) fn linear_to_srgb(value: f32) -> f32 {
    let value = value.clamp(0.0, 1.0);
    if value <= 0.003_130_8 {
        12.92 * value
    } else {
        1.055 * powf(value, 1.0 / 2.4) - 0.055
    }
}

pub(crate) fn srgb_to_linear(value: f32) -> f32 {
    let value = value.clamp(0.0, 1.0);
    if value <= 0.040_45 {
        value / 12.92
    } else {
        powf((value + 0.055) / 1.055, 2.4)
    }
}

fn to_u8(value: f32) -> u8 {
    let scaled = value.clamp(0.0, 1.0) * 255.0 + 0.5;
    scaled as u8
}

pub(crate) fn encode_byte(format: Format, channel: usize, linear: f32) -> u8 {
    if format.is_srgb() && channel < 3 {
        to_u8(linear_to_srgb(linear))
    } else {
        to_u8(linear)
    }
}

pub(crate) fn decode_byte(format: Format, channel: usize, byte: u8) -> f32 {
    let value = byte as f32 / 255.0;
    if format.is_srgb() && channel < 3 {
        srgb_to_linear(value)
    } else {
        value
    }
}

/// Decode a stored texel into RGBA. Formats with fewer channels use the GL
/// defaults for absent components: `G = B = 0`, `A = 1`.
pub(crate) fn decode_texel(format: Format, bytes: &[u8]) -> [f32; 4] {
    let mut out = [0.0f32, 0.0, 0.0, 1.0];
    for (channel, value) in out.iter_mut().enumerate().take(format.color_channels()) {
        *value = decode_byte(format, channel, bytes[channel]);
    }
    out
}

/// Encode RGBA into the format's channel count. Returns the number of bytes
/// written (the format's bytes per pixel).
pub(crate) fn encode_texel(format: Format, value: [f32; 4], out: &mut [u8]) -> usize {
    let channels = format.color_channels();
    for channel in 0..channels {
        out[channel] = encode_byte(format, channel, value[channel]);
    }
    channels
}

pub(crate) fn clear_color_bytes(format: Format, color: [f32; 4], out: &mut [u8]) {
    let channels = format.color_channels();
    for channel in 0..channels {
        out[channel] = encode_byte(format, channel, color[channel]);
    }
}

fn wrap_coord(value: f32, wrap: Wrap) -> f32 {
    match wrap {
        Wrap::ClampToEdge => value.clamp(0.0, 1.0),
        Wrap::Repeat => value - floor_f32(value),
    }
}

fn wrap_index(index: i32, size: u32, wrap: Wrap) -> usize {
    let size_i = size as i32;
    match wrap {
        Wrap::ClampToEdge => index.clamp(0, size_i - 1) as usize,
        Wrap::Repeat => index.rem_euclid(size_i) as usize,
    }
}

#[allow(clippy::too_many_arguments)]
fn texel_at(
    pixels: &[u8],
    width: u32,
    height: u32,
    format: Format,
    layer: u32,
    x: usize,
    y: usize,
    counters: &mut Counters,
) -> [f32; 4] {
    let bpp = format.bytes_per_pixel();
    let layer_len = width as usize * height as usize * bpp;
    let index = layer as usize * layer_len + (y * width as usize + x) * bpp;
    counters.texture_samples += 1;
    decode_texel(format, &pixels[index..index + bpp])
}

#[allow(clippy::too_many_arguments)]
fn sample_level(
    texture: &Texture,
    level: u32,
    u: f32,
    v: f32,
    layer: u32,
    filter: Filter,
    counters: &mut Counters,
) -> Result<[f32; 4], Error> {
    let Some((width, height)) = texture.level_dimensions(level) else {
        return Err(Error::UnsupportedLevel);
    };
    let Some(pixels) = texture.level_pixels(level) else {
        return Err(Error::UnsupportedFormat);
    };
    if layer >= texture.layers || width == 0 || height == 0 {
        return Err(Error::InvalidParameter);
    }
    let u = if u.is_finite() { u } else { 0.0 };
    let v = if v.is_finite() { v } else { 0.0 };
    match filter {
        Filter::Nearest => {
            let u = wrap_coord(u, texture.wrap);
            let v = wrap_coord(v, texture.wrap);
            let mut x = floor_i32(u * width as f32);
            let mut y = floor_i32(v * height as f32);
            if x >= width as i32 {
                x = width as i32 - 1;
            }
            if y >= height as i32 {
                y = height as i32 - 1;
            }
            let x = wrap_index(x, width, texture.wrap);
            let y = wrap_index(y, height, texture.wrap);
            Ok(texel_at(
                pixels,
                width,
                height,
                texture.format,
                layer,
                x,
                y,
                counters,
            ))
        }
        Filter::Linear => {
            let u = wrap_coord(u, texture.wrap);
            let v = wrap_coord(v, texture.wrap);
            let fx = u * width as f32 - 0.5;
            let fy = v * height as f32 - 0.5;
            let x0 = floor_i32(fx);
            let y0 = floor_i32(fy);
            let tx = fx - x0 as f32;
            let ty = fy - y0 as f32;
            let x0i = wrap_index(x0, width, texture.wrap);
            let x1i = wrap_index(x0 + 1, width, texture.wrap);
            let y0i = wrap_index(y0, height, texture.wrap);
            let y1i = wrap_index(y0 + 1, height, texture.wrap);
            let c00 = texel_at(
                pixels,
                width,
                height,
                texture.format,
                layer,
                x0i,
                y0i,
                counters,
            );
            let c10 = texel_at(
                pixels,
                width,
                height,
                texture.format,
                layer,
                x1i,
                y0i,
                counters,
            );
            let c01 = texel_at(
                pixels,
                width,
                height,
                texture.format,
                layer,
                x0i,
                y1i,
                counters,
            );
            let c11 = texel_at(
                pixels,
                width,
                height,
                texture.format,
                layer,
                x1i,
                y1i,
                counters,
            );
            let mut out = [0.0f32; 4];
            for (channel, value) in out.iter_mut().enumerate() {
                let top = c00[channel] * (1.0 - tx) + c10[channel] * tx;
                let bottom = c01[channel] * (1.0 - tx) + c11[channel] * tx;
                *value = top * (1.0 - ty) + bottom * ty;
            }
            Ok(out)
        }
    }
}

/// Deterministic base-2 logarithm for positive magnitudes.
pub(crate) fn log2_f32(value: f32) -> f32 {
    if value <= 0.0 || value.is_nan() {
        return f32::NEG_INFINITY;
    }
    ln(value) * INV_LN2
}

/// Texture-space LOD from screen-space normalized-coordinate derivatives.
///
/// This is the profile's deterministic approximation of ES derivative-based
/// LOD: the larger of the two texel-space footprint axes is used. It is exact
/// for orthographic workloads and an approximation under perspective
/// correction (documented in `docs/gles-profile.md`).
pub(crate) fn lod_from_derivatives(
    texture: &Texture,
    du_dx: f32,
    dv_dx: f32,
    du_dy: f32,
    dv_dy: f32,
) -> f32 {
    if texture.level_count() <= 1 {
        return 0.0;
    }
    let w = texture.width as f32;
    let h = texture.height as f32;
    let x = (du_dx * w) * (du_dx * w) + (dv_dx * h) * (dv_dx * h);
    let y = (du_dy * w) * (du_dy * w) + (dv_dy * h) * (dv_dy * h);
    let mut rho = x.max(y);
    if !rho.is_finite() || rho <= 0.0 {
        return 0.0;
    }
    rho = powf(rho, 0.5);
    let lod = log2_f32(rho);
    if lod.is_finite() && lod > 0.0 {
        lod
    } else {
        0.0
    }
}

/// Sample `texture` at normalised `(u, v)` with a deterministic LOD.
///
/// * Textures with only level zero keep the historical M0 path exactly: the
///   `mag` filter is used and `lod` is ignored. This keeps every accepted
///   Checkers/M0/M1 hash pinned.
/// * With more than one level, `lod <= 0` uses the `mag` filter on level zero.
///   Positive LOD uses `min`: `Nearest` rounds to one level and `Linear`
///   interpolates between adjacent levels (trilinear).
pub(crate) fn sample(
    texture: &Texture,
    u: f32,
    v: f32,
    layer: u32,
    lod: f32,
    counters: &mut Counters,
) -> Result<[f32; 4], Error> {
    if texture.level_count() == 1 {
        return sample_level(texture, 0, u, v, layer, texture.mag_filter, counters);
    }
    let lod = if lod.is_finite() { lod } else { 0.0 };
    if lod <= 0.0 {
        return sample_level(texture, 0, u, v, layer, texture.mag_filter, counters);
    }
    let max_level = texture.level_count() - 1;
    let clamped = lod.min(max_level as f32);
    match texture.min_filter {
        Filter::Nearest => {
            let level = round_i32(clamped).clamp(0, max_level as i32) as u32;
            sample_level(texture, level, u, v, layer, Filter::Nearest, counters)
        }
        Filter::Linear => {
            let lower = floor_i32(clamped).clamp(0, max_level as i32) as u32;
            let upper = (lower + 1).min(max_level);
            let fraction = clamped - lower as f32;
            let a = sample_level(texture, lower, u, v, layer, Filter::Linear, counters)?;
            if upper == lower || fraction == 0.0 {
                return Ok(a);
            }
            let b = sample_level(texture, upper, u, v, layer, Filter::Linear, counters)?;
            let mut out = [0.0f32; 4];
            for (channel, value) in out.iter_mut().enumerate() {
                *value = a[channel] * (1.0 - fraction) + b[channel] * fraction;
            }
            Ok(out)
        }
    }
}

/// Generate levels `1..level_count` by a deterministic box filter.
///
/// For every destination texel the up-to-2x2 source footprint is decoded to
/// linear RGBA, averaged, and re-encoded for the texture format. Odd source
/// dimensions clamp the second sample to the last row/column. Depth formats
/// and textures allocated with a single level are rejected/no-op respectively.
pub(crate) fn generate_mipmap(texture: &mut Texture) -> Result<(), Error> {
    if !texture.format.is_color() {
        return Err(Error::UnsupportedFormat);
    }
    if texture.level_count() <= 1 {
        return Ok(());
    }
    let layers = texture.layers;
    for level in 1..texture.level_count() {
        let (src_w, src_h) = mip_dimensions(texture.width, texture.height, level - 1);
        let (dst_w, dst_h) = mip_dimensions(texture.width, texture.height, level);
        let bpp = texture.format.bytes_per_pixel();
        let format = texture.format;
        let src_layer_len = src_w as usize * src_h as usize * bpp;
        let dst_layer_len = dst_w as usize * dst_h as usize * bpp;
        // Read from the previous level into a temporary so the mutable borrow
        // of this level does not alias the source.
        let src = texture
            .level_pixels(level - 1)
            .ok_or(Error::UnsupportedLevel)?
            .to_vec();
        let dst = texture
            .level_pixels_mut(level)
            .ok_or(Error::UnsupportedLevel)?;
        for layer in 0..layers as usize {
            let src_base = layer * src_layer_len;
            let dst_base = layer * dst_layer_len;
            for y in 0..dst_h as usize {
                for x in 0..dst_w as usize {
                    let x0 = (x * 2).min(src_w as usize - 1);
                    let y0 = (y * 2).min(src_h as usize - 1);
                    let x1 = (x0 + 1).min(src_w as usize - 1);
                    let y1 = (y0 + 1).min(src_h as usize - 1);
                    let mut sum = [0.0f32; 4];
                    for (sx, sy) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
                        let offset = src_base + (sy * src_w as usize + sx) * bpp;
                        let texel = decode_texel(format, &src[offset..offset + bpp]);
                        for (channel, value) in sum.iter_mut().enumerate() {
                            *value += texel[channel];
                        }
                    }
                    for value in &mut sum {
                        *value *= 0.25;
                    }
                    let out = dst_base + (y * dst_w as usize + x) * bpp;
                    encode_texel(format, sum, &mut dst[out..out + bpp]);
                }
            }
        }
    }
    Ok(())
}
