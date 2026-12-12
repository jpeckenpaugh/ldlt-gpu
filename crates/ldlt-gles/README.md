# ldlt-gles

[![Crates.io](https://img.shields.io/crates/v/ldlt-gles.svg)](https://crates.io/crates/ldlt-gles)
[![Docs.rs](https://docs.rs/ldlt-gles/badge.svg)](https://docs.rs/ldlt-gles)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

A deterministic, software **OpenGL ES 3.0-style 2D capability profile** for
Lodolite workloads, written in `no_std` Rust with `alloc`, zero production
dependencies and `#![forbid(unsafe_code)]`.

This crate is a *capability profile*, not an implementation of the OpenGL ES
specification. It implements the subset of the ES 3.0 pipeline that the
Lodolite 2D and model-spin workloads need, with deterministic command replay,
fixed-cost counters and byte-stable snapshots. It is useful when you want
reproducible rendering and simple, inspectable state rather than GPU parity or
conformance.

## Capability profile

| Milestone | Surface |
| --- | --- |
| M0 | Buffers, interleaved attributes, instancing with divisors, RGBA8 / RGBA8_SRGB 2D and array textures, framebuffer objects with four colour attachments, depth/stencil/blend/scissor state, readback and versioned snapshots. |
| M1 | Checkers/UI workloads, deterministic counters, cached-vs-direct UI compositing. |
| M2 | Built-in compute workloads (`Convolve3x3`, `Normalize`), storage buffers, optional image stores, phase barriers and deterministic dispatch order. |
| M3 | Synchronous debug wrapper with a fixed-capacity message ring, stable message ids and label/group state. |
| M4 | Restricted GLSL ES 3.00 front end (lexer, parser, compiler, IR interpreter) covering the workload subset used by the tests. |
| v0.1 Sprint 1 | Indexed draws and element buffers (u16/u32), points, lines, line strips/loops, triangle strips/fans, front/back culling, complete clip-plane clipping and perspective-correct interpolation. |
| v0.1 Sprint 2A | Preallocated mip chains with deterministic generation and LOD selection, `R8`/`RG8` colour formats, `Depth32F`/`Depth24Stencil8` texture attachments, framebuffer blit/invalidate and per-attachment draw-buffer selection. UBOs and transform feedback were deferred by admission. |
| v0.1 Sprint 3 | GLSL loops, user functions, local arrays/structs, `switch`, logical operators, integer/boolean vectors, `mat2`/`mat3`/`mat4`, common built-ins, `gl_FragCoord` and distinct MRT outputs. Derivatives and uniform blocks were deferred. |
| v0.1 Sprint 4 | Additional deterministic compute workloads (`SobelMagnitude`, `TileDiffMax`), workgroup scratch and barrier phases, multi-input SSBOs and snapshot between dispatches. Atomics were explicitly excluded. |

Deliberate limitations are documented on the crate and module items. Base
instance/vertex and indirect draws remain deferred, as do geometry and
tessellation shaders, compressed formats, cube-map arrays, multiview, transform
feedback and uniform buffer objects. The GLSL front end is a documented
workload subset, not a general ES 3.20 compiler, and derivatives/uniform blocks
are rejected with deterministic diagnostics.

## Usage

```toml
[dependencies]
ldlt-gles = "0.1"
```

```rust
use ldlt_gles::{ortho_pixels, BuiltinProgram, ClearMask, Context, Uniform, Usage};

let positions: Vec<u8> = [0.0f32, 0.0, 64.0, 0.0, 0.0, 64.0]
    .into_iter()
    .flat_map(f32::to_le_bytes)
    .collect();

let mut ctx = Context::new(64, 64).expect("context");
let buffer = ctx.create_buffer();
ctx.buffer_data(buffer, &positions, Usage::Static).expect("upload");
let vao = ctx.create_vao();
ctx.vertex_attrib(vao, 0, buffer, 2, 8, 0, 0).expect("attrib");
let program = ctx.create_program(BuiltinProgram::Solid);
ctx.use_program(program).expect("program");
ctx.uniform_mat4(Uniform::Mvp, &ortho_pixels(64, 64)).expect("mvp");
ctx.bind_vao(vao).expect("vao");
ctx.clear(ClearMask::COLOR, [0.0, 0.0, 0.0, 1.0], 1.0, 0)
    .expect("clear");
ctx.draw_arrays(ldlt_gles::Mode::Triangles, 0, 3).expect("draw");
```

The crate is `no_std` and builds for `wasm32-unknown-unknown`. Host tests use
`std`; the library itself does not.

## Testing

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo test --release
cargo build --target wasm32-unknown-unknown
RUSTDOCFLAGS='-D warnings' cargo doc --no-deps
cargo package
cargo publish --dry-run
```

The packaged crate is self-contained: tests and examples use the compact
fixtures under `fixtures/` (`checkers-replay.json` and
`gem-spin/gem_spin.bin`). The M1b UI-composite suite is the slowest part of the
test run (roughly 50 seconds in a debug build) because it renders the full
1280x720 workload several times.

### Provenance and exclusions

The code and accepted MILESTONE tests were extracted from the
`lodolite-gpu-livive-net` workspace (`poc/gles`) and re-synchronised through the
v0.1 Sprint 4 source. The following pieces were
intentionally **not** copied into this package:

* `tests/m1.rs` and `examples/checkers_bench.rs` compared the GLES pipeline
  against the workspace-only `lodolite-raster` crate through a path
  dev-dependency. Keeping them would make `cargo package` depend on
  `../raster`, which cannot be published. The GLES Checkers path remains
  covered by `tests/checkers.rs`, `tests/glsl.rs` and the M1b suite.
* Large spin-rendering PNG/JSON fixture trees. Only the compact `LGSP` binary
  needed by the Gem Spin test and example is packaged.

No accepted GLES behaviour was changed to make these exclusions.

The crate was re-synchronised with the Sprint 1–4 `poc/gles` source for the
profile v0.1 release candidate. `0.1.0` has not been publicly published yet, so
the expanded API remains the first `0.1.0` release candidate; no version bump is
needed.

## Minimum supported Rust version

Rust **1.88**. The source uses `slice::as_chunks`, `u32::is_multiple_of` and
`u32::div_ceil`; 1.70 was evaluated and is not sufficient for the current
source without compatibility rewrites.

## License

MIT. See [LICENSE](LICENSE).
