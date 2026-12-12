# Changelog

All notable changes to this crate are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the crate follows
semantic versioning.

## [Unreleased]

### Added

* Synchronised the crate with the v0.1 Sprint 1–4 `poc/gles` source: indexed
  draws and element buffers, points/lines/strips/fans, culling, complete
  clip-plane clipping and perspective-correct interpolation.
* Mip chains with deterministic generation and LOD selection, `R8`/`RG8`
  colour formats, `Depth32F`/`Depth24Stencil8` texture attachments,
  framebuffer blit/invalidate and per-attachment draw-buffer selection.
* Expanded restricted GLSL subset (loops, functions, local arrays/structs,
  `switch`, logical operators, integer/boolean vectors, `mat2`/`mat3`/`mat4`,
  common built-ins, `gl_FragCoord`, distinct MRT outputs).
* `SobelMagnitude` and `TileDiffMax` compute workloads with workgroup scratch,
  barrier phases and snapshot between dispatches.
* New package tests `primitives.rs`, `sprint2a.rs` and `m2_workgroups.rs`, plus
  the shared GLSL workload fixture.

### Changed

* README and GLES profile/GLSL/matrix documents updated for the v0.1 profile
  delta.
* The `LGLE` snapshot format is now version 2. Current snapshots round-trip;
  version-1 streams are rejected with `Error::SnapshotVersion`. Only
  same-build snapshots are supported.
* `#![deny(missing_docs)]` retained; the expanded public API is documented.

### Notes

* Version remains `0.1.0`. This is the first public release candidate; the API
  expanded before any public publication, so no version bump is needed.
* `tests/m1.rs` and `examples/checkers_bench.rs` remain excluded because they
  depend on the workspace-only `lodolite-raster` path crate.
* M0–M4 workload hashes are unchanged by this synchronisation.

## [0.1.0] - 2026-12-11

### Added

* Initial standalone publication of the deterministic GLES 3.0-style
  capability profile extracted from the Lodolite GPU workspace.
* M0 context, buffers, vertex arrays, textures, framebuffers, pipeline state,
  snapshots and deterministic counters.
* M1 Checkers/UI workloads and M1b UI composite probes.
* M2 built-in compute workloads with storage buffers and phase barriers.
* M3 synchronous debug wrapper with stable message ids.
* M4 restricted GLSL ES 3.00 front end and interpreter.
* Compact package-local fixtures for Checkers and Gem Spin.
* CI covering formatting, clippy, debug/release tests, wasm build, rustdoc,
  packaging, tarball verification and `cargo publish --dry-run`.

### Notes

* The crate is `no_std` + `alloc`, forbids unsafe code and has no production
  dependencies.
* `tests/m1.rs` and `examples/checkers_bench.rs` are excluded from this package
  because they depended on the workspace-only `lodolite-raster` crate. GLES
  Checkers coverage remains in `tests/checkers.rs`, `tests/glsl.rs` and
  `tests/m1b.rs`.
* Minimum supported Rust version: 1.88.

[0.1.0]: https://github.com/jpeckenpaugh/ldlt-gles/releases/tag/v0.1.0
