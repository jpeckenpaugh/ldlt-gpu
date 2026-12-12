# ldlt-gpu-profile — named v0.1 workloads

`ldlt-gpu-profile` is a local, unpublished application crate (`publish = false`)
that owns the exact deterministic scenes for the Lodolite GPU Profile v0.1
named workloads. The native evidence tests and the future wasm bridge call the
same functions; scenes are not duplicated per front end.

It is `#![no_std]` + `alloc`, forbids unsafe, and depends only on
`ldlt-gles` by path. Compute here is the deterministic native/wasm CPU
compute profile, never WebGL2 and not a GPU/WebGPU claim.

## Public entry points

```rust
use ldlt_gpu_profile::{
    compute_sobel_v01, compute_tilediff_v01, compute_v01,
    ComputeWorkload, ComputeResult, Frame, GraphicsResult,
    graphics_v01, graphics_v01_render,
    glsl_v01,
};

let graphics: GraphicsResult = graphics_v01()?;      // 320x320
let glsl: GraphicsResult = glsl_v01()?;              // 256x256
let sobel: ComputeResult = compute_sobel_v01()?;     // 128x128
let tilediff: ComputeResult = compute_tilediff_v01()?; // 128x128
let selected = compute_v01(ComputeWorkload::TileDiffMax)?;
```

`Frame` carries `width`, `height`, `pixels` (tight RGBA8, top-left origin) and
`sha256` over those exact bytes; `sha256_hex()` returns the lower-case digest.
Graphics results also carry `ldlt_gles::Counters`; compute results carry
`ldlt_gles::compute::ComputeCounters`.

`graphics_v01_render()` additionally returns the final `ldlt_gles::Context`
so a native test (or the bridge) can snapshot and restore the exact scene.

## Pinned frames

| Workload | Dimensions | SHA-256 |
|---|---|---|
| `graphics-v01` | 320×320 | `d0ced4cbe71be9ac94c0a04e8257a2eb817bd00528d450c0584e5dde7e0035f7` |
| `glsl-v01` | 256×256 | `f41d259598496738f4352b8aafab1108b98dc2e1056fd66791138a4402a50d01` |
| `compute-v01` SobelMagnitude | 128×128 | `7729ac9181f8987d3f298cc1ea67987f30927eb48fee9e09f597b6007ca259be` |
| `compute-v01` TileDiffMax | 128×128 | `eba3927f651b0fee61f19a013d88194488680692208b990309482ca486b84729` |

These values are also exported as `GRAPHICS_SHA256`, `GLSL_SHA256`,
`COMPUTE_SHA256` and `TILEDIFF_SHA256`.

## Feature coverage

`graphics-v01`: u16 indexed triangle strip, indexed element buffer, line and
point modes, back-face culling with CCW/CW winding, near-plane clipping,
mipmapped repeated texture with min/LOD sampling, `Depth24Stencil8` texture
attachment, stencil masking, two colour attachments with `draw_buffers`
selection, framebuffer blit and a textured composite of the second attachment.

`glsl-v01`: loops, user function, local array, struct, `switch`, logical `&&`,
`ivec2`/`bvec2`, `mat2`/`mat3`/`mat4` and `gl_FragCoord`.

`compute-v01`: workgroup scratch and barriers via `SobelMagnitude`; the optional
`TileDiffMax` uses two SSBO inputs and a seven-barrier ordered reduction. Its
displayed 128×128 frame replicates each 8×8 workgroup maximum.

## Verification

```sh
cargo test -p ldlt-gpu-profile --locked --offline
cargo run -p ldlt-gpu-profile --example workload_hashes --locked --offline
```

The integration tests assert exact SHA-256, dimensions and repeated-run
determinism for every workload, plus snapshot/restore for `graphics-v01`.
