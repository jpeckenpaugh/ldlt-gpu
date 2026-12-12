# Lodolite GPU Profile v0.1 — Statement of Work

Status: **draft v0.1 SOW**, incorporating and replacing the former standalone
`docs/lodolite-gpu-ux-sow.md`.
Owner: PM. Release/version decisions remain with the project owner.

Related documents:

- [`gles-profile.md`](gles-profile.md) — accepted M0–M4 profile
- [`gles-glsl.md`](gles-glsl.md) — current restricted GLSL subset
- [`gles-es32-matrix.md`](gles-es32-matrix.md) — ES 3.2 gap analysis
- [`WEB_PANEL.md`](WEB_PANEL.md) — panel contract and V1/V2 behavior
- [`MODEL_SPIN.md`](MODEL_SPIN.md) — 3D workload evidence
- [`../PROJECT.md`](../PROJECT.md) — durable stage register
- [`../AGENTS.md`](../AGENTS.md) — assignment and verification protocol

## 1. Purpose

Lodolite GPU Profile v0.1 expands the accepted M0–M4 software GPU from a
workload-specific capability profile into a broader, self-contained
**OpenGL ES 3.0/3.1-style profile** for named deterministic workloads, and
ships the operator-facing control panel that makes the result legible.

This is a **capability profile**, not a conformance implementation. It does not
claim OpenGL ES 3.0, 3.1 or 3.2 conformance.

The profile has two co-equal deliverables:

1. a broader deterministic GPU core with stable snapshots and exact-frame
   evidence;
2. a device-first browser panel that lets an operator choose a workload, run it,
   understand its verdict, inspect evidence, and return without losing context.

Full ES 3.2 coverage, conformance testing, geometry/tessellation shaders, ASTC,
multiview, and similar conformance-scale features are explicitly deferred.

## 2. Baseline

The starting point is the accepted M0–M4 implementation:

- `crates/ldlt-gles` is `#![no_std]` + `alloc`, forbids `unsafe`, and has no external
  production dependencies.
- 60 GLES tests and the web panel smoke suite pass.
- The ES 3.2 gap matrix currently records:

```text
Implemented   29
Partial        9
Deferred      16
Out of scope  10
Unverified     0
Total         64
```

- The native GPU appliance uses `ldlt-gles` through `gpu-device`, with the
  pinned reference hash `0x09bf7db223e17525`.
- The panel exposes Reference, Checkers parity, four 3D model spins, and
  Snapshot & resume.
- Computed work (M2), restricted GLSL (M4), and the debug wrapper (M3) exist
  natively but are not yet exposed as panel cards.
- Known limits include triangles only, no indexed draws, no culling or complete
  clipping, no mipmaps, no depth/stencil textures, no blit, one shared MRT
  output, restricted GLSL, and built-in-only compute.

## 3. Goals

### 3.1 Graphics

Add the broader ES 3.0-style graphics features needed by named workloads:

- indexed draws and element buffers
- points, lines, line strips/loops, triangle strips/fans
- front/back-face culling and winding state
- near/far and guard-band clipping
- perspective-correct interpolation
- mipmaps, LOD selection, and minimum filtering
- depth/stencil texture attachments
- framebuffer blit and invalidate
- per-attachment MRT outputs and draw-buffer selection
- additional required texture formats needed by the profile
- uniform buffer objects
- transform feedback
- broader sampler and wrap behavior

### 3.2 Shaders

Extend the restricted GLSL front end toward a practical ES 3.0/3.1 subset:

- loops
- user functions
- arrays
- structs
- `switch`
- logical `&&` / `||`
- integer and boolean vectors
- `mat2` / `mat3` / `mat4`
- derivatives and common math built-ins
- `gl_FragCoord`
- uniform blocks
- image load/store declarations needed by compute
- deterministic diagnostics for every unsupported construct

The target is not a full GLSL compiler. It is a documented subset that runs the
named workloads and rejects everything else with a positioned diagnostic.

### 3.3 Compute

Extend M2 from two built-in workloads to a broader deterministic compute
surface:

- at least two additional named workloads
- workgroup memory
- SSBO read/write and image store
- defined memory barriers
- deterministic atomics, or an explicit documented exclusion with a named
  workload gate
- snapshot between dispatches
- counters for workgroups, invocations, reads, writes and cycles

General user-authored compute shaders remain deferred unless a named workload
requires them.

