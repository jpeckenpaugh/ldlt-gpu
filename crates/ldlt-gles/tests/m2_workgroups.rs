//! Sprint 4 compute gates: workgroup scratch, defined barrier phases, a
//! multi-input SSBO workload, exact integer references, deterministic
//! counters and snapshot/restore between dispatches.
//!
//! The two new workloads are `SobelMagnitude` (tile-staged luma Sobel) and
//! `TileDiffMax` (two-input per-tile max difference with an ordered tree
//! reduction). Atomics are deliberately excluded; no test here claims them.

use ldlt_gles::compute::{
    ComputeCounters, ComputeProgram, ComputeUniforms, LOCAL_SIZE, STORAGE_BINDINGS,
};
use ldlt_gles::{BufferId, Context, Error, Format};

const IDENTITY: [i32; 9] = [0, 0, 0, 0, 1, 0, 0, 0, 0];

fn channel(pixel: u32, channel: usize) -> u32 {
    (pixel >> (24 - channel * 8)) & 0xff
}

fn pack(r: u32, g: u32, b: u32, a: u32) -> u32 {
    (r << 24) | (g << 16) | (b << 8) | a
}

fn pixel(x: u32, y: u32) -> u32 {
    let r = (x * 37 + y * 11 + 3) % 256;
    let g = (x * 5 + y * 53 + 17) % 256;
    let b = (x * 97 + y * 7 + 41) % 256;
    let a = (x * 13 + y * 29 + 9) % 256;
    pack(r, g, b, a)
}

fn image(width: u32, height: u32) -> Vec<u32> {
    let mut pixels = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            pixels.push(pixel(x, y));
        }
    }
    pixels
}

fn luma(value: u32) -> u32 {
    (77 * channel(value, 0) + 150 * channel(value, 1) + 29 * channel(value, 2)) >> 8
}

fn upload(ctx: &mut Context, buffer: BufferId, pixels: &[u32]) -> Result<(), Error> {
    for (index, &value) in pixels.iter().enumerate() {
        ctx.storage_write_u32(buffer, index as u32, value)?;
    }
    Ok(())
}

fn download(ctx: &Context, buffer: BufferId, count: usize) -> Result<Vec<u32>, Error> {
    let mut out = Vec::with_capacity(count);
    for index in 0..count {
        out.push(ctx.storage_read_u32(buffer, index as u32)?);
    }
    Ok(out)
}

fn groups_for(width: u32, height: u32) -> [u32; 3] {
    [
        width.div_ceil(LOCAL_SIZE[0]),
        height.div_ceil(LOCAL_SIZE[1]),
        1,
    ]
}

fn sobel_reference(input: &[u32], width: u32, height: u32) -> Vec<u32> {
    let mut output = vec![0u32; input.len()];
    for y in 0..height as i32 {
        for x in 0..width as i32 {
            let mut sum_x = 0i64;
            let mut sum_y = 0i64;
            for ky in -1..=1i32 {
                for kx in -1..=1i32 {
                    let sx = (x + kx).clamp(0, width as i32 - 1) as u32;
                    let sy = (y + ky).clamp(0, height as i32 - 1) as u32;
                    let sample = luma(input[(sy * width + sx) as usize]) as i64;
                    let weight_x = kx * if ky == 0 { 2 } else { 1 };
                    let weight_y = ky * if kx == 0 { 2 } else { 1 };
                    sum_x += weight_x as i64 * sample;
                    sum_y += weight_y as i64 * sample;
                }
            }
            let magnitude = (sum_x.abs() + sum_y.abs()).min(255) as u32;
            let centre = input[(y as u32 * width + x as u32) as usize];
            output[(y as u32 * width + x as u32) as usize] =
                pack(magnitude, magnitude, magnitude, channel(centre, 3));
        }
    }
    output
}

/// A no-barrier model: each invocation sees only its own phase-0 scratch write
/// and zeros for every other tile entry. It must differ from the real output.
fn sobel_without_barrier(input: &[u32], width: u32, height: u32) -> Vec<u32> {
    let mut output = vec![0u32; input.len()];
    for y in 0..height as i32 {
        for x in 0..width as i32 {
            let mut sum_x = 0i64;
            let mut sum_y = 0i64;
            for ky in -1..=1i32 {
                for kx in -1..=1i32 {
                    let sx = (x + kx).clamp(0, width as i32 - 1) as u32;
                    let sy = (y + ky).clamp(0, height as i32 - 1) as u32;
                    let sample = if sx == x as u32 && sy == y as u32 {
                        luma(input[(sy * width + sx) as usize]) as i64
                    } else {
                        0
                    };
                    let weight_x = kx * if ky == 0 { 2 } else { 1 };
                    let weight_y = ky * if kx == 0 { 2 } else { 1 };
                    sum_x += weight_x as i64 * sample;
                    sum_y += weight_y as i64 * sample;
                }
            }
            let magnitude = (sum_x.abs() + sum_y.abs()).min(255) as u32;
            let centre = input[(y as u32 * width + x as u32) as usize];
            output[(y as u32 * width + x as u32) as usize] =
                pack(magnitude, magnitude, magnitude, channel(centre, 3));
        }
    }
    output
}

