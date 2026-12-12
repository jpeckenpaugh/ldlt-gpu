# Lodolite GLES profile — M0 to M4

Status: **M0–M4 accepted by the PM after independent review and merged to
`main`.** This document is the PM dispatch contract for the
OpenGL ES capability initiative. It is
intentionally a *capability profile*, not an ES 3.2 conformance claim. "3.2.6" is
a revision of the 3.2 specification; the feature set was frozen in 2015. We adopt
the workload-driven subset below. The row-by-row ES 3.2 core gap analysis at
commit `d599520` is in [gles-es32-matrix.md](gles-es32-matrix.md).

## Objective

Add a deterministic, snapshot-restorable OpenGL ES-style pipeline to Lodolite
that can run the existing 2D workloads at parity, then extend it with compute and
debug capability only where a named workload needs them.

## Non-goals

- No conformance test suite, no `GLES 3.2` profile string.
- No geometry shaders, no tessellation, no ASTC/ETC2, no cube-map arrays,
  no multiview, no transform feedback, no occlusion queries.
- No desktop GL, Vulkan, or WebGPU API surface.
- The accepted M0 baseline assembled `Mode::Triangles` only. v0.1 Sprint 1
  supersedes that limit with indexed draws and points/lines/strips/fans; see
  [v0.1 profile delta](#v01-profile-delta--sprint-1). Base-instance, base-vertex
  and indirect draws remain deferred.
- No changes to `poc/quant`, `poc/raster`, `poc/wasm`, `tools/`, `fixtures/`,
  the pinned submodules, or the accepted `PROJECT.md` records.

## Capability tiers

| Tier | Content | Browser path |
|---|---|---|
| M0 | ES 3.0-style 2D pipeline: VAO/VBO, instancing + divisor, 2D/array textures, sRGB, FBO + MRT, blend, stencil, scissor, snapshot. MRT limit: every attachment receives the same shaded colour; per-attachment outputs are deferred | WebGL2-equivalent |
| M1 | Measurement and admission: draw/cycle/byte counters, Checkers parity, fair render/readback timing | WebGL2-equivalent |
| M1b | Second named workload: 2D UI composite exercising FBO, texture arrays, sRGB, blend and stencil; cached-vs-redraw measurement | WebGL2-equivalent |
| M2 | ES 3.1 compute: four built-in workloads (`Convolve3x3`, `Normalize`, `SobelMagnitude`, `TileDiffMax`), workgroups, SSBO read/write, workgroup scratch and barriers, image store, and a defined no-op public `barrier`; atomics excluded | Native / WebGPU track |
| M3 | ES 3.2 debug output: synchronous messages, groups, labels, cumulative error flag; snapshot-stable | WebGL2-equivalent subset |
| M4 | Restricted GLSL ES 3.00 front end: lexer/parser/typechecker/IR, `create_program_from_source`, deterministic diagnostics; built-ins unchanged | WebGL2-equivalent subset |

## Crate layout and ownership

```
ldlt-gles/                standalone crate root (mirrors workspace `poc/gles`)
  Cargo.toml
  src/lib.rs              Context, handles, public API, snapshot
  src/object.rs           buffer, texture, VAO, framebuffer objects
  src/program.rs          stage programs / small IR / built-ins
  src/pipeline.rs         vertex fetch, primitive assembly, draw
  src/raster.rs           triangle raster, depth/stencil/blend/scissor
  src/texture.rs          sampling, sRGB, array layers, filtering
  src/framebuffer.rs      attachments, clear, read_pixels
  src/compute.rs          M2 compute dispatch and built-in workloads
  src/debug.rs            M3 debug wrapper
  src/glsl/               M4 lexer, parser, typed AST, IR, interpreter
  tests/m0.rs             M0 unit/integration gates
  tests/m1b.rs            M1b second-workload gates
                          (workspace-only tests/m1.rs is not packaged)
  tests/m2.rs             M2 compute gates
  tests/m2_workgroups.rs  Sprint 4 workgroup scratch/barrier/multi-input gates
  tests/m3.rs             M3 debug gates
  tests/glsl.rs           M4 GLSL front-end gates
  tests/checkers.rs       parity with fixtures/checkers-replay.json
  tests/spin_smoke.rs     3D spin smoke and frame/snapshot gates
  tests/gem_spin.rs       gem spin regression gates
  tests/primitives.rs     v0.1 indexed/primitive/culling/clipping gates
  tests/sprint2a.rs       v0.1 mip/format/depth/blit/MRT/draw-buffer gates
  tests/common/           shared Checkers, SHA-256 and UI-scene helpers
  examples/checkers_parity.rs
  examples/ui_composite.rs
  examples/compute_reference.rs
  examples/spin_smoke.rs
  examples/model_spin.rs
  examples/gem_spin.rs
  examples/glsl_workload.rs
```

The standalone package omits `tests/m1.rs` and `examples/checkers_bench.rs`
because they compared against the workspace-only `lodolite-raster` path crate.
All other tests and examples are self-contained and use `fixtures/` inside the
package.

The crate uses `#![no_std]` plus `extern crate alloc` (like `lodolite-quant`),
forbids `unsafe`, and has no external dependencies so `--locked --offline`
continues to work.

## Determinism contract

Every feature must define, and test, these properties:

1. **Fixed tick semantics.** A draw is a pure state transition; no host threads,
   wall-clock, atomics, or unordered iteration.
2. **Defined float behavior.** f32 arithmetic with round-to-nearest; no implicit
   FMA contraction; sRGB conversion uses the exact piecewise formula.
3. **Snapshot/restore.** `Context::snapshot`/`restore` round-trip all object
   state, bound state, framebuffer pixels, and counters. A restored context
   produces byte-identical output for the remaining command stream.
4. **Exact pixel oracle.** Frame outputs are compared by SHA-256 over tightly
   packed RGBA8, row-major, top-left origin.
5. **Telemetry.** Counters for draws, vertices, fragments, primitive tests,
   texture samples, bytes written, and simulated cycles.

## M0 API sketch

Handles are opaque `u32` ids. Object tables are fixed-capacity or `Vec` backed;
the public API must return `Result<_, Error>` and never panic on bad handles.

```rust
pub struct Context { /* state machine */ }

impl Context {
    pub fn new(width: u32, height: u32) -> Result<Self, Error>;

    // Buffers and vertex input
    pub fn create_buffer(&mut self) -> BufferId;
    pub fn buffer_data(&mut self, id: BufferId, data: &[u8], usage: Usage);
    pub fn create_vao(&mut self) -> VaoId;
    pub fn vertex_attrib(&mut self, vao: VaoId, index: u32, buffer: BufferId,
                         size: u32, stride: u32, offset: u32, divisor: u32);

    // Textures: RGBA8, RGBA8_SRGB, R16F, RGBA16F (at least RGBA8/SRGB in M0)
    pub fn create_texture_2d(&mut self, w: u32, h: u32, fmt: Format) -> TextureId;
    pub fn create_texture_2d_array(&mut self, w: u32, h: u32, layers: u32,
                                   fmt: Format) -> TextureId;
    pub fn texture_sub_image(&mut self, tex: TextureId, level: u32, layer: u32,
                             x: u32, y: u32, w: u32, h: u32, data: &[u8]);
    pub fn sampler(&mut self, tex: TextureId, min: Filter, mag: Filter,
                   wrap: Wrap);

    // Framebuffers and render targets
    pub fn create_framebuffer(&mut self) -> FramebufferId;
    pub fn framebuffer_texture_2d(&mut self, fbo: FramebufferId,
                                  attachment: Attachment, tex: TextureId,
                                  level: u32, layer: u32);

    // Programs: parameterized built-ins for M0; IR/GLSL subset later
    pub fn create_program(&mut self, program: BuiltinProgram) -> ProgramId;
    pub fn use_program(&mut self, program: ProgramId);
    pub fn uniform_mat4(&mut self, name: Uniform, value: &[f32; 16]);
    pub fn uniform_vec4(&mut self, name: Uniform, value: [f32; 4]);

    // Draw and readback
    pub fn draw_arrays(&mut self, mode: Mode, first: u32, count: u32);
    pub fn draw_arrays_instanced(&mut self, mode: Mode, first: u32, count: u32,
                                 instances: u32);
    pub fn clear(&mut self, mask: ClearMask, color: [f32; 4], depth: f32,
                 stencil: u8);
    pub fn read_pixels(&self, x: u32, y: u32, w: u32, h: u32,
                       out: &mut [u8]) -> Result<(), Error>;

    pub fn snapshot(&self) -> Vec<u8>;
    pub fn restore(&mut self, bytes: &[u8]) -> Result<(), Error>;
    pub fn counters(&self) -> Counters;
}
```

`BuiltinProgram` for M0 must cover at least: `Solid`, `Textured`, `Sprite`
(procedural circle + discard), and `Blit`. A small documented IR or stage trait
is acceptable in place of a GLSL parser; the parser is explicitly deferred.

## M0 acceptance

1. Unit tests: instancing equals a repeated non-instanced draw; FBO
   render-to-texture round-trip; array-layer selection; sRGB round-trip;
   blend, stencil and scissor pixel tests; snapshot/restore reproduction.
2. Checkers parity: render the fixture at ticks 0, 20, 40 and 600 from a single
   command stream, using instanced board squares and a procedural sprite.
   SHA-256 must equal:
   - initial `6c76c346c5d4cd8d096b0f9bbc1ea565673764351b2c8f01c67b570f7f1ebe85`
   - first_move `3836c92916ea3033f7de6bc6a5d0143a9f2440dc42961fedb291e30a16dd8f31`
   - second_move `0ae34bf74b49ec117c6b40c698e6dc686889c3e3ab17516b92001d60950667a3`
3. Commands from the crate root:
   ```
   cargo test --locked --offline
   cargo run --release --example checkers_parity
   ```
   Both exit 0.

## M1 acceptance

- Port the Checkers workload through the GLES path and report draw calls,
  vertices, fragments, simulated cycles, bytes written, and host time against
  the existing `fill`/`blit` path.
- Time `render_ns`, `readback_ns` and `hash_ns` separately; compare render only.
  Full-frame readback is verification overhead, not render cost.
- A machine-readable report at `reports/gles-m1.json` with the exact command,
  toolchain, input fixture digests, observed hashes and counter deltas.
- Report the draw-call win explicitly. Do not claim a host-time win when the
  general pipeline is slower than the fixed 2D path.

## M1b acceptance (second workload)

- A named 2D UI-composite workload, `poc/gles/examples/ui_composite.rs`, that
  renders a static card and clipped portal into an sRGB FBO with a texture-array
  strip and alpha blending, caches that layer, and composites it each frame with
  a dynamic element on top.
- Compare cached vs full-redraw strategies. Exact frame parity is required
  because both use the same command stream. Report draws, vertices, fragments,
  samples, bytes and cycles.
- Feature oracles: FBO round-trip, array-layer selection, sRGB encode/decode,
  blend result, stencil clip. A +/-1 tolerance is permitted only where the
  `no_std` sRGB transfer approximation can differ by one byte; document it.
- `reports/gles-m1b.json` is generated from the actual run.
- The debug-profile parity test is computationally heavy (~56 s at 1280x720);
  routine runs should use the release example. Record this in the report notes.

## M2 acceptance

- `poc/gles/src/compute.rs`: deterministic workgroup dispatch, SSBO read/write,
  workgroup scratch with defined barrier phases, image store, and a defined
  no-op public `barrier`. Four built-in workloads (`Convolve3x3`, `Normalize`,
  `SobelMagnitude`, `TileDiffMax`); no general kernel compiler. No unordered
  atomics in v1.
- Named workloads: image convolution and normalisation (M2) plus integer Sobel
  edge magnitude and a two-input per-tile max absolute difference reduction
  (Sprint 4). Each has an exact integer reference and a snapshot test.
- Counters for workgroups, invocations, SSBO reads/writes, workgroup-scratch
  reads/writes, barriers, image stores, bytes and cycles. The scratch/barrier
  counters are zero for `Convolve3x3` and `Normalize`, preserving their M2
  counters exactly.
- Snapshot between dispatches round-trips the second input binding, the new
  workload state and the new counters. Snapshotting mid-dispatch remains
  inexpressible through the API.
- Native-only; browser path documented as WebGPU or native, not WebGL2.

## M3 acceptance

- `poc/gles/src/debug.rs`: a `DebugContext` wrapper (the core `Context` stays
  logging-free) with synchronous messages (source, type, id, severity, message),
  groups, labels and deterministic ordering.
- Invalid-handle, unsupported-format and incomplete-framebuffer paths emit
  exactly one message and set a cumulative `has_error`/`error_count` flag; a
  valid draw emits none. The reachable `Error::UnsupportedFormat` and
  `Error::IncompleteFramebuffer` diagnostics are tested. `Error::UnsupportedMode`
  is not constructible through the public API because `Mode` has a single
  variant (`Triangles`); that exact path remains unverified, consistent with the
  matrix. The flag survives ring eviction and snapshot/restore.
- A replay test that asserts the exact ordered message log before and after a
  snapshot/restore, and that malformed snapshots are rejected without panic.

## M4 acceptance (GLSL front end)

- `poc/gles/src/glsl/`: lexer, parser, typed AST, IR compiler and interpreter
  for the documented subset in [gles-glsl.md](gles-glsl.md). `#version 300 es`,
  precision declarations, `in`/`out`/`uniform`/`const`, `float`/`int`/`bool`,
  `vec2/3/4`, `mat4`, `sampler2D`, constructors, swizzles, arithmetic,
  comparisons, `if`/`else`, assignment, `return`, `discard`, `texture()`,
  `mat4 * vec4` and scalar broadcasting.
- `Context::create_program_from_source(vertex, fragment)` returns
  `Result<ProgramId, GlslError>` with stage/line/column diagnostics. Built-in
  programs and their snapshot layout are unchanged; GLSL programs store source
  and uniforms and recompile on restore.
- `tests/glsl.rs`: compile-error cases, solid/textured/discard programs
  matching the built-ins exactly, uniform upload, snapshot/restore, and a full
  Checkers port that reproduces all three fixture hashes.
- Out of scope: user functions, loops, arrays, structs, `switch`, `&&`/`||`,
  ternary, compound/swizzle assignment, non-`mat4` matrices, integer/bool
  vectors, MRT, derivatives/math built-ins, a general preprocessor.
- No performance claim: the interpreter allocates a local-value vector per
  stage execution; a benchmark against the built-ins is a later slice.

## Admission gate

Before adding any further ES feature, record: the named workload, the measured
baseline bottleneck, the deterministic oracle, the snapshot test, the tick-cost
model, and the verification command. Adoption requires either a measured win or
a named workload that cannot be expressed without the feature plus an exact
pixel/reference oracle. If neither exists, mark it deferred and remove it.

## Recorded caveats

- The `no_std` sRGB transfer uses a locally implemented `powf`; feature oracles
  allow +/-1 at 8-bit quantisation boundaries. Cached-vs-direct composite parity
  is exact.
- M2 compute state currently lives in a reserved internal buffer because the
  module could not edit `Context`. The handle is documented as internal; a
  first-class `ComputeState` field is a future cleanup.
- M3 is a wrapper, not a `Context` field. Calls made through `context_mut()` are
  intentionally unlogged.
- GLES render time is slower than the fixed `fill`/`blit` path on the Checkers
  workload (tracked reports: roughly 4.75–4.85x render-only across runs;
  host-dependent and previously measured as high as ~12x). The measured win is
  draw-call count, not host time.
- Compute is native/WebGPU only; it is not a WebGL2 capability.
- M4 GLSL is an IR interpreter, not a JIT or a conformance compiler. It
  allocates a local-value vector per stage execution; no performance claim is
  made against the built-in programs.

## v0.1 profile delta — Sprint 1

Status: **implemented in the native `ldlt-gles` crate, not yet exposed by
the browser bridge.** This is an extension of the capability profile above; it
does not renumber or invalidate the M0–M4 acceptance records and makes no
conformance claim.

Added draw and raster capability:

- `Mode::{Points, Lines, LineStrip, LineLoop, Triangles, TriangleStrip,
  TriangleFan}`.
- `IndexType::{U16, U32}`, `bind_element_buffer`, `draw_elements` and
  `draw_elements_instanced`. The element binding is context state (a documented
  simplification of VAO state) and the index offset is fixed at zero.
- `set_cull_face`, `cull_face(CullFace::{Front, Back})` and
  `front_face(FrontFace::{Ccw, Cw})`. Culling is disabled by default.
- Homogeneous clipping against the six clip planes for triangles, lines and
  points, including behind-camera geometry and near/far rejection.
- Perspective-correct varying interpolation using `1/w`. When every vertex has
  `w == 1`, the historical screen-space path is kept bit-for-bit so existing
  orthographic hashes stay pinned.

Determinism and validation:

- Points rasterise as a deterministic one-pixel square; lines use a deterministic
  integer Bresenham walk. No multisampling, polygon mode or point-size state.
- Element-buffer count/size and index/attribute bounds return
  `Error::BufferOutOfBounds` (or `Error::MissingBinding` when no element buffer
  is bound); malformed draws do not panic.
- Snapshots append the bound element buffer and cull/winding state to the
  `LGLE` stream, which is format version 2 for the release candidate. The tail
  is validated on restore, and `snapshot`/`restore` round-trips the new state.
  Version-1 streams are rejected with `Error::SnapshotVersion`; snapshots are
  same-build only.
- `primitive_tests` counts assembled primitives that reach rasterisation
  (triangles after culling; points/lines after clipping). Draw, vertex,
  fragment, byte and cycle counters retain their existing cost model.

Verification: `cargo test -p ldlt-gles --locked --offline` (the new gates
are in `poc/gles/tests/primitives.rs`), clippy, Checkers parity and the four
model-spin fixture checks.

## v0.1 profile delta — Sprint 2A

Status: **implemented in the native `ldlt-gles` crate, not yet exposed by
the browser bridge.** This extends the Sprint 1 delta. It does not renumber or
invalidate the M0–M4 records and makes no conformance claim.

### Textures, mip levels and LOD

- `create_texture_2d_levels` / `create_texture_2d_array_levels` preallocate a
  full mip chain (`max(1, base >> level)` per level, all array layers kept).
  Requests beyond the full chain (`floor(log2(max(width, height))) + 1`) are
  clamped deterministically. Existing `create_texture_2d*` constructors
  allocate one level and keep their historical behaviour.
- `texture_sub_image` accepts any allocated level, validates the level against
  the chain and the rectangle against that level's dimensions, and rejects
  out-of-range levels with `UnsupportedLevel` / malformed rectangles with
  `InvalidSubImage`.
- `generate_mipmap` fills levels `1..N` with a deterministic 2x2 box filter:
  texels are decoded to linear RGBA, averaged with clamped odd edges, and
  re-encoded. Depth formats return `UnsupportedFormat`; single-level textures
  are a no-op.
- Sampling selects LOD from screen-space normalized-coordinate derivatives
  (`log2` of the larger texel-space footprint). `lod <= 0` uses the level-0
  `mag` filter. Positive LOD uses `min`: `Nearest` rounds to one level and
  `Linear` interpolates between adjacent levels (trilinear).
- Exact compatibility: a texture with one allocated level still uses the
  original M0 level-0 `mag` path byte-for-byte, so all pinned M0–M4, Checkers
  and spin hashes are unchanged. The derivative LOD is exact for the
  orthographic workloads and a documented approximation under perspective
  correction. Anisotropic filtering and LOD bias are deferred.

### Formats

- Existing `Rgba8` / `Rgba8Srgb` remain the default colour formats.
- Added `R8` and `RG8` linear colour formats (sampled and colour-renderable;
  missing components read as `G = B = 0`, `A = 1`; `read_pixels` always expands
  to tightly packed RGBA8). They are available for future named workloads;
  no current panel workload requires them.
- Added `Depth32F` and `Depth24Stencil8`, usable only as `Attachment::Depth` /
  `Attachment::DepthStencil` framebuffer attachments. They are not colour
  textures and reject `texture_sub_image`.
- `R16F` / `RGBA16F`, compressed formats, 3D textures and cube maps remain
  deferred. Unsupported attachment/format combinations return
  `UnsupportedFormat` without panic.

### Depth/stencil attachments and framebuffers

- `framebuffer_texture_2d` accepts colour, depth and depth/stencil attachments,
  validates the format class and matching dimensions, and keeps the existing
  one-texture-per-slot rule.
- Draws, clears and readback use a depth-texture attachment when present;
  otherwise the historical implicit depth/stencil vectors are used. A
  depth-only texture keeps the framebuffer's implicit stencil buffer, which is
  documented and tested.
- `read_depth_pixels` and `read_stencil_pixels` read the bound framebuffer's
  depth/stencil storage (texture or implicit) with a top-left origin.
- Default framebuffers keep their implicit depth/stencil behaviour unchanged.

### Blit, invalidate and draw buffers

- `blit_framebuffer(src, src_rect, dst_rect, mask, filter)` copies colour,
  depth and stencil from a named source framebuffer into the bound destination.
  Rects are `[x, y, w, h]` in top-left pixels. Destination pixels outside the
  target are skipped; source coordinates clamp to the source framebuffer;
  colour supports nearest and bilinear filtering; depth/stencil require
  nearest. Stencil blits require stencil storage on both sides.
- `invalidate_framebuffer(mask)` has defined contents: colour bytes become `0`,
  depth becomes `1.0`, stencil becomes `0`. It does not change counters.
- `draw_buffers([bool; 4])` selects which colour attachments receive the
  shaded colour for draws, colour clears and blits. The default is all four,
  preserving the existing MRT output. Distinct fragment-shader outputs per
  attachment remain Sprint 3 work; this sprint only selects attachment writes
  and does not fake per-output shaders.
- Snapshots (the `LGLE` version-2 stream expected by the bridge header check)
  now append mip-level storage, depth/stencil texture storage, depth
  attachments and draw-buffer selection. The stream layout changed, so
  snapshots are not interchangeable with pre-Sprint-2A builds. Version-1
  streams are rejected with `Error::SnapshotVersion`, and only same-build
  snapshots are supported; archived cross-build snapshots are not promised.

Verification: `cargo test -p ldlt-gles --locked --offline` (new gates in
`poc/gles/tests/sprint2a.rs`), clippy, Checkers parity, the four model-spin
fixture checks, workspace tests, wasm smoke and the wasm32 build.

## v0.1 profile delta — Sprint 3

Status: **implemented in the native `ldlt-gles` crate, not yet exposed by
the browser bridge.** This extends the Sprint 1/2A deltas. It does not
renumber or invalidate the M0–M4 records and makes no conformance claim.

### GLSL language

- `float`/`int`/`bool`, `vec2/3/4`, `ivec2/3/4`, `bvec2/3/4`,
  `mat2/3/4`, `sampler2D`, scalar/vector/matrix constructors, swizzles,
  arithmetic, comparisons, whole-vector equality, `if`/`else`, assignment,
  `return`, `discard` and `texture()` remain supported.
- `for`, `while`, `break` and `continue` are implemented with a documented
  1,000,000-iteration cap. `do ... while` remains unsupported.
- User functions with scalar/vector/matrix parameters and return values,
  including calls to functions declared later in the same stage. Recursion is
  rejected with a positioned diagnostic.
- Local arrays (`type name[N]`, `type[N](...)`, element read/write) and local
  structs (`struct S { ... };`, `S(...)`, field read/write) are lowered to
  consecutive local slots. Arrays of structs, nested arrays, nested struct
  fields, and array/struct parameters/returns are explicitly rejected.
- `switch` on an `int` selector with integer constant case labels and
  fallthrough; `&&`/`||` are short-circuiting.
- Common math built-ins: `abs`, `floor`, `ceil`, `fract`, `min`, `max`,
  `clamp`, `mix`, `step`, `smoothstep`, `dot`, `length`, `normalize`, `sqrt`
  and a deterministic software `pow`.
- `gl_FragCoord` exposes `(x, y, depth, 1/w)` in the fragment stage.
- Multiple named fragment `out vec4` outputs (up to four) route to colour
  attachments by declaration order. A single output still replicates to every
  selected attachment, preserving M0–M4 behaviour.

### Deferrals

- **Derivatives (`dFdx`, `dFdy`, `fwidth`)** are deferred, not faked. The
  interpreter runs one fragment at a time and the pipeline exposes only a
  triangle-level derivative for texture LOD. There is no per-quad neighbour
  model from which a general derivative could be recovered. `dFdx`/`dFdy`/
  `fwidth` are rejected as unknown functions.
- **Uniform blocks** remain deferred by the Sprint 2 admission decision; no
  named v0.1 workload requires them. They are rejected with a positioned
  diagnostic rather than silently ignored.
- Void function calls, recursion, `do`/`while`, `?:`, `++`/`--`, compound and
  swizzle assignment, preprocessor macros, cube/array samplers and
  `gl_FrontFacing` remain outside the subset.

### Named workload and evidence

- `poc/gles/tests/common/glsl_workload.rs` is a 64x64 named workload using
  loops, a function, an array, a struct, `switch`, logical operators,
  `ivec2`/`bvec2`, `mat2/3/4`, built-ins and `gl_FragCoord`. Its exact frame
  SHA-256 is pinned and checked by both the test suite and the
  `glsl_workload` example.
- `poc/gles/tests/glsl.rs` adds exact pixel oracles for the language features,
  `gl_FragCoord`, distinct MRT routing and snapshot restore, plus deterministic
  negative diagnostics for unsupported constructs.
- M0–M4 hashes, Checkers parity and all four model-spin fixture checks are
  unchanged. The browser bridge does not expose source compilation, so the
  manifest capability flags are unchanged.

Verification: `cargo test -p ldlt-gles --locked --offline`, clippy,
`cargo test --workspace --locked --offline`, Checkers parity, the four
model-spin fixture checks, wasm smoke and the wasm32 build.

## v0.1 profile delta — Sprint 4

Status: **implemented in the native `ldlt-gles` crate, not exposed by the
browser bridge.** This extends the M2 compute profile. It does not renumber or
invalidate the M0–M4 records and makes no conformance claim.

### Workloads

- `SobelMagnitude`: BT.601-style integer luma
  `(77*R + 150*G + 29*B) >> 8`, Sobel `gx`/`gy` with clamp-to-edge sampling,
  and `min(|gx| + |gy|, 255)` written to RGB; alpha is copied from the centre
  texel. Each workgroup stages its 8x8 luma tile in scratch behind one barrier
  and reads the source SSBO only for the halo. RGBA8 image store is supported.
- `TileDiffMax`: multi-input workload over two SSBOs. Each invocation writes the
  maximum absolute per-channel difference between `input` and `input2` at its
  pixel into workgroup scratch; the workgroup then performs an ordered max tree
  reduction and writes one u32 per x/y workgroup (`x` fastest, then `y`). It
  crosses seven barriers per workgroup (the phase-0 publish plus six reduction
  levels). Per-workgroup output has no image counterpart, so an image store
  request is rejected.

### Scratch, barriers and counters

- Scratch is per-workgroup and reused deterministically. Phase 0 completes for
  every invocation before the barrier, and phase 1/reduction reads only complete
  workgroup results. Tests compare against a deliberately overlapped model to
  show that a missing barrier would change the bytes.
- `ComputeCounters` gains `scratch_reads`, `scratch_writes` and `barriers`.
  `SobelMagnitude` and `TileDiffMax` have exact deterministic counts in
  `poc/gles/tests/m2_workgroups.rs`. The cost model adds one cycle per scratch
  read/write and two per barrier; the M2 workload counters are unchanged.
- The hidden compute state advances to its own version 2, appending `input2`
  and the new counters. That internal state version is independent of the
  `LGLE` snapshot version 2; snapshots between dispatches round-trip the whole
  compute state.

### Atomics decision

Atomics are **excluded**, not emulated. No named v0.1 workload requires them:
the tile reduction uses ordered workgroup scratch, and the SSBO writes remain
non-aliased. There is no atomic API or counter, and no document claims atomic
behaviour for this profile.

Verification: `cargo test -p ldlt-gles --locked --offline` (new gates in
`poc/gles/tests/m2_workgroups.rs`), clippy, workspace tests, Checkers parity,
the four model-spin fixture checks, wasm smoke and the wasm32 build.
