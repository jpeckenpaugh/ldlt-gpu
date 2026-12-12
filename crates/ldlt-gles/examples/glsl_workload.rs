//! Named Sprint 3 shader workload.
//!
//! Renders the shared 64x64 pattern and checks its pinned SHA-256. See
//! `tests/common/glsl_workload.rs` for the shader source.

#[path = "../tests/common/glsl_workload.rs"]
mod glsl_workload;
#[path = "../tests/common/sha256.rs"]
mod sha256;

fn main() {
    let pixels = glsl_workload::render();
    let digest = sha256::hex(&sha256::sha256(&pixels));
    println!("glsl workload sha256 {digest}");
    assert_eq!(
        digest,
        glsl_workload::EXPECTED_SHA256,
        "named Sprint 3 shader workload frame changed"
    );
    println!("glsl workload: PASS");
}