fn sobel_counts(width: u32, height: u32, groups: [u32; 3]) -> (u64, u64, u64, u64) {
    let workgroups = groups[0] as u64 * groups[1] as u64;
    let mut ssbo_reads = (width * height) as u64; // phase-0 tile load
    let mut scratch_reads = 0u64;
    for y in 0..height {
        for x in 0..width {
            for ky in -1..=1i32 {
                for kx in -1..=1i32 {
                    let sx = (x as i32 + kx).clamp(0, width as i32 - 1) as u32;
                    let sy = (y as i32 + ky).clamp(0, height as i32 - 1) as u32;
                    if sx / LOCAL_SIZE[0] == x / LOCAL_SIZE[0]
                        && sy / LOCAL_SIZE[1] == y / LOCAL_SIZE[1]
                    {
                        scratch_reads += 1;
                    } else {
                        ssbo_reads += 1;
                    }
                }
            }
        }
    }
    (ssbo_reads, scratch_reads, workgroups * 64, workgroups)
}

fn run_sobel(
    width: u32,
    height: u32,
    input: &[u32],
    image: Option<ldlt_gles::TextureId>,
) -> (Vec<u32>, ComputeCounters) {
    let count = (width * height) as usize;
    let mut ctx = Context::new(16, 16).unwrap();
    let source = ctx.create_storage_buffer(count * 4).unwrap();
    let destination = ctx.create_storage_buffer(count * 4).unwrap();
    upload(&mut ctx, source, input).unwrap();
    ctx.bind_storage_buffer(0, source).unwrap();
    ctx.bind_storage_buffer(1, destination).unwrap();
    ctx.set_compute_uniforms(ComputeUniforms {
        input: 0,
        input2: 0,
        output: 1,
        width,
        height,
        kernel: IDENTITY,
        divisor: 1,
        bias: 0,
        image,
    })
    .unwrap();
    let counters = ctx
        .dispatch(groups_for(width, height), ComputeProgram::SobelMagnitude)
        .unwrap();
    (download(&ctx, destination, count).unwrap(), counters)
}

#[test]
fn sobel_matches_exact_integer_reference_and_stores_image() {
    let (width, height) = (11u32, 9u32);
    let count = (width * height) as usize;
    let input = image(width, height);
    let expected = sobel_reference(&input, width, height);
    let groups = groups_for(width, height);

    let mut ctx = Context::new(16, 16).unwrap();
    let source = ctx.create_storage_buffer(count * 4).unwrap();
    let destination = ctx.create_storage_buffer(count * 4).unwrap();
    upload(&mut ctx, source, &input).unwrap();
    ctx.bind_storage_buffer(0, source).unwrap();
    ctx.bind_storage_buffer(1, destination).unwrap();
    let texture = ctx.create_texture_2d(16, 16, Format::Rgba8);
    let fbo = ctx.create_framebuffer();
    ctx.framebuffer_texture_2d(fbo, ldlt_gles::Attachment::Color0, texture, 0, 0)
        .unwrap();
    ctx.bind_framebuffer(Some(fbo)).unwrap();

    ctx.set_compute_uniforms(ComputeUniforms {
        input: 0,
        input2: 0,
        output: 1,
        width,
        height,
        kernel: IDENTITY,
        divisor: 1,
        bias: 0,
        image: Some(texture),
    })
    .unwrap();
    let counters = ctx
        .dispatch(groups, ComputeProgram::SobelMagnitude)
        .unwrap();
    let observed = download(&ctx, destination, count).unwrap();
    assert_eq!(observed, expected, "sobel differs from integer reference");

    let (ssbo_reads, scratch_reads, scratch_writes, barriers) = sobel_counts(width, height, groups);
    assert_eq!(counters.workgroups, 4);
    assert_eq!(counters.invocations, 4 * 64);
    assert_eq!(counters.ssbo_reads, ssbo_reads);
    assert_eq!(counters.ssbo_writes, count as u64);
    assert_eq!(counters.scratch_reads, scratch_reads);
    assert_eq!(counters.scratch_writes, scratch_writes);
    assert_eq!(counters.barriers, barriers);
    assert_eq!(counters.image_stores, count as u64);
    assert_eq!(counters.bytes_written, (count as u64) * 8);
    assert_eq!(
        counters.cycles,
        4 * 16
            + 4 * 64
            + ssbo_reads * 2
            + (count as u64) * 2
            + (count as u64) * 4
            + scratch_reads
            + scratch_writes
            + barriers * 2
    );

    let mut readback = vec![0u8; count * 4];
    ctx.read_pixels(0, 0, width, height, &mut readback).unwrap();
    let mut expected_bytes = Vec::with_capacity(count * 4);
    for value in &expected {
        for slot in 0..4 {
            expected_bytes.push(channel(*value, slot) as u8);
        }
    }
    assert_eq!(readback, expected_bytes, "sobel image store differs");
}