### 3.4 Panel UX

The panel must make the engineering legible. The operator path is:

1. **Enter.** Boot checks lead to a ready device or an actionable recovery
   state. Root and deep links work.
2. **Choose.** Tests presents 3D Workloads, Reference, Checkers, Profile v0.1
   and Snapshot without turning the page into a dashboard. Profile v0.1 is one
   fixed-workload card/selector rather than a general GL API or shader editor.
3. **Inspect and run.** The selected workload owns the working area. Playback,
   frame scrubbing, golden comparison, and verification controls stay together.
4. **Read the verdict.** Ready, running, verified, and failed are distinct.
   Successful 3D verification says `N/N frames match`; Reference is a
   single-frame result; Checkers states that its preview is cropped and three
   full frames are hashed. Mismatch evidence is reachable.
5. **Go deeper and return.** Evidence, expected/observed values, provenance,
   host wall time and virtual cycles are available without displacing the
   workload. Selected model, frame, and completed evidence survive detail
   open/close. Switching workloads never inherits a previous PASS.

### 3.5 Publication readiness

The reusable cores remain independently packageable:

```text
ldlt-gpu-protocol
ldlt-gles
ldlt-gpu-device
```

The v0.1 SOW does not require publication, but it must not regress package
independence. Protocol and device ABI changes require an explicit compatibility
decision.

## 4. Non-goals and deferred work

Deferred to a later profile or separate program:

- full OpenGL ES 3.2 coverage
- any Khronos conformance claim
- geometry and tessellation shaders
- ASTC, ETC2/EAC, and the remaining conformance-scale compressed formats
- cube-map arrays, multiview, cross-context sharing
- general GLSL ES 3.20 language support
- a general user-authored compute compiler
- indirect draw/dispatch beyond the named workload needs
- WebGPU/hardware backend
- physical display/scan-out claims
- B28d browser appliance GPU, unless explicitly pulled into Sprint 6

These are not rejected forever. They are out of scope for v0.1 because they
change the project from a deterministic workload profile into a conformance
program.

## 5. Target capability set

The v0.1 target is a named profile, not “all ES 3.0/3.1 rows.” The following
features are in scope. Features not listed remain deferred.

| Area | v0.1 target |
|---|---|
| Draw | indexed draws, base vertex/instance, points/lines/strips/fans |
| Raster | culling, winding, complete clipping, perspective-correct varyings |
| Textures | mipmaps, LOD/min filtering, depth/stencil textures, required v0.1 formats |
| Framebuffers | blit, invalidate, per-attachment MRT, draw-buffer selection |
| Buffers | sub-data/copy where required; UBOs/transform feedback only if a named workload requires them |
| Shaders | loops, functions, arrays, structs, switch, logical ops, mat2/3/4, derivatives |
| Compute | additional workloads, workgroup memory, barriers, deterministic atomics decision |
| Debug | preserve M3; extend only where new features need diagnostics |
| Panel | Device, Tests, Quickstart, About, evidence, failure recovery, responsive layouts |
| Evidence | exact frame/sequence hashes, snapshot tests, counters, host-time/virtual-cycle separation |

## 6. Acceptance criteria

### 6.1 Core

- All existing M0–M4 hashes remain unchanged unless a documented workload
  change requires a re-baseline.
- Every new feature has a named workload, a deterministic oracle, a snapshot
  test, and a verification command.
- Cached-vs-direct and repeated-run parity are exact where the profile claims
  exactness.
- No panic on malformed handles, buffers, frames, or snapshots.
- Counters remain deterministic; wall time remains host-only.
- `#![no_std]`, `#![forbid(unsafe_code)]`, and zero external production
  dependencies are preserved unless explicitly changed by decision.
- `cargo test`, clippy, rustdoc, wasm build, and package checks stay green.

### 6.2 Panel

- Boot, recovery, Device, Tests, Quickstart, and About are usable at phone,
  portrait-tablet, and landscape-tablet widths.
- Every result states what was tested, what matched, and whether the evidence is
  current or from a prior run.
- Hash/evidence text wraps without horizontal page scroll.
- Keyboard navigation, visible focus, focus return, reduced motion, and touch
  target sizes meet the UX SOW.
- Existing deep links, Run all, reference frame, Checkers hashes, snapshot
  drill, model spins, and manifest capability contract remain intact.

### 6.3 Release evidence

