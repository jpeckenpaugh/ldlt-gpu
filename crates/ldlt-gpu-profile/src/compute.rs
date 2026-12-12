//! `compute-v01`: deterministic 128x128 compute workloads.
//!
//! The input pixels are generated in code, uploaded to SSBOs and processed by
//! the built-in `SobelMagnitude` workload. The optional `TileDiffMax` workload
//! renders its per-workgroup maxima back to a 128x128 display frame by
//! replicating each 8x8 tile.
//!
//! This is the deterministic native/wasm CPU compute profile, never WebGL2 and
//! never a GPU/WebGPU claim.

use alloc::vec;
use alloc::vec::Vec;

use ldlt_gles::compute::{ComputeProgram, ComputeUniforms, LOCAL_SIZE};
use ldlt_gles::*;

use crate::{ComputeResult, Frame};

pub const COMPUTE_WIDTH: u32 = 128;
pub const COMPUTE_HEIGHT: u32 = 128;

/// Pinned SHA-256 of the displayed Sobel frame.
pub const COMPUTE_SHA256: &str = "7729ac9181f8987d3f298cc1ea67987f30927eb48fee9e09f597b6007ca259be";

/// Pinned SHA-256 of the displayed TileDiffMax frame.
pub const TILEDIFF_SHA256: &str =
    "eba3927f651b0fee61f19a013d88194488680692208b990309482ca486b84729";

/// Selectable compute workloads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComputeWorkload {
    SobelMagnitude,
    TileDiffMax,
}

fn pack(r: u32, g: u32, b: u32, a: u32) -> u32 {
    (r << 24) | (g << 16) | (b << 8) | a
}

/// Fixed deterministic source image. No clock, randomness or host data.
fn input_image(width: u32, height: u32) -> Vec<u32> {
    let mut pixels = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            let r = (x * 3 + y * 5 + 17) & 0xff;
            let g = (x * 7 + y * 11 + 41) & 0xff;
            let b = (x * x + y * 3 + 67) & 0xff;
            let a = 255;
            pixels.push(pack(r, g, b, a));
        }
    }
    pixels
}

/// A second fixed image used by the `TileDiffMax` workload.
fn second_image(width: u32, height: u32) -> Vec<u32> {
    let mut pixels = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            let r = (x * 5 + y * 2 + 19) & 0xff;
            let g = (x * 3 + y * 13 + 71) & 0xff;
            let b = (x * 11 + y + 23) & 0xff;
            let a = 255;
            pixels.push(pack(r, g, b, a));
        }
    }
    pixels
}

fn upload(ctx: &mut Context, pixels: &[u32]) -> Result<BufferId, Error> {
    let buffer = ctx.create_storage_buffer(pixels.len() * 4)?;
    for (index, &pixel) in pixels.iter().enumerate() {
        ctx.storage_write_u32(buffer, index as u32, pixel)?;
    }
    Ok(buffer)
}

fn frame_from_pixels(width: u32, height: u32, pixels: &[u32]) -> Frame {
    let mut bytes = Vec::with_capacity(pixels.len() * 4);
    for &pixel in pixels {
        bytes.push((pixel >> 24) as u8);
        bytes.push(((pixel >> 16) & 0xff) as u8);
        bytes.push(((pixel >> 8) & 0xff) as u8);
        bytes.push((pixel & 0xff) as u8);
    }
    Frame::from_pixels(width, height, bytes)
}

fn read_pixels(ctx: &Context, buffer: BufferId, count: usize) -> Result<Vec<u32>, Error> {
    let mut pixels = Vec::with_capacity(count);
    for index in 0..count {
        pixels.push(ctx.storage_read_u32(buffer, index as u32)?);
    }
    Ok(pixels)
}

fn groups() -> [u32; 3] {
    [
        COMPUTE_WIDTH.div_ceil(LOCAL_SIZE[0]),
        COMPUTE_HEIGHT.div_ceil(LOCAL_SIZE[1]),
        1,
    ]
}