#[test]
fn sobel_barrier_publishes_complete_tile_before_phase_one() {
    // One workgroup covers the whole 5x4 image, so every neighbour is read
    // from workgroup scratch. An overlapping phase 1 would see zeros for the
    // other invocations' entries and produce the no-barrier result below.
    let (width, height) = (5u32, 4u32);
    let count = (width * height) as usize;
    let input = image(width, height);
    let expected = sobel_reference(&input, width, height);
    let overlapped = sobel_without_barrier(&input, width, height);
    assert_ne!(
        expected, overlapped,
        "test image cannot distinguish phase overlap"
    );

    let (observed, counters) = run_sobel(width, height, &input, None);
    assert_eq!(observed, expected);
    assert_ne!(
        observed, overlapped,
        "phase 1 observed incomplete workgroup scratch"
    );
    assert_eq!(counters.barriers, 1);
    assert_eq!(counters.scratch_writes, 64);
    assert_eq!(counters.scratch_reads, (count as u64) * 9);
}

fn diff_at(a: u32, b: u32) -> u32 {
    (0..4)
        .map(|slot| channel(a, slot).abs_diff(channel(b, slot)))
        .max()
        .unwrap_or(0)
}

fn tile_diff_reference(
    input: &[u32],
    input2: &[u32],
    width: u32,
    height: u32,
    groups: [u32; 3],
) -> Vec<u32> {
    let mut output = vec![0u32; (groups[0] * groups[1]) as usize];
    for gy in 0..groups[1] {
        for gx in 0..groups[0] {
            let mut maximum = 0u32;
            for ly in 0..LOCAL_SIZE[1] {
                for lx in 0..LOCAL_SIZE[0] {
                    let x = gx * LOCAL_SIZE[0] + lx;
                    let y = gy * LOCAL_SIZE[1] + ly;
                    if x < width && y < height {
                        let index = (y * width + x) as usize;
                        maximum = maximum.max(diff_at(input[index], input2[index]));
                    }
                }
            }
            output[(gy * groups[0] + gx) as usize] = maximum;
        }
    }
    output
}

fn run_tile_diff(
    width: u32,
    height: u32,
    input: &[u32],
    input2: &[u32],
    groups: [u32; 3],
) -> (Vec<u32>, ComputeCounters) {
    let count = (width * height) as usize;
    let words = (groups[0] * groups[1]) as usize;
    let mut ctx = Context::new(16, 16).unwrap();
    let source = ctx.create_storage_buffer(count * 4).unwrap();
    let second = ctx.create_storage_buffer(count * 4).unwrap();
    let destination = ctx.create_storage_buffer(words * 4).unwrap();
    upload(&mut ctx, source, input).unwrap();
    upload(&mut ctx, second, input2).unwrap();
    ctx.bind_storage_buffer(0, source).unwrap();
    ctx.bind_storage_buffer(1, destination).unwrap();
    ctx.bind_storage_buffer(2, second).unwrap();
    ctx.set_compute_uniforms(ComputeUniforms {
        input: 0,
        input2: 2,
        output: 1,
        width,
        height,
        kernel: IDENTITY,
        divisor: 1,
        bias: 0,
        image: None,
    })
    .unwrap();
    let counters = ctx.dispatch(groups, ComputeProgram::TileDiffMax).unwrap();
    (download(&ctx, destination, words).unwrap(), counters)
}

