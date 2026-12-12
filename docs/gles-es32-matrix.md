# Lodolite GLES — OpenGL ES 3.2 core capability gap matrix

> Historical evidence note: paths such as `poc/gles` in this matrix refer to
> the original app layout. The crate now lives at `crates/ldlt-gles` in the
> `ldlt-gpu` monorepo. Results and capabilities below are unchanged.

Status: **capability gap analysis, not a conformance claim.** This document
describes what the `lodolite-gles` crate in `poc/gles` implements against the
OpenGL ES 3.2 core feature set, and where it is deliberately narrower. The crate
is not an ES 3.2 implementation: it has no conformance suite, no profile string
and no GL entry-point surface. Treat every “Implemented” below as “implemented
for the Lodolite workloads and covered by at least one named test”, not as
“conformant”.

- Date: 2026-12-09, with the v0.1 Sprint 1 update applied on 2026-12-11, the
  v0.1 Sprint 2A update applied on 2026-12-11, the v0.1 Sprint 3 update applied
  on 2026-12-11, the v0.1 Sprint 4 update applied on 2026-12-11, and the Sprint
  7B fixed-profile exposure update applied on 2026-12-12
- Commit described: `d599520` for the original feature rows; the evidence-gap
  tests and row-status updates are in `31f90ac` (`main`). The capability boot
  contract in the Web exposure section was enforced in `75ad263` (`main`). V2 M1
  added the bridge-scoped Checkers snapshot/restore surface described below.
  The 2026-12-11 Sprint 1 update marks the graphics-foundation rows (indexed
  draws, non-triangle primitives, culling/winding, homogeneous clipping and
  perspective-correct varyings) as implemented for the profile. The Sprint 2A
  update marks mip/LOD filtering, R8/RG8 colour formats, depth/stencil texture
  attachments, blit/invalidate and draw-buffer selection. The Sprint 3 update
  marks the expanded GLSL language subset (loops, functions, arrays, structs,
  switch, logical operators, integer/boolean vectors, non-mat4 matrices, common
  built-ins and `gl_FragCoord`) and distinct per-attachment fragment outputs.
  The Sprint 4 update marks the compute workgroup scratch/barrier, multi-input
  SSBO and expanded image-store rows and records the explicit atomics exclusion.
  It is a capability statement, not an ES conformance claim. Sprint 7B exposes
  the named profile only through the fixed `gpu_run_profile` workloads; the
  browser still has no general GL, shader-compile or compute-dispatch path.
- Method: statuses were derived by reading `poc/gles/src`, `poc/gles/tests` and
  the named docs at this commit. The evidence-gap tests were run with
  `cargo test --workspace --locked --offline`; the cited tests are named below.
- Profile and contracts: [gles-profile.md](gles-profile.md),
  [gles-glsl.md](gles-glsl.md), [../web/manifest.json](../web/manifest.json)
- Related plan: [gles-m1-m3-plan.md](gles-m1-m3-plan.md)

## How to read the statuses

| Status | Definition |
|---|---|
| **Implemented** | Code exists and at least one named test exercises it. |
| **Partial** | Code exists but with a documented limit (format, precision, stage, target, no test, etc.); the limit is named in Notes. |
| **Deferred** | Admitted in the profile/plan but not built. This document also uses it for ES 3.2 features the profile neither admits nor excludes: they are unbuilt and would need the admission gate before work starts. |
| **Out of scope** | A deliberate non-goal in [gles-profile.md](gles-profile.md) or the paired [gles-glsl.md](gles-glsl.md) limits. |
| **Unverified** | Code appears to exist but no test proves it; Notes says what would prove it. |

