# Changelog

All notable changes to this crate are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the crate follows
semantic versioning.

## [0.1.0] - 2026-12-11

### Added

* Initial standalone publication of the deterministic arm-rs GPU device
  extracted from `arm-rs-livive-net/rust/gpu-device`.
* `GpuDevice` wrapping `ldlt-gles` with solid/textured programs, a reusable
  vertex buffer and VAO pair, and the 8×8 built-in gem texture.
* Whole-frame validation of the frozen `ldlt-gpu-protocol` syscall-400 stream
  before any renderer mutation, plus errno mapping.
* Deterministic RGBA8 readback, cumulative `Stats`, `GEM_TEXTURE`, and the
  shared 64-bit FNV-1a frame hash.
* The six original inline tests, including the reference scene hash and
  rejection controls.
* CI covering formatting, clippy, debug/release tests, wasm build, rustdoc
  with denied warnings, packaging, and publish dry-run.

### Notes

* The crate is `no_std` + `alloc` and forbids unsafe code.
* Imports use the published crate names `ldlt_gpu_protocol` and `ldlt_gles`
  instead of the previous `gpu_protocol` / `lodolite_gles` aliases.
* Minimum supported Rust version: 1.88, inherited from `ldlt-gles`.

[0.1.0]: https://github.com/jpeckenpaugh/ldlt-gpu-device/releases/tag/v0.1.0