#[test]
fn tile_diff_max_matches_exact_reference_and_counters() {
    let (width, height) = (11u32, 9u32);
    let groups = groups_for(width, height);
    let input = image(width, height);
    let mut input2 = Vec::with_capacity(input.len());
    for y in 0..height {
        for x in 0..width {
            input2.push(pixel(x + 3, y + 5));
        }
    }
    let expected = tile_diff_reference(&input, &input2, width, height, groups);

    let (observed, counters) = run_tile_diff(width, height, &input, &input2, groups);
    assert_eq!(observed, expected, "tile diff differs from reference");

    let workgroups = 4u64;
    let pixels = (width * height) as u64;
    assert_eq!(counters.dispatches, 1);
    assert_eq!(counters.workgroups, workgroups);
    assert_eq!(counters.invocations, workgroups * 64);
    assert_eq!(counters.ssbo_reads, pixels * 2);
    assert_eq!(counters.ssbo_writes, workgroups);
    assert_eq!(counters.scratch_writes, 127 * workgroups);
    assert_eq!(counters.scratch_reads, 126 * workgroups);
    assert_eq!(counters.barriers, 7 * workgroups);
    assert_eq!(counters.texture_samples, 0);
    assert_eq!(counters.image_stores, 0);
    assert_eq!(counters.bytes_written, workgroups * 4);
    assert_eq!(
        counters.cycles,
        workgroups * 16
            + workgroups * 64
            + pixels * 2 * 2
            + workgroups * 2
            + 126 * workgroups
            + 127 * workgroups
            + 7 * workgroups * 2
    );
}

#[test]
fn tile_diff_max_reduction_barrier_is_observable() {
    // The difference increases with the local pixel index, so the first
    // scratch entry is never the tile maximum. A reduction that started before
    // phase 0 finished (or skipped a level) would return the first entry.
    let (width, height) = (12u32, 10u32);
    let groups = groups_for(width, height);
    let mut input = Vec::with_capacity((width * height) as usize);
    let mut input2 = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            input.push(0);
            let local = (x % LOCAL_SIZE[0]) + (y % LOCAL_SIZE[1]) * LOCAL_SIZE[0] + 1;
            input2.push(pack(local, local, local, local));
        }
    }
    let expected = tile_diff_reference(&input, &input2, width, height, groups);
    assert!(expected.iter().all(|&value| value > 1));

    let (observed, counters) = run_tile_diff(width, height, &input, &input2, groups);
    assert_eq!(observed, expected);
    assert_ne!(
        observed,
        vec![1u32; expected.len()],
        "reduction observed incomplete workgroup scratch"
    );
    assert_eq!(counters.barriers, 7 * 4);
    assert_eq!(counters.scratch_writes, 127 * 4);
}

#[test]
fn new_workloads_are_deterministic_across_runs() {
    let (width, height) = (9u32, 7u32);
    let input = image(width, height);
    let mut input2 = Vec::with_capacity(input.len());
    for y in 0..height {
        for x in 0..width {
            input2.push(pixel(x + 2, y + 1));
        }
    }
    let groups = groups_for(width, height);

    let first = run_sobel(width, height, &input, None);
    let second = run_sobel(width, height, &input, None);
    assert_eq!(first, second);

    let first = run_tile_diff(width, height, &input, &input2, groups);
    let second = run_tile_diff(width, height, &input, &input2, groups);
    assert_eq!(first, second);
}

#[test]
fn snapshot_between_dispatches_round_trips_new_workload_state() {
    let (width, height) = (13u32, 10u32);
    let count = (width * height) as usize;
    let groups = groups_for(width, height);
    let words = (groups[0] * groups[1]) as usize;
    let input = image(width, height);
    let mut input2 = Vec::with_capacity(input.len());
    for y in 0..height {
        for x in 0..width {
            input2.push(pixel(x + 4, y + 6));
        }
    }
    let expected = tile_diff_reference(&input, &input2, width, height, groups);

    let mut ctx = Context::new(16, 16).unwrap();
    let source = ctx.create_storage_buffer(count * 4).unwrap();
    let second = ctx.create_storage_buffer(count * 4).unwrap();
    let destination = ctx.create_storage_buffer(words * 4).unwrap();
    upload(&mut ctx, source, &input).unwrap();
    upload(&mut ctx, second, &input2).unwrap();
    ctx.bind_storage_buffer(0, source).unwrap();
    ctx.bind_storage_buffer(1, destination).unwrap();
    ctx.bind_storage_buffer(2, second).unwrap();
    ctx.set_compute_uniforms(ComputeUniforms {
        input: 0,
        input2: 2,
        output: 1,
        width,
        height,
        kernel: IDENTITY,
        divisor: 1,
        bias: 0,
        image: None,
    })
    .unwrap();
    let counters = ctx.dispatch(groups, ComputeProgram::TileDiffMax).unwrap();
    assert_eq!(download(&ctx, destination, words).unwrap(), expected);

    let snapshot = ctx.snapshot();

    // Destroy the live bindings, uniforms and output after the snapshot.
    ctx.unbind_storage_buffer(2).unwrap();
    ctx.storage_write_u32(destination, 0, 0).unwrap();
    let mut changed = ctx.compute_uniforms();
    changed.width = 1;
    ctx.set_compute_uniforms(changed).unwrap();

    ctx.restore(&snapshot).unwrap();
    assert_eq!(ctx.compute_counters(), counters);
    assert_eq!(ctx.compute_uniforms().input2, 2);
    assert_eq!(ctx.compute_uniforms().width, width);
    assert_eq!(download(&ctx, destination, words).unwrap(), expected);

    let mut restored = Context::new(16, 16).unwrap();
    restored.restore(&snapshot).unwrap();
    assert_eq!(restored.compute_counters(), counters);
    assert_eq!(restored.compute_uniforms().input2, 2);
    assert_eq!(download(&restored, destination, words).unwrap(), expected);

    let resumed = restored
        .dispatch(groups, ComputeProgram::TileDiffMax)
        .unwrap();
    assert_eq!(resumed.dispatches, counters.dispatches + 1);
    assert_eq!(resumed.scratch_writes, counters.scratch_writes * 2);
    assert_eq!(download(&restored, destination, words).unwrap(), expected);
}