- Exact commands and outputs for each sprint.
- Screenshots for phone, portrait tablet, and landscape tablet.
- Updated Quickstart capture and PDF if the operator path changes.
- No version bump without the project owner’s release decision.

## 7. Workstreams and ownership

| Identifier | Owns | Editable paths |
|---|---|---|
| `lodolite.gpu.device` | GPU state machine, raster, textures, compute, GLSL, snapshots, counters | `crates/ldlt-gles/src/`, `crates/ldlt-gles/tests/`, `crates/ldlt-gles/examples/` |
| `lodolite.gpu.harness/1` | Manifest, ABI, capability contract | `web/manifest.json`, `crates/ldlt-gpu-web/`, `web/build.sh` |
| `lodolite.gpu.host` | Boot, orchestration, playback, timing, comparisons | `web/panel.js` host sections |
| `lodolite.gpu.panel` | DOM, screens, controls, presentation | `index.html`, `web/panel.css`, UI sections of `web/panel.js` |
| `lodolite.gpu.docs` | SOW, profile, panel, evidence, guide | `docs/`, `web/quickstart.*` |
| `lodolite.gpu.verify` | Independent gates, screenshots, hash/oracle checks | read-only plus `/tmp` evidence |

The PM assigns one owner per path set. The core, harness, panel, and docs
workstreams must not silently edit each other’s files.

## 8. Sprint breakouts

These sprints extend the accepted M0–M4 baseline. They do not renumber or
invalidate the historical M0–M4 acceptance records.

### Sprint 0 — Contract and baseline

**Outcome:** this SOW, the reconciled UX requirements, and a review of the
current profile matrix.

Deliverables:

- this document absorbs and replaces the former standalone UX SOW
- documentation index and project register point to this SOW
- current M0–M4 baseline and known gaps are recorded
- deferred ES 3.2 work is explicit

Gate:

```text
reviewed SOW + no conflicting UX brief
```

### Sprint 1 — Graphics foundation A

**Outcome:** broader geometry and raster behavior.

Deliverables:

- indexed draws and element buffers
- points, lines, strips, fans
- culling and winding state
- complete clipping and perspective-correct interpolation
- deterministic pixel oracle for each new primitive/mode

Gate:

```text
new primitive tests + snapshot tests + no existing hash drift
```

### Sprint 2 — Graphics foundation B

**Status:** cleared in Sprint 2A (`11e0862`). UBO/transform feedback were
deferred by the admission gate because no named v0.1 workload requires them.
Snapshot payload compatibility is a Sprint 6 release decision.

**Outcome:** texture and framebuffer completeness for v0.1 workloads.

Deliverables:

- mipmaps, LOD/min filtering
- depth/stencil texture attachments
- framebuffer blit and invalidate
- per-attachment MRT and draw-buffer selection
- required format coverage for named workloads
- transform feedback and UBO only if a named workload requires them; otherwise
  record an admission deferral

Gate:

```text
FBO/format/blit/MRT oracles + snapshot round trips + panel smoke
```

### Sprint 3 — Shader language v0.1

**Outcome:** a practical GLSL ES 3.0/3.1 subset.

Deliverables:

- loops, functions, arrays, structs, switch
- logical operators and integer/bool vectors
- `mat2`/`mat3`/`mat4`
- derivatives and common built-ins
- uniform blocks
- deterministic diagnostics and negative tests
- at least one named workload moved to shader source

Gate:

```text
positive and negative GLSL tests + exact workload parity
```

### Sprint 4 — Compute v0.1

**Outcome:** broader deterministic compute.

Deliverables:

- two additional named workloads
- workgroup memory and barriers
- expanded SSBO/image-store coverage
- deterministic atomics decision and tests, or documented exclusion
- snapshot between dispatches
- counters and report

Gate:

```text
exact integer references + deterministic counters + snapshot resume
```

### Sprint 5 — Panel UX and exposure

**Outcome:** the UX brief implemented against the new profile.

Deliverables:

- Device, Tests, Quickstart, About refined per §3.4
- compute and shader cards exposed only when their capability flags are true
- evidence/current-run separation, failure recovery, responsive layouts
- screenshots at 390 px, portrait tablet, landscape tablet
- Quickstart and PDF updated if the operator path changes

Gate:

```text
CDP/UX harness + smoke + boot recovery + accessibility/focus checks
```

### Sprint 6 — Integration and release candidate

**Outcome:** profile v0.1 release candidate.

