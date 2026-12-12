//! Print the named v0.1 workload frames, digests and counters.
//!
//! This is small evidence output only: no frame bytes are written to disk.

use ldlt_gpu_profile::*;

fn main() {
    let graphics = graphics_v01().expect("graphics-v01");
    println!(
        "graphics-v01 {}x{} sha256={} draws={} vertices={} fragments={} texture_samples={} bytes_written={} cycles={}",
        graphics.frame.width,
        graphics.frame.height,
        graphics.frame.sha256_hex(),
        graphics.counters.draws,
        graphics.counters.vertices,
        graphics.counters.fragments,
        graphics.counters.texture_samples,
        graphics.counters.bytes_written,
        graphics.counters.simulated_cycles,
    );

    let glsl = glsl_v01().expect("glsl-v01");
    println!(
        "glsl-v01 {}x{} sha256={} draws={} vertices={} fragments={} cycles={}",
        glsl.frame.width,
        glsl.frame.height,
        glsl.frame.sha256_hex(),
        glsl.counters.draws,
        glsl.counters.vertices,
        glsl.counters.fragments,
        glsl.counters.simulated_cycles,
    );

    for workload in [
        ComputeWorkload::SobelMagnitude,
        ComputeWorkload::TileDiffMax,
    ] {
        let result = compute_v01(workload).expect("compute-v01");
        println!(
            "{:?} {}x{} sha256={} dispatches={} workgroups={} invocations={} ssbo_reads={} ssbo_writes={} scratch_reads={} scratch_writes={} barriers={} cycles={}",
            workload,
            result.frame.width,
            result.frame.height,
            result.frame.sha256_hex(),
            result.counters.dispatches,
            result.counters.workgroups,
            result.counters.invocations,
            result.counters.ssbo_reads,
            result.counters.ssbo_writes,
            result.counters.scratch_reads,
            result.counters.scratch_writes,
            result.counters.barriers,
            result.counters.cycles,
        );
    }
}