Browser path values are the profile’s intended mapping, not a claim that the
panel exposes the feature: `WebGL2-equiv` (M0/M1/M3 workload classes),
`WebGPU-only` (compute), or `none`. See [Web exposure](#web-exposure).

## Summary

| Status | Rows |
|---|---:|
| Implemented | 38 |
| Partial | 10 |
| Deferred | 9 |
| Out of scope | 8 |
| Unverified | 0 |
| **Total** | **65** |

## Matrix

### Context and state

| ES 3.2 feature | Requirement (one line) | Status | Implementation (path:line) | Test / evidence | Browser path | Notes |
|---|---|---|---|---|---|---|
| Context creation and object handles | Create a drawing context; object names are opaque and invalid use reports an error | Implemented | `poc/gles/src/lib.rs:52-105`, `poc/gles/src/lib.rs:602-638` | `poc/gles/tests/m0.rs` `bad_handles_return_errors` | none | Rust typed handles and `Result`, not GL `GLuint`/`glGetError`; handles are context-local |
| Default framebuffer | RGBA8 colour plus depth and stencil storage | Implemented | `poc/gles/src/lib.rs:759-800`, `poc/gles/src/object.rs:231-270` | `poc/gles/tests/m0.rs` `fbo_round_trip` | WebGL2-equiv | The default framebuffer's depth/stencil are implicit vectors. Framebuffer objects may instead attach depth/depth-stencil textures |
| Viewport transform | Map NDC to a viewport rectangle | Implemented | `poc/gles/src/lib.rs:870-876`, `poc/gles/src/program.rs:135-156` | `poc/gles/tests/m0.rs` `instancing_equals_repeated_draw` | WebGL2-equiv | No viewport index or per-viewport state |
| Colour write mask | Mask individual colour channels on writes | Implemented | `poc/gles/src/lib.rs:964-966`, `poc/gles/src/pipeline.rs:639-649` | `poc/gles/tests/m0.rs` `color_mask_leaves_masked_channels_unwritten` | WebGL2-equiv | Masked channels retain their prior contents while unmasked channels are written; the UI workload also uses this as setup |
| Clip-space clipping | Clip primitives against the clip volume and guard band | Implemented | `poc/gles/src/pipeline.rs:259-360`, `poc/gles/src/pipeline.rs:638-738` | `poc/gles/tests/primitives.rs` `geometry_behind_the_camera_is_clipped_away`, `near_and_far_clip_planes_reject_fully_outside_geometry`, `near_plane_clipping_keeps_the_visible_band` | WebGL2-equiv | Deterministic Sutherland–Hodgman clipping against the six clip planes in homogeneous space; triangles, lines and points are clipped before projection. Fully inside primitives use the unclipped fast path so orthographic hashes stay pinned. No guard-band-specific rasteriser |
| General GL state queries (`glGet*`, `glIsEnabled`) | Query object and pipeline state through the GL API | Out of scope | `docs/gles-profile.md:16-18` | — | none | The crate exposes typed getters (for example `dimensions`, `counters`), not a GL query surface |

### Buffers, VAOs and vertex fetch

| ES 3.2 feature | Requirement (one line) | Status | Implementation (path:line) | Test / evidence | Browser path | Notes |
|---|---|---|---|---|---|---|
| Buffer objects | Create buffers and upload data | Implemented | `poc/gles/src/lib.rs:652-670` | `poc/gles/tests/m0.rs` `instancing_equals_repeated_draw` | WebGL2-equiv | Upload replaces the whole buffer; `Usage` is metadata only |
| Buffer sub-data, copy, map, persistent map | Partial updates and host-visible mapping | Deferred | `poc/gles/src/lib.rs:661-670` | — | WebGL2-equiv | Only whole-buffer `buffer_data` exists |
| Vertex array objects | Bind attribute layout per VAO | Implemented | `poc/gles/src/lib.rs:672-704`, `poc/gles/src/pipeline.rs:54-89` | `poc/gles/tests/m0.rs` `instancing_equals_repeated_draw` | WebGL2-equiv | 16 attribute slots; components are read as little-endian `f32` |
| Instanced attributes and divisor | Advance an attribute per instance | Implemented | `poc/gles/src/pipeline.rs:68` | `poc/gles/tests/m0.rs` `instancing_equals_repeated_draw` | WebGL2-equiv | Divisor is a plain `u32`; zero means per-vertex |
| Integer, normalized and packed vertex formats | Upload and convert non-float attribute formats | Deferred | `poc/gles/src/pipeline.rs:70-87` | — | WebGL2-equiv | Fetch always interprets four-byte lanes as `f32` |
| Indexed draws and element buffers | Draw from an index buffer | Implemented | `poc/gles/src/pipeline.rs:842-915`, `poc/gles/src/lib.rs:830-841` | `poc/gles/tests/primitives.rs` `indexed_draws_match_expanded_arrays_for_u16_and_u32`, `indexed_instancing_matches_repeated_indexed_draws`, `element_buffer_validation_returns_errors_without_panic` | WebGL2-equiv | Context-level element-buffer binding, u16/u32 little-endian indices, `draw_elements` and `draw_elements_instanced`; byte offset is fixed at zero. Out-of-range indices return `BufferOutOfBounds` without panic |
| Other primitive modes, base instance/vertex, indirect draws | Points, lines, strips/fans, `DrawArraysInstancedBaseInstance`, indirect | Partial | `poc/gles/src/lib.rs:290-306`, `poc/gles/src/pipeline.rs:842-915` | `poc/gles/tests/primitives.rs` `points_rasterize_one_pixel_per_vertex_and_count_vertices`, `lines_line_strip_and_line_loop_have_deterministic_pixels`, `triangle_strip_and_triangle_fan_match_pixel_oracles` | WebGL2-equiv | Points, lines, line strip/loop, triangles, triangle strip and triangle fan are assembled; point size is fixed at one pixel; base-instance, base-vertex and indirect draws remain deferred |

### Programs and uniforms

| ES 3.2 feature | Requirement (one line) | Status | Implementation (path:line) | Test / evidence | Browser path | Notes |
|---|---|---|---|---|---|---|
| Built-in program objects | Select fixed vertex/fragment behaviour | Implemented | `poc/gles/src/lib.rs:230-246`, `poc/gles/src/lib.rs:854-866` | `poc/gles/tests/m0.rs` `fbo_round_trip`; `poc/gles/tests/glsl.rs` `textured_glsl_matches_builtin_exactly` | WebGL2-equiv | Four programs: `Solid`, `Textured`, `Sprite`, `Blit` |
| Program creation from GLSL source | Compile and link a vertex/fragment pair | Implemented | `poc/gles/src/glsl/mod.rs:37-113` | `poc/gles/tests/glsl.rs` `solid_glsl_matches_builtin_exactly`, `named_sprint3_shader_workload_matches_pinned_hash` | WebGL2-equiv | Restricted ES 3.00/3.10 workload subset; see the GLSL rows |
| Uniform upload | Set matrices, vectors and scalars by name or fixed slot | Implemented | `poc/gles/src/program.rs:63-113`, `poc/gles/src/glsl/mod.rs:49-101` | `poc/gles/tests/glsl.rs` `uniform_upload_changes_output_and_rejects_unknown_names` | WebGL2-equiv | Old slot API is mapped onto GLSL names |
| Separate shader objects, uniform blocks, program pipelines | Mix stages independently and share uniform blocks | Deferred | `poc/gles/src/glsl/mod.rs:191-216` | — | WebGL2-equiv | One linked program per draw; uniforms are a per-program table. Uniform blocks stay deferred by admission and are rejected with a positioned diagnostic |

### GLSL language

| ES 3.2 feature | Requirement (one line) | Status | Implementation (path:line) | Test / evidence | Browser path | Notes |
|---|---|---|---|---|---|---|
| GLSL ES 3.00 subset | Declarations, precision, scalar/vector/mat4 types, constructors, swizzles, arithmetic, `if`/`else`, `return`, `discard` | Implemented | `poc/gles/src/glsl/`, `docs/gles-glsl.md` | `poc/gles/tests/glsl.rs` `constants_swizzles_and_constructors_execute`, `sprite_discard_uses_exact_pixel_oracle` | WebGL2-equiv | Interpreter over a small IR, not a bytecode compiler |
| Stage interface | Fixed attributes, at most two varyings, `gl_Position`, one or more fragment outputs | Implemented | `docs/gles-glsl.md`, `poc/gles/src/glsl/mod.rs` | `poc/gles/tests/glsl.rs` `varying_type_mismatch_is_a_link_error`, `distinct_mrt_fragment_outputs_route_to_attachments` | WebGL2-equiv | Attribute names are fixed; varyings match by name and exact type; up to four `out vec4` outputs route to attachments by declaration order |
| Full GLSL ES 3.20 language | Loops, functions, arrays, structs, `switch`, logical AND/OR, integer/bool vectors, non-`mat4` matrices, derivatives and math built-ins, `gl_FragCoord` | Partial | `poc/gles/src/glsl/`, `docs/gles-glsl.md` | `poc/gles/tests/glsl.rs` `loops_functions_arrays_structs_switch_and_matrices_have_exact_output`, `gl_frag_coord_is_window_space_and_deterministic`, `sprint3_negative_diagnostics_are_positioned_and_stable` | WebGL2-equiv | Loops, functions, local arrays/structs, `switch`, `&&`/`||`, `ivec*`/`bvec*`, `mat2/3/4`, common math built-ins and `gl_FragCoord` are implemented. Derivatives and uniform blocks remain deferred; arrays/structs are local-only; recursion and `do`/`while` are rejected. Full ES 3.20 remains out of scope |
| MRT fragment outputs | Write different values to each colour attachment from a shader | Implemented | `poc/gles/src/glsl/`, `docs/gles-glsl.md` | `poc/gles/tests/glsl.rs` `distinct_mrt_fragment_outputs_route_to_attachments` | WebGL2-equiv | Up to four named `out vec4` variables route to attachments by declaration order. A single output still replicates to every selected attachment, preserving M0–M4 behaviour |

### Textures and formats

| ES 3.2 feature | Requirement (one line) | Status | Implementation (path:line) | Test / evidence | Browser path | Notes |
|---|---|---|---|---|---|---|
| RGBA8 and RGBA8_SRGB 2D / 2D-array textures | Create, upload and sample 8-bit colour textures and array layers | Implemented | `poc/gles/src/lib.rs:960-1052`, `poc/gles/src/lib.rs:1095-1145` | `poc/gles/tests/m0.rs` `array_layer_selection`, `srgb_round_trip`; `poc/gles/tests/sprint2a.rs` `additional_colour_formats_sample_and_expand_on_readback` | WebGL2-equiv | RGBA8/SRGB plus R8/RG8 linear colour; array layers selected by a uniform. R8/RG8 read back as expanded RGBA8 |
| Mipmaps and levels above zero | Allocate mip chains, generate/filter mip levels | Implemented | `poc/gles/src/lib.rs:982-1036`, `poc/gles/src/texture.rs:390-489` | `poc/gles/tests/sprint2a.rs` `generated_mip_level_is_selected_by_lod`, `explicit_level_upload_is_sampled_and_validated` | WebGL2-equiv | Preallocated 2D/array chains, per-level `texture_sub_image`, deterministic 2x2 box generation, level/LOD validation. A one-level texture keeps the original level-0 path exactly |
| R16F / RGBA16F | Half-float colour formats | Partial | `poc/gles/src/lib.rs:129-185` | `poc/gles/tests/sprint2a.rs` `additional_colour_formats_sample_and_expand_on_readback` | WebGL2-equiv | R8/RG8 linear colour and depth formats are implemented; R16F/RGBA16F half-float storage remains deferred |
| Compressed formats (ASTC/ETC2) | Compressed texture storage | Out of scope | `docs/gles-profile.md:19` | — | none | Named non-goal |
| 3D textures and cube maps | Volume and cube sampling targets | Deferred | `poc/gles/src/lib.rs:124-129` | — | WebGL2-equiv | Only 2D and 2D-array targets exist |
| Wrap modes | Clamp, repeat, mirror and border addressing | Partial | `poc/gles/src/lib.rs:182-185`, `poc/gles/src/texture.rs:130-143` | `poc/gles/tests/m0.rs` `array_layer_selection`, `repeat_wrap_samples_u_and_v_outside_unit_range` | WebGL2-equiv | Clamp-to-edge and repeat only; repeat is tested with UVs outside [0,1]; no mirrored or border modes |
| Filtering and LOD | Nearest/linear minification and magnification, LOD selection, anisotropy | Implemented | `poc/gles/src/texture.rs:309-388` | `poc/gles/tests/sprint2a.rs` `generated_mip_level_is_selected_by_lod`; `poc/gles/tests/m1b.rs` `texture_array_layers_render_distinct_content` | WebGL2-equiv | Nearest/linear mag plus nearest/trilinear min, derivative-selected LOD and min/mag switch. The derivative is exact for orthographic workloads and an approximation under perspective correction; anisotropy and LOD bias remain deferred |
| Integer/float texture sampling, `textureLod`/`textureGrad` | Sample non-normalized formats and explicit LOD | Deferred | `docs/gles-glsl.md:216-227` | — | WebGL2-equiv | GLSL exposes only `texture(sampler2D, vec2)` on unit 0; the implicit LOD is now used when a mip chain exists, but explicit LOD/gradient forms are not in the language |

### Framebuffers and MRT

| ES 3.2 feature | Requirement (one line) | Status | Implementation (path:line) | Test / evidence | Browser path | Notes |
|---|---|---|---|---|---|---|
| Framebuffer objects with four colour attachments | Render to textures; attach array layers | Implemented | `poc/gles/src/lib.rs:206-222`, `poc/gles/src/lib.rs:788-837` | `poc/gles/tests/m0.rs` `mrt_attachments_and_fbo_snapshot` | WebGL2-equiv | Attachments are 2D textures; each backing texture may be attached once |
| Multiple render targets with distinct outputs | Write per-attachment shader results | Implemented | `poc/gles/src/glsl/`, `poc/gles/src/pipeline.rs` | `poc/gles/tests/glsl.rs` `distinct_mrt_fragment_outputs_route_to_attachments` | WebGL2-equiv | `draw_buffers` selects which attachments receive output; multiple GLSL fragment outputs route by declaration order. A single output replicates to all selected attachments |
| Depth/stencil texture attachments, blit, invalidate | Sample depth/stencil, resolve or copy framebuffers | Partial | `poc/gles/src/lib.rs:254-300`, `poc/gles/src/framebuffer.rs:682-820`, `poc/gles/src/framebuffer.rs:142-230` | `poc/gles/tests/sprint2a.rs` `depth_stencil_texture_attachment_renders_reads_and_snapshots`, `blit_copies_colour_and_depth_with_clipping`, `invalidate_has_defined_contents_and_does_not_touch_counters` | WebGL2-equiv | Depth32F/Depth24Stencil8 attachments, depth/stencil readback, colour/depth/stencil blit and defined invalidation. Shader depth-comparison sampling is not exposed, so the row stays Partial |
| Framebuffer completeness and invariants | Reject incomplete or inconsistent attachments | Implemented | `poc/gles/src/lib.rs:1095-1180` | `poc/gles/tests/m0.rs` `framebuffer_size_mismatch_is_incomplete_without_panic`; `poc/gles/tests/sprint2a.rs` `malformed_levels_and_formats_error_without_panic` | WebGL2-equiv | Mismatched colour/depth dimensions, wrong format classes and repeated texture slots return `IncompleteFramebuffer`/`UnsupportedFormat` without panic |
| Read pixels | Read back colour attachment 0 as tightly packed RGBA8 | Implemented | `poc/gles/src/framebuffer.rs:232-324` | `poc/gles/tests/m0.rs` `fbo_round_trip`; `poc/gles/tests/sprint2a.rs` `additional_colour_formats_sample_and_expand_on_readback` | WebGL2-equiv | RGBA8/SRGB bytes are copied exactly; R8/RG8 expand to RGBA8. Attachment 0 only, no pack state |
| Clear with colour/depth/stencil masks | Clear selected buffers to supplied values | Implemented | `poc/gles/src/framebuffer.rs:14-140` | `poc/gles/tests/m0.rs` `blend_pixel_test`; `poc/gles/tests/sprint2a.rs` `depth32f_attachment_keeps_implicit_stencil_and_rejects_colour_use` | WebGL2-equiv | Scissor is not applied to clears, unlike ES. Colour clears respect `draw_buffers` |
| Per-attachment clear and draw-buffer selection | Clear or target individual attachments | Implemented | `poc/gles/src/lib.rs:1298-1306`, `poc/gles/src/framebuffer.rs:44-92` | `poc/gles/tests/sprint2a.rs` `draw_buffer_selection_targets_only_selected_attachments` | WebGL2-equiv | Colour clears and draws honour `draw_buffers`; the default is all four enabled, preserving existing MRT behaviour |

### Rasterization and culling

| ES 3.2 feature | Requirement (one line) | Status | Implementation (path:line) | Test / evidence | Browser path | Notes |
|---|---|---|---|---|---|---|
| Triangle rasterization | Fill triangles with a top-left rule | Implemented | `poc/gles/src/pipeline.rs:315-452`, `poc/gles/src/raster.rs:19-23` | `poc/gles/tests/checkers.rs` `checkers_frame_hashes_match_fixture` | WebGL2-equiv | Epsilon-biased top-left rule; no multisampling |
| Perspective-correct interpolation | Interpolate varyings with a 1/w correction | Implemented | `poc/gles/src/pipeline.rs:92-139`, `poc/gles/src/pipeline.rs:620-650` | `poc/gles/tests/primitives.rs` `perspective_correct_interpolation_differs_from_screen_linear`, `orthographic_draws_still_use_the_exact_w_equals_one_path`; `poc/gles/tests/spin_smoke.rs` `spin_sequence_is_deterministic_and_pinned` | WebGL2-equiv | Perspective-correct barycentrics use `1/w`; when every vertex has `w == 1` the historical screen-space path is retained exactly so M0–M4 hashes do not drift. Depth interpolation remains window-space linear |
| Back-face culling and front-face state | Discard back faces; declare winding | Implemented | `poc/gles/src/lib.rs:327-379`, `poc/gles/src/lib.rs:1105-1119`, `poc/gles/src/pipeline.rs:540-570` | `poc/gles/tests/primitives.rs` `culling_front_and_back_respects_declared_winding` | WebGL2-equiv | Front/back cull selection and CCW/CW front-face declaration; culling is disabled by default, so existing triangle behaviour is unchanged |
| Line/point/polygon rasterization, multisampling, sample shading | Non-triangle primitives and anti-aliasing | Partial | `poc/gles/src/pipeline.rs:677-766` | `poc/gles/tests/primitives.rs` `points_rasterize_one_pixel_per_vertex_and_count_vertices`, `lines_line_strip_and_line_loop_have_deterministic_pixels` | WebGL2-equiv | Deterministic one-pixel points and Bresenham lines; no polygon mode, point size state, multisampling or sample shading |

### Depth, stencil, scissor and blending

| ES 3.2 feature | Requirement (one line) | Status | Implementation (path:line) | Test / evidence | Browser path | Notes |
|---|---|---|---|---|---|---|
| Depth test and depth write | Compare against the depth buffer and optionally write | Implemented | `poc/gles/src/lib.rs:932-942`, `poc/gles/src/pipeline.rs:548-575` | `poc/gles/tests/spin_smoke.rs` `depth_test_keeps_near_face_over_far_face` | WebGL2-equiv | All eight compare functions; depth buffer is implicit per framebuffer |
| Depth bias, range, clamp, `gl_FragDepth` | Polygon offset, depth range and shader depth output | Deferred | `poc/gles/src/lib.rs:932-942` | — | WebGL2-equiv | Only enable/func/write state exists |
| Stencil test, operations and masks | Front-face stencil compare, ops, value/write masks | Implemented | `poc/gles/src/lib.rs:944-962`, `poc/gles/src/pipeline.rs:527-585` | `poc/gles/tests/m0.rs` `stencil_pixel_test` | WebGL2-equiv | Eight compare functions and eight stencil ops |
| Two-sided stencil | Separate front and back stencil state | Deferred | `poc/gles/src/lib.rs:948-958` | — | WebGL2-equiv | One stencil state; no back-face ops |
| Scissor test | Clip rasterization to a rectangle | Implemented | `poc/gles/src/lib.rs:878-888`, `poc/gles/src/pipeline.rs:341-346` | `poc/gles/tests/m0.rs` `scissor_pixel_test` | WebGL2-equiv | Raster bounds only; `clear` ignores the scissor box |
| Blend factors and equations | Source/destination factors and add/subtract equations | Implemented | `poc/gles/src/lib.rs:890-930`, `poc/gles/src/raster.rs:64-121` | `poc/gles/tests/m0.rs` `blend_pixel_test` | WebGL2-equiv | Fourteen factors, three equations |
| Separate alpha equations and constant blend colour | Independent RGB/alpha state and `blendColor` | Implemented | `poc/gles/src/lib.rs:901-930` | `poc/gles/tests/m0.rs` `separate_blend_equations_and_constant_color_pixel_oracle` | WebGL2-equiv | A deterministic pixel oracle exercises `blend_func_separate`, `blend_equation_separate` and `blend_color` with constant-colour factors and a distinct alpha equation |
| Dual-source and per-target blending | `SRC1_*` factors and per-attachment blend state | Deferred | `poc/gles/src/raster.rs:64-101` | — | WebGL2-equiv | Not in the factor enum; one blend state for all attachments |

### Compute

| ES 3.2 feature | Requirement (one line) | Status | Implementation (path:line) | Test / evidence | Browser path | Notes |
|---|---|---|---|---|---|---|
| Workgroup dispatch, SSBO bindings and phase barrier | Deterministic dispatch over storage buffers with defined ordering | Partial | `poc/gles/src/compute.rs:539-780`, `poc/gles/src/compute.rs:597-780` | `poc/gles/tests/m2.rs` `convolve3x3_matches_integer_scalar_reference`, `barrier_publishes_complete_row_partials_before_phase_one`; `poc/gles/tests/m2_workgroups.rs` `tile_diff_max_matches_exact_reference_and_counters` | WebGPU-only | Four built-in workloads; fixed 8x8x1 local size, 8 binding slots; `barrier` is a defined no-op outside a dispatch |
| Workgroup scratch memory and barriers | Deterministic per-workgroup shared storage with a defined phase boundary | Partial | `poc/gles/src/compute.rs:837-1014`, `poc/gles/src/compute.rs:228-266` | `poc/gles/tests/m2_workgroups.rs` `sobel_barrier_publishes_complete_tile_before_phase_one`, `tile_diff_max_reduction_barrier_is_observable` | WebGPU-only | Scratch is an internal per-workgroup tile, not an exposed GLSL `shared` declaration; counters count scratch reads/writes and barriers |
| Image store | Store compute results to an image | Partial | `poc/gles/src/compute.rs:700-720`, `poc/gles/src/compute.rs:1125-1137` | `poc/gles/tests/m2.rs` `normalize_matches_u8_scalar_reference_and_stores_image`; `poc/gles/tests/m2_workgroups.rs` `sobel_matches_exact_integer_reference_and_stores_image` | WebGPU-only | RGBA8 only; no image load/store in the graphics pipeline; per-workgroup `TileDiffMax` output rejects image store |
| General compute shaders and user kernels | Compile arbitrary compute shaders | Out of scope | `poc/gles/src/compute.rs:1-38` | `poc/gles/tests/m2.rs` `convolve3x3_matches_integer_scalar_reference` | WebGPU-only | Small enum of built-in workloads instead of a compiler |
| Atomics, indirect dispatch, unordered writes | GPU concurrency primitives | Out of scope | `poc/gles/src/compute.rs:25-38` | `poc/gles/tests/m2_workgroups.rs` `tile_diff_max_reduction_barrier_is_observable` | WebGPU-only | Atomics explicitly excluded, not emulated; the Sprint 4 reduction uses ordered scratch. No workload requires atomics |
| Snapshot between dispatches | Round-trip compute state and counters | Implemented | `poc/gles/src/compute.rs:139-144`, `poc/gles/src/compute.rs:284-420`, `poc/gles/src/lib.rs:973-1140` | `poc/gles/tests/m2.rs` `snapshot_between_dispatches_reproduces_output_and_counters`; `poc/gles/tests/m2_workgroups.rs` `snapshot_between_dispatches_round_trips_new_workload_state` | none | Compute state is v2; v1 still decodes with zeroed additions; snapshotting mid-dispatch is not expressible through the API |

### Debug output

| ES 3.2 feature | Requirement (one line) | Status | Implementation (path:line) | Test / evidence | Browser path | Notes |
|---|---|---|---|---|---|---|
| Synchronous debug messages | Emit source/type/id/severity/text with stable ids | Implemented | `poc/gles/src/debug.rs:158-213`, `poc/gles/src/debug.rs:259-271` | `poc/gles/tests/m3.rs` `invalid_handle_appends_exactly_one_message` | WebGL2-equiv | Only `DebugContext::call` logs; `context_mut()` calls are intentionally unlogged |
| Debug groups and object labels | Push/pop groups and label live objects | Implemented | `poc/gles/src/debug.rs:305-327` | `poc/gles/tests/m3.rs` `groups_and_labels_survive_snapshot_round_trip` | WebGL2-equiv | Labels survive snapshot/restore |
| Cumulative error flag, count and ring overflow | Track errors across ring eviction and restore | Implemented | `poc/gles/src/debug.rs:196-215`, `poc/gles/src/debug.rs:329` | `poc/gles/tests/m3.rs` `error_flag_and_count_survive_overflow_and_restore` | WebGL2-equiv | 256-entry ring, oldest evicted first |
| Bad-enum and incomplete-FBO diagnostics | The M3 acceptance contract names these paths | Partial | `poc/gles/src/debug.rs:158-213` | `poc/gles/tests/m3.rs` `unsupported_format_appends_exact_message_and_survives_restore`, `incomplete_framebuffer_appends_exact_message_and_survives_restore` | WebGL2-equiv | `UnsupportedFormat` (the reachable bad-enum/format path) and `IncompleteFramebuffer` each append exactly one stable message and preserve the cumulative error state across snapshot/restore. `UnsupportedMode` cannot be constructed through the public API because `Mode` has only `Triangles`; that exact path remains unverified |

### Queries, sync, fences and remaining core areas

| ES 3.2 feature | Requirement (one line) | Status | Implementation (path:line) | Test / evidence | Browser path | Notes |
|---|---|---|---|---|---|---|
| Occlusion queries | Count samples passing the depth test | Out of scope | `docs/gles-profile.md:20` | — | none | Named non-goal |
| Timer/pipeline-statistics queries, sync objects/fences, conditional render, finish/flush | Asynchronous query and synchronization surface | Deferred | `docs/gles-profile.md:20`, `poc/gles/src/lib.rs:646` | — | WebGL2-equiv | The pipeline is synchronous; only custom counters exist |
| Transform feedback | Capture transformed vertices into buffers | Out of scope | `docs/gles-profile.md:20` | — | none | Named non-goal |
| Geometry shading and tessellation | Geometry and tessellation stages | Out of scope | `docs/gles-profile.md:19` | — | none | Named non-goal |
| Multiview, cube-map arrays, cross-context sharing | View/array variants and shared objects | Out of scope | `docs/gles-profile.md:19-20`, `poc/gles/src/lib.rs:52-56` | — | none | Handles are valid only in the creating context |

### Other

| ES 3.2 feature | Requirement (one line) | Status | Implementation (path:line) | Test / evidence | Browser path | Notes |
|---|---|---|---|---|---|---|
| Snapshot and restore | Serialise state and pixels; reproduce the remaining stream byte-for-byte | Implemented | `poc/gles/src/lib.rs:968-1504` | `poc/gles/tests/m0.rs` `snapshot_restore_reproduces_command_stream`, `poc/gles/tests/spin_smoke.rs` `snapshot_after_frame_25_reproduces_frame_26` | none | Custom `LGLE` format, not an ES feature |
| Deterministic counters | Draw, vertex, fragment, sample, byte and cycle telemetry | Implemented | `poc/gles/src/lib.rs:491-503`, `poc/gles/src/pipeline.rs:253-255` | `poc/gles/tests/m1.rs` `gles_counters_are_stable_across_repeated_runs` | none | Simulated cycle model; not wall-clock |

## Web exposure

The panel does not surface the general GLES API. There is no wasm export for
creating contexts, binding buffers, compiling shaders or choosing an arbitrary
snapshot stream. The host can only run the fixed workloads that the bridge
embeds. V2 M1 adds one narrow exception: the bridge can snapshot and restore
its own fixed Checkers context through `gpu_snapshot_store` and
`gpu_snapshot_restore`; the byte stream is not caller-supplied, and the bridge
checks its saved SHA-256 before restoring. Sprint 7B adds a second fixed
surface: `gpu_profile_workloads()` and `gpu_run_profile(workload)` run one of
four named v0.1 workloads. The caller supplies only a small registry index;
there is no context, shader source, buffer or dispatch argument.

`web/manifest.json:25-33` declares the capability flags:

| Flag | Value | Meaning in this build |
|---|---|---|
| `reference` | `true` | 128×128 reference frame (`gpu_run_reference`) |
| `checkers` | `true` | three Checkers parity frames (`gpu_run_checkers`) |
| `gemSpin` | `true` | gem model spin (legacy alias path) |
| `modelSpin` | `true` | four 50-frame model spins (`gpu_run_spin`) |
| `compute` | `false` | no general compute API; fixed compute workloads are exposed only through `profile` |
| `glsl` | `false` | no source-compilation entry point; fixed GLSL is a `profile` workload |
| `profile` | `true` | four fixed v0.1 workloads (`gpu_profile_workloads`, `gpu_run_profile`) |
| `snapshot` | `true` | bridge-scoped Checkers session store/restore (`gpu_snapshot_*`) |

The wasm exports listed in `web/README.md` plus the V2 M1 and Sprint 7B
additions are `gpu_run_reference`, `gpu_run_checkers`,
`gpu_checkers_session_begin`, `gpu_checkers_session_step`,
`gpu_snapshot_store`, `gpu_snapshot_restore`, `gpu_snapshot_tick`,
`gpu_snapshot_len`, `gpu_run_spin`/`gpu_run_gem`, `gpu_profile_workloads`,
`gpu_run_profile`, the spin-model/frame metadata and frame/hash/stats pointers.
There is still no `gpu_create_context`, `gpu_create_program_from_source` or
`gpu_dispatch`.

These flags gate boot rather than decorate the manifest. `web/panel.js`
requires the object to be present with boolean known flags and checks both
directions before it renders any test card or reveals the panel:

- every declared test must map to an enabled capability (`reference` →
  `reference`, `checkers` → `checkers`, `model-spin`/`kind: "spin"` →
  `modelSpin`, `snapshot`/`kind: "snapshot"` → `snapshot`); otherwise boot
  refuses with `CAPABILITY_MISMATCH`;
- every `true` flag must have a panel handler and its exports. `reference`,
  `checkers`, `gemSpin`, `modelSpin` and `snapshot` do; `compute` and `glsl`
  have no handler, so a `true` value refuses boot with
  `CAPABILITY_UNSUPPORTED` instead of being ignored;
- a missing or non-boolean known flag refuses boot with `CAPABILITY_INVALID`.

The recovery panel names the offending test or flag. Unknown flags are
ignored, and the flags add no ABI surface.

What the native crate supports but the browser does not expose:

- The GLSL subset (`create_program_from_source`) is used internally by the spin
  and fixed Profile workloads, but there is no caller-facing compile API.
- Compute (`compute.rs`) and the debug wrapper (`debug.rs`) have no general
  wasm exports. `compute` and `glsl` remain `false`; a `true` value refuses
  boot. The fixed Sobel and TileDiff compute workloads run only through
  `gpu_run_profile`, and the panel labels them WASM CPU compute, not WebGPU.
  Snapshot/restore is exposed only for the bridge’s own Checkers context, not
  as a caller-supplied `LGLE` stream.
- The panel’s 3D cards exercise depth testing, sRGB/alpha and the GLSL spin
  shader indirectly; the ES-style API itself stays behind the fixed exports.

## Open gaps

Ordered by what blocks the next plausible workload, not by ES chapter order.
The admission gate is quoted from `docs/gles-profile.md:220` ([profile](gles-profile.md)):

> Before adding any further ES feature, record: the named workload, the measured
> baseline bottleneck, the deterministic oracle, the snapshot test, the tick-cost
> model, and the verification command. Adoption requires either a measured win or
> a named workload that cannot be expressed without the feature plus an exact
> pixel/reference oracle. If neither exists, mark it deferred and remove it.

1. **Perspective-correct interpolation** — closed in v0.1 Sprint 1
   (`poc/gles/src/pipeline.rs:92-139`). The `w == 1` path is retained exactly
   for the existing orthographic workloads; see
   `poc/gles/tests/primitives.rs` `perspective_correct_interpolation_differs_from_screen_linear`.
2. **Back-face culling** — closed in v0.1 Sprint 1
   (`poc/gles/src/lib.rs:1105-1119`, `poc/gles/src/pipeline.rs:540-570`).
   Culling is disabled by default and the pinned hashes are unchanged.
3. **Indexed draws and non-triangle primitives** — closed in v0.1 Sprint 1
   (`poc/gles/src/pipeline.rs:842-915`). Element buffers, u16/u32 indices and
   points/lines/strips/fans are implemented; base-instance and indirect draws
   remain deferred.
4. **Texture formats and mipmaps** — closed for the profile in v0.1 Sprint 2A
   (`poc/gles/src/lib.rs:982-1052`). Mip chains, deterministic generation,
   LOD-based min/trilinear filtering, R8/RG8 and depth/depth-stencil formats
   are implemented and tested in `poc/gles/tests/sprint2a.rs`. R16F/RGBA16F
   half-float colour and anisotropic filtering remain deferred.
5. **Depth/stencil textures, blit and draw buffers** — closed for the profile in
   v0.1 Sprint 2A (`poc/gles/src/framebuffer.rs:142-230`,
   `poc/gles/src/framebuffer.rs:682-820`). Depth/depth-stencil attachments,
   depth/stencil readback, colour/depth/stencil blit, defined invalidation and
   `draw_buffers` selection are implemented. Distinct per-attachment shader
   outputs were closed in v0.1 Sprint 3; shader depth-comparison sampling is not
   exposed.
6. **GLSL language breadth** — closed for the Sprint 3 profile
   (`poc/gles/src/glsl/`, `docs/gles-glsl.md`). Loops, user functions, local
   arrays/structs, `switch`, logical operators, integer/boolean vectors,
   `mat2/3/4`, common math built-ins and `gl_FragCoord` are implemented with
   exact rendered oracles. Derivatives (`dFdx`/`dFdy`/`fwidth`) remain deferred:
   the one-fragment-at-a-time interpreter has no per-quad neighbour model, and
   faking a derivative would be incorrect. Uniform blocks remain deferred by
   the Sprint 2 admission decision. Arrays/structs are local-only.
7. **Debug coverage** (`poc/gles/src/debug.rs:158-213`). The reachable
   `UnsupportedFormat` and `IncompleteFramebuffer` diagnostics are now tested.
   The exact `UnsupportedMode` path is not constructible because `Mode` has one
   variant; adding a rejected mode only to test the message would grow the API
   without a workload.
8. **Browser exposure** (`web/manifest.json:25-33`). If any of the above ships
   in the panel, the bridge needs the new export and the panel needs its
   capability handler before the manifest flag can be set `true`; a `true`
   flag without a handler already refuses boot with `CAPABILITY_UNSUPPORTED`,
   and a declared test with its flag `false` refuses boot with
   `CAPABILITY_MISMATCH`.

## Documentation drift review

The 2026-12-09 review found six prose/code mismatches: the stale crate layout, the
unqualified “FBO + MRT” claim, missing indexed-draw and non-triangle non-goals,
the over-broad M3 “bad-enum” wording, the over-broad M2 SSBO/image/barrier
wording, and the absent capability-enforcement note in the docs index. All six
were corrected in `56b3bf1` and `a7aed4c`; matrix row statuses did not change.
The Sprint 2A update also removed the stale “mipmaps never generated”, “min
filter unused” and “depth is never a texture” notes from the crate-level docs
and the rows above. The `UnsupportedMode` debug path remains untestable through
the public API, as recorded in the Debug output row above.