Deliverables:

- updated profile/gap matrix and evidence map
- arm-rs GPU integration rechecked if the GLES API changed
- package/dry-run checks for reusable cores
- release notes and version recommendation for the owner
- explicit list of deferred ES 3.2 work

Gate:

```text
native GPU hash + panel smoke + profile matrix + dry-run package gates
```

## 9. UX requirements carried forward

The former `docs/lodolite-gpu-ux-sow.md` is absorbed here. Its requirements are
normative for Sprint 5:

- Start from the rendered frame when allocating space.
- On wide tablets, a navigation rail and adjacent instruments may share the
  viewport with the active workload.
- In portrait or split-width layouts, collapse secondary information before
  shrinking the preview below usefulness.
- On phones, prioritize workload, frame, action, and verdict.
- Four destinations do not require four equally dense dashboards.
- Keep host wall time, simulated device cycles, and playback cadence distinct;
  include units and measurement scope.
- A complete 50-frame verification must read as a complete sequence, not a
  single call.
- Long hashes live in details and remain inspectable without horizontal page
  scroll.
- Support touch and keyboard operation, visible focus, text labels for status,
  and focus restoration after dismissing detail.
- Preserve deliberate playback and respect reduced motion.
- A mismatch must be reachable from the affected result.
- Switching models must never assign the previous model’s PASS to the new one.
- Preserve Run all.
- Preserve the four existing 3D models and the transparent viewer matte.
- If the Quickstart changes, regenerate it once with the documented workflow.

### 9.1 Screen responsibilities

| Screen | Operator’s immediate question | Secondary information |
|---|---|---|
| Device | Did the device boot, and where do I run a workload? | Health, build identity, limits, configuration; on failure, the failed check, expected/observed values, diagnostics, and recovery action. |
| Tests | What is running, what did it draw, and did this run match? | Per-frame or sequence evidence, hashes, counters, timing, all associated with the selected workload and run. |
| Quickstart | How do I operate the panel and interpret a result? | Embedded four-page guide and download; preserve the standalone PDF and its fallback. |
| About | Which implementation produced what I see? | Build, renderer, ABI, toolchain, binary identity, and source links. |

### 9.2 UX validation

Serve the checkout with `python3 -m http.server 8000` and exercise the normal
browser UI against committed assets. Run `node crates/ldlt-gpu-web/smoke.mjs` for the ABI
and fixture baseline. The smoke test and the operator walkthrough answer
different questions.

| Validate | Evidence expected |
|---|---|
| Root boot, README demo link, existing query options and aliases | Correct initial screen, model, and action; clean first-visit capture. |
| Four 3D models | Each actual sequence verdict; playback, scrub, golden comparison, model changes; evidence belongs to the current run. |
| Reference, Checkers, Run all | Observed outcomes; Checkers crop and full-frame verification explanation together. |
| Layout and access | Narrow phone, portrait tablet, landscape tablet; orientation changes, keyboard navigation, overlays, focus return; record dimensions. |
| Failure and interruption | Missing manifest or blocked asset recovery; repeated actions/navigation during verification; no stale status or duplicate runs. |
| Guide and provenance | Quickstart, download, About; regenerate the guide if the operator path changed. Report unavailable dependencies honestly. |

## 10. Admission decisions and sprint status

Admission decisions recorded during the v0.1 work:

- **UBO and transform feedback:** deferred. No named v0.1 workload requires
  them. Revisit only with a named workload and an exact oracle.
- **Distinct per-attachment fragment outputs:** deferred to Sprint 3. Sprint 2A
  implements selected-attachment writes with the existing shaded colour.
- **Render-to-mip level > 0:** deferred until a named workload requires it.
- **R8/RG8:** retained as a small format-coverage addition; not currently
  required by a named workload.
- **Derivatives (`dFdx`/`dFdy`/`fwidth`):** deferred for v0.1. The current
  fragment interpreter runs one fragment at a time and has no deterministic
  per-quad neighbour model. They are rejected with a deterministic diagnostic.
- **Uniform blocks:** deferred with UBOs; no named workload requires them.
- **Compute atomics:** explicitly excluded for v0.1. No named workload requires
  them; there is no atomic API or atomic counter. A future atomic workload needs
  its own exact oracle and admission decision.
- **GLSL arrays/structs:** local-only in v0.1. No array/struct parameters,
  returns, or nesting; runtime indices clamp deterministically.