#[test]
fn new_workload_bad_bindings_and_uniforms_do_not_panic() {
    let (width, height) = (16u32, 16u32);
    let count = (width * height) as usize;
    let mut ctx = Context::new(8, 8).unwrap();
    let source = ctx.create_storage_buffer(count * 4).unwrap();
    let second = ctx.create_storage_buffer(count * 4).unwrap();
    let output = ctx.create_storage_buffer(count * 4).unwrap();
    let tiny = ctx.create_storage_buffer(4).unwrap();
    upload(&mut ctx, source, &image(width, height)).unwrap();
    upload(&mut ctx, second, &image(width, height)).unwrap();
    ctx.bind_storage_buffer(0, source).unwrap();
    ctx.bind_storage_buffer(1, output).unwrap();
    ctx.bind_storage_buffer(2, second).unwrap();

    let valid = ComputeUniforms {
        input: 0,
        input2: 2,
        output: 1,
        width,
        height,
        kernel: IDENTITY,
        divisor: 1,
        bias: 0,
        image: None,
    };

    ctx.set_compute_uniforms(valid).unwrap();
    ctx.dispatch([2, 2, 1], ComputeProgram::TileDiffMax)
        .unwrap();

    let mut bad = valid;
    bad.input2 = STORAGE_BINDINGS;
    assert_eq!(ctx.set_compute_uniforms(bad), Err(Error::InvalidParameter));

    let texture = ctx.create_texture_2d(16, 16, Format::Rgba8);
    let mut bad = valid;
    bad.image = Some(texture);
    ctx.set_compute_uniforms(bad).unwrap();
    assert_eq!(
        ctx.dispatch([2, 2, 1], ComputeProgram::TileDiffMax),
        Err(Error::InvalidParameter)
    );

    ctx.unbind_storage_buffer(2).unwrap();
    ctx.set_compute_uniforms(valid).unwrap();
    assert_eq!(
        ctx.dispatch([2, 2, 1], ComputeProgram::TileDiffMax),
        Err(Error::MissingBinding)
    );

    // Aliasing a source with the output is rejected.
    ctx.bind_storage_buffer(2, output).unwrap();
    assert_eq!(
        ctx.dispatch([2, 2, 1], ComputeProgram::TileDiffMax),
        Err(Error::InvalidParameter)
    );

    // A destination too small for the per-workgroup words is rejected.
    ctx.bind_storage_buffer(2, second).unwrap();
    ctx.bind_storage_buffer(1, tiny).unwrap();
    assert_eq!(
        ctx.dispatch([2, 2, 1], ComputeProgram::TileDiffMax),
        Err(Error::BufferOutOfBounds)
    );

    // Sobel still rejects an under-covered dispatch and absurd groups.
    ctx.bind_storage_buffer(1, output).unwrap();
    ctx.set_compute_uniforms(ComputeUniforms {
        input: 0,
        input2: 0,
        output: 1,
        width,
        height,
        kernel: IDENTITY,
        divisor: 1,
        bias: 0,
        image: None,
    })
    .unwrap();
    assert_eq!(
        ctx.dispatch([1, 2, 1], ComputeProgram::SobelMagnitude),
        Err(Error::InvalidDimensions)
    );
    assert_eq!(
        ctx.dispatch([u32::MAX, u32::MAX, u32::MAX], ComputeProgram::TileDiffMax),
        Err(Error::InvalidDimensions)
    );
}