fn run_sobel() -> Result<ComputeResult, Error> {
    let mut ctx = Context::new(8, 8)?;
    let input_pixels = input_image(COMPUTE_WIDTH, COMPUTE_HEIGHT);
    let input = upload(&mut ctx, &input_pixels)?;
    let output = ctx.create_storage_buffer(input_pixels.len() * 4)?;
    ctx.bind_storage_buffer(0, input)?;
    ctx.bind_storage_buffer(1, output)?;
    ctx.set_compute_uniforms(ComputeUniforms {
        input: 0,
        input2: 0,
        output: 1,
        width: COMPUTE_WIDTH,
        height: COMPUTE_HEIGHT,
        kernel: [0; 9],
        divisor: 1,
        bias: 0,
        image: None,
    })?;
    let counters = ctx.dispatch(groups(), ComputeProgram::SobelMagnitude)?;
    let out_pixels = read_pixels(&ctx, output, (COMPUTE_WIDTH * COMPUTE_HEIGHT) as usize)?;
    let frame = frame_from_pixels(COMPUTE_WIDTH, COMPUTE_HEIGHT, &out_pixels);
    Ok(ComputeResult { frame, counters })
}

fn run_tilediff() -> Result<ComputeResult, Error> {
    let mut ctx = Context::new(8, 8)?;
    let a = input_image(COMPUTE_WIDTH, COMPUTE_HEIGHT);
    let b = second_image(COMPUTE_WIDTH, COMPUTE_HEIGHT);
    let input = upload(&mut ctx, &a)?;
    let input2 = upload(&mut ctx, &b)?;
    let groups_used = groups();
    let tile_count = (groups_used[0] * groups_used[1]) as usize;
    let output = ctx.create_storage_buffer(tile_count * 4)?;
    ctx.bind_storage_buffer(0, input)?;
    ctx.bind_storage_buffer(1, input2)?;
    ctx.bind_storage_buffer(2, output)?;
    ctx.set_compute_uniforms(ComputeUniforms {
        input: 0,
        input2: 1,
        output: 2,
        width: COMPUTE_WIDTH,
        height: COMPUTE_HEIGHT,
        kernel: [0; 9],
        divisor: 1,
        bias: 0,
        image: None,
    })?;
    let counters = ctx.dispatch(groups_used, ComputeProgram::TileDiffMax)?;
    let maxima = read_pixels(&ctx, output, tile_count)?;

    // Expand the per-workgroup result into the displayed 128x128 frame: each
    // 8x8 tile is filled with its deterministic maximum.
    let mut display = vec![0u32; (COMPUTE_WIDTH * COMPUTE_HEIGHT) as usize];
    let tiles_x = groups_used[0] as usize;
    for y in 0..COMPUTE_HEIGHT {
        for x in 0..COMPUTE_WIDTH {
            let tile = (y as usize / LOCAL_SIZE[1] as usize) * tiles_x
                + x as usize / LOCAL_SIZE[0] as usize;
            let value = maxima[tile] & 0xff;
            display[(y * COMPUTE_WIDTH + x) as usize] = pack(value, value, value, 255);
        }
    }
    let frame = frame_from_pixels(COMPUTE_WIDTH, COMPUTE_HEIGHT, &display);
    Ok(ComputeResult { frame, counters })
}

/// Run a selectable `compute-v01` workload.
pub fn compute_v01(workload: ComputeWorkload) -> Result<ComputeResult, Error> {
    match workload {
        ComputeWorkload::SobelMagnitude => run_sobel(),
        ComputeWorkload::TileDiffMax => run_tilediff(),
    }
}

/// Run the required Sobel magnitude workload.
pub fn compute_sobel_v01() -> Result<ComputeResult, Error> {
    run_sobel()
}

/// Run the optional per-tile maximum-difference workload.
pub fn compute_tilediff_v01() -> Result<ComputeResult, Error> {
    run_tilediff()
}