- **Snapshot payload:** Sprint 2A and Sprint 3 extended the payload. The
  release candidate bumps the `LGLE` snapshot format to version 2 and rejects
  version-1 snapshots with `SnapshotVersion`. Same-build snapshots remain the
  supported path; archived cross-build snapshots are not promised.
- **Crate version:** `ldlt-gles` remains `0.1.0`. It has not been publicly
  published before, so the expanded API is still the first `0.1.0` release
  candidate; no version bump is needed.

Status:

| Sprint | Status | Evidence |
|---|---|---|
| 0 — contract | cleared | SOW commit `d60400f` |
| 1 — graphics A | cleared | `39aa729`; 15 new primitive tests; M0–M4 hashes unchanged |
| 2 — graphics B | cleared | `11e0862`; 9 new 2A tests; 87 GLES tests; hashes/smoke unchanged; 2B deferred |
| 3 — shaders | cleared | `51ee1b0`; 19 GLSL tests; named workload hash `28180969…cf11`; derivatives/uniform blocks deferred |
| 4 — compute | cleared | `2817889`; SobelMagnitude + TileDiffMax; workgroup scratch/barriers; atomics excluded |
| 5 — panel UX | cleared | `2e1673c`; 178 UX assertions; smoke 5,905; Quickstart refreshed for four tabs; wasm/pins unchanged |
| 6 — integration/release candidate | cleared | snapshot v2 (`LGLE` 2, v1 rejected with `SnapshotVersion`); wasm rebuilt (`wasm-20261212-030330`); Quickstart re-baselined; `ldlt-gles` synced |
| 7B — Profile v0.1 panel exposure | cleared | Profile card, fixed workload selector, additive `gpu_profile_workloads`/`gpu_run_profile`; wasm `wasm-20261212-033056`, 413,315 bytes, sha256 `b353219e…6aeda74`; smoke 6,023; UX assertions refreshed; five-tab Quickstart |

Sprint 5 did not rebuild the wasm or change any manifest, fixture or ABI pin.
The committed wasm predated the Sprint 4 `crates/ldlt-gles` compute change, so
`sh web/build.sh --check` failed at HEAD and at `2e1673c`. Sprint 6 rebuilt the
wasm and manifest build facts (`wasm-20261212-030330`, 387,081 bytes, sha256
`42320d58d259c149b073a3634c010f8e110063c356881df65ec692a1888c52db`) and
regenerated the four-page Quickstart. Sprint 6 also bumps the `LGLE` snapshot
format to version 2: current snapshots round-trip, while version-1 streams are
rejected with `SnapshotVersion` by both the bridge header check and
`Context::restore`. Same-build snapshots remain the only supported path.
`build.sh --check`, the 5,905-assertion smoke and the 178 UX assertions passed;
panel version, ABI, capabilities, fixtures and export behavior were unchanged.
Sprint 7B now exposes the named v0.1 profile through one fixed **Profile v0.1**
Tests card: Graphics 320×320, GLSL 256×256, Compute · Sobel 128×128 and
Compute · TileDiff 128×128, each compared with its pinned SHA-256. The bridge
adds only `gpu_profile_workloads()` and `gpu_run_profile(workload)`; ABI 1 and
all earlier exports remain unchanged. `capabilities.profile` is `true` while
`compute` and `glsl` remain `false`; compute copy says **WASM CPU compute** and
makes no WebGPU claim. The card resets on workload switch, uses the existing
verdict/evidence/canvas/host-time/counter patterns, and adds no shader editor or
arbitrary command input. Sprint 7B rebuilds the wasm
(`wasm-20261212-033056`, 413,315 bytes, sha256
`b353219ee65ac572cd6e32be7de376168ff6c23377c10a7634b93c6a96aeda`), extends the
smoke suite to 6,023 assertions, refreshes the UX harness for five tabs, and
regenerates the five-tab Quickstart PDF once.

## 11. Definition of done

Profile v0.1 is complete when:

1. every in-scope feature in §5 is implemented and has named evidence;
2. all existing M0–M4 goldens remain pinned and pass;
3. the panel can boot, run, explain, recover, and retain context on phone and
   tablet layouts;
4. the profile matrix is updated with implemented/partial/deferred status and no
   overclaim;
5. the evidence map and release notes are current;
6. the project owner has an explicit decision on release version and any
   publication step.

Full ES 3.2 coverage is not part of this definition.
