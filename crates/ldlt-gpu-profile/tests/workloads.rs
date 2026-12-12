//! Exact-frame gates for the named v0.1 workloads.
//!
//! Each workload is rendered twice and compared byte-for-byte. The pinned
//! SHA-256 values are the oracle; dimensions and counters are checked where
//! they define the workload shape.

use ldlt_gles::*;
use ldlt_gpu_profile::*;

fn read_default(ctx: &Context) -> Vec<u8> {
    let (w, h) = ctx.dimensions();
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    ctx.read_pixels(0, 0, w, h, &mut pixels).expect("readback");
    pixels
}

#[test]
fn graphics_v01_matches_pinned_frame_and_is_repeatable() {
    let first = graphics_v01().expect("graphics-v01");
    let second = graphics_v01().expect("graphics-v01 repeat");
    assert_eq!(first.frame.width, GRAPHICS_WIDTH);
    assert_eq!(first.frame.height, GRAPHICS_HEIGHT);
    assert_eq!(first.frame.pixels.len(), 320 * 320 * 4);
    assert_eq!(first.frame.sha256_hex(), GRAPHICS_SHA256);
    assert_eq!(second.frame.sha256_hex(), GRAPHICS_SHA256);
    assert_eq!(first.frame.pixels, second.frame.pixels);
    assert_eq!(first.counters, second.counters);
    assert!(first.counters.draws > 0);
    assert!(first.counters.texture_samples > 0);
}

#[test]
fn graphics_v01_snapshot_restore_preserves_the_frame() {
    let mut rendered = graphics_v01_render().expect("graphics-v01 render");
    let expected = rendered.result.frame.clone();
    let snapshot = rendered.context.snapshot();

    // Mutate the default framebuffer, then restore the whole rendered scene.
    rendered
        .context
        .clear(ClearMask::COLOR, [1.0, 0.0, 0.0, 1.0], 1.0, 0)
        .expect("mutate");
    assert_ne!(read_default(&rendered.context), expected.pixels);

    rendered
        .context
        .restore(&snapshot)
        .expect("restore graphics snapshot");
    let restored = read_default(&rendered.context);
    assert_eq!(restored, expected.pixels);
    assert_eq!(
        restored.len(),
        (GRAPHICS_WIDTH * GRAPHICS_HEIGHT * 4) as usize
    );
    assert_eq!(rendered.context.counters(), rendered.result.counters);
}

#[test]
fn glsl_v01_matches_pinned_frame_and_is_repeatable() {
    let first = glsl_v01().expect("glsl-v01");
    let second = glsl_v01().expect("glsl-v01 repeat");
    assert_eq!(first.frame.width, GLSL_WIDTH);
    assert_eq!(first.frame.height, GLSL_HEIGHT);
    assert_eq!(first.frame.pixels.len(), 256 * 256 * 4);
    assert_eq!(first.frame.sha256_hex(), GLSL_SHA256);
    assert_eq!(second.frame.sha256_hex(), GLSL_SHA256);
    assert_eq!(first.frame.pixels, second.frame.pixels);
    assert_eq!(first.counters, second.counters);
}

#[test]
fn compute_sobel_v01_matches_pinned_frame_and_is_repeatable() {
    let first = compute_sobel_v01().expect("sobel");
    let second = compute_sobel_v01().expect("sobel repeat");
    assert_eq!(first.frame.width, COMPUTE_WIDTH);
    assert_eq!(first.frame.height, COMPUTE_HEIGHT);
    assert_eq!(first.frame.pixels.len(), 128 * 128 * 4);
    assert_eq!(first.frame.sha256_hex(), COMPUTE_SHA256);
    assert_eq!(second.frame.sha256_hex(), COMPUTE_SHA256);
    assert_eq!(first.frame.pixels, second.frame.pixels);
    assert_eq!(first.counters, second.counters);
    assert_eq!(first.counters.dispatches, 1);
    assert_eq!(first.counters.workgroups, 256);
    assert!(first.counters.scratch_reads > 0);
    assert!(first.counters.barriers > 0);
}

#[test]
fn compute_tilediff_v01_matches_pinned_frame_and_is_repeatable() {
    let first = compute_tilediff_v01().expect("tilediff");
    let second = compute_tilediff_v01().expect("tilediff repeat");
    assert_eq!(first.frame.width, COMPUTE_WIDTH);
    assert_eq!(first.frame.height, COMPUTE_HEIGHT);
    assert_eq!(first.frame.pixels.len(), 128 * 128 * 4);
    assert_eq!(first.frame.sha256_hex(), TILEDIFF_SHA256);
    assert_eq!(second.frame.sha256_hex(), TILEDIFF_SHA256);
    assert_eq!(first.frame.pixels, second.frame.pixels);
    assert_eq!(first.counters, second.counters);
    assert_eq!(first.counters.dispatches, 1);
    assert_eq!(first.counters.workgroups, 256);
    assert!(first.counters.scratch_reads > 0);
    assert!(first.counters.barriers > 0);
}

#[test]
fn compute_v01_selector_covers_both_workloads() {
    let sobel = compute_v01(ComputeWorkload::SobelMagnitude).expect("select sobel");
    let tilediff = compute_v01(ComputeWorkload::TileDiffMax).expect("select tilediff");
    assert_eq!(sobel.frame.sha256_hex(), COMPUTE_SHA256);
    assert_eq!(tilediff.frame.sha256_hex(), TILEDIFF_SHA256);
}
