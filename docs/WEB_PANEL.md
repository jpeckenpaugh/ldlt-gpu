# Lodolite GPU web panel — UX and interface plan

Status: **V1 (panel 0.1.1, ABI 1) implemented and independently accepted
2026-12-08.** Sprint 6 rebuilt the committed wasm from the current `crates/ldlt-gles`
(Sprint 1–4) with the Sprint 6 snapshot v2 bump. Sprint 7B adds the fixed
Profile v0.1 Tests card: build `wasm-20261212-041405`, 413,347 bytes, sha256
`24ff34a36ca3ab2ba94cb4237aa704b1245b2de4b87329c41dda37e600020e06`;
`build.sh --check` passes with panel version and ABI 1 unchanged.
The V2 **Exposure** milestone M1 adds the Snapshot & resume
Checkers drill to the live panel. Sprint 5 of the v0.1 profile closes the panel
UX/exposure pass against that same panel version and ABI: failure evidence and
retry for a mismatched fixture or failed run. Sprint 7B adds one Profile v0.1
card with a four-workload selector and refreshes the five-tab Quickstart guide.
Panel version is `0.1.1`; ABI remains `1` with additive exports only. Serve the committed static panel locally.
Owner: PM. Implementation split between a wasm-bridge owner, a frontend owner,
and a documentation/PDF owner. Independent review completed before deployment.

## 1. Goal

Replace the "project dashboard" exposure surface with a **device-first control
panel** for a virtual GPU appliance. The page boots the device, verifies it,
lets the visitor configure it, runs visual tests, and shows live instruments.
Project narrative, source links and methodology move to **About** and the
**Quickstart** PDF.

The JavaScript hypervisor is both the frontend and the **contract
coordinator**: it validates a build manifest and ABI, renders controls from
capabilities, runs tests, and owns host-side timing. The wasm module owns
deterministic GPU state.

## 2. Experience sequence

```text
white empty page
  → lodolite mark + four boot checks
      manifest / ABI
      wasm exports
      reference frame hash
      device ready
  → device panel
  → configure / run a test
  → instruments settle
```

- No hero copy, no benchmark table above the fold, no raw log on the primary
  surface.
- A failed boot becomes a recovery panel with the failing check, expected vs
  observed, error code, "Copy diagnostics", and an expandable raw detail.
- `prefers-reduced-motion` removes the boot animation and gauge needles.

## 3. Screen map

| Screen | Contents |
|---|---|
| **Boot** | white field, small mark, four checked steps, thin progress line |
| **Device** | status pill, build/version, health, limits, primary actions, test cards |
| **Tests** | workload tabs for 3D Workloads (four model spins), Reference frame, Checkers parity, Profile v0.1 (four fixed workloads) and Snapshot & resume; one focused work area, verdict, evidence disclosure |
| **Instruments** | compute/coverage, traffic, velocity, parity; desktop/wide-tablet rail, portrait/mobile flight strip |
| **Quickstart** | embedded 4-page PDF + download, with on-demand "Reading a result" guidance; primary reference for new/returning visitors |
| **About** | UI/hypervisor/ABI/renderer versions, wasm hash, toolchain chain, source links |

The **Device** screen is the landing screen after boot. Top-level navigation is
a segmented control on mobile and a narrow left rail on desktop.

### 3.1 Tests workbench and verdict (UX pass 2026-12-09)

Tests is a workload-focused workbench rather than a stack of equally dense
cards:

- **Choose.** A five-way tab list (3D Workloads, Reference, Checkers,
  Profile v0.1, Snapshot) selects one work area. Only the selected workload is
  visible; its model or workload picker, frame, playback, primary action and
  verdict stay together.
- **Verdict.** A named state block precedes the evidence. States are `Ready`
  (neutral), `Running` (accent), `Verified` (green, text label plus check) and
  `Failed` (red, text label plus bang). Successful 3D reports
  `N/N frames match`; Reference reports a single-frame result; Checkers reports
  `3/3 full frames match` and states that its preview is a cropped board while
  three full 1280 × 720 frames are hashed. Profile v0.1 reports a single fixed
  workload and names its dimensions; compute workloads are labelled
  **WASM CPU compute** (deterministic wasm CPU work, not WebGPU).
- **Evidence.** A completed card shows its verdict and the `View evidence`
  control; expected and observed hashes, host wall time, counters and the
  `Evidence & provenance` body stay inside the disclosure until it opens. The
  facts remain live while hidden, so they are current when revealed. The body
  carries hashes in full (wrapped, never horizontally scrolled), fixture and
  sequence pins, stats parity, host wall time scoped to the run and simulated
  cycles labelled virtual. On a mismatch the control label becomes
  `Inspect mismatch evidence`; failures also offer a retry. A failed run or a
  fixture whose sequence pin disagrees with the manifest populates the same
  disclosure with the diagnostic code, expected and observed values, and a
  `Retry run` action instead of opening an empty "No run yet" body.
- **Currency.** Switching workload, model or Profile v0.1 workload clears the
  badge, observed values and verdict so a prior PASS is never inherited. Instruments keep the last run's
  readings but mark them `Prior run` and name the current selection until a new
  run completes. `Run all` still runs each workload in sequence.
- **Focus.** Opening evidence moves focus to its summary. `Esc` closes the
  disclosure and restores focus to the evidence toggle; the summary is visually
  hidden in the closed card so focus is never stranded there. Workload tabs and
  the Profile v0.1 selector support arrow, Home and End navigation. Touch targets are at least 44 px on
  coarse pointers.
- **Breakpoints.** At 1024 px and wider the navigation rail and instrument rail
  sit beside the work area; on short landscape tablets the rendered frame is
  capped at `40vh` so controls and verdict remain visible. Below 1024 px the rail
  becomes a top segmented control and instruments move to the flight strip.
  Below 600 px the Tests title block and explanation collapse; the frame is
  capped at 220 px so workload, frame, action and verdict lead the screen.

### 3.2 Quickstart result guidance (2026-12-09)

The Quickstart tab keeps the `Reading a result` heading and its guide, but the
four verdict explanations are on demand:

- A labelled `(i)` button follows the heading. It is a real button with the
  accessible name `How to read a result`, `aria-expanded` and `aria-controls`;
  no explanations are laid out while it is closed.
- Activating it opens a named, non-modal dialog anchored under the control on
  wide screens and presented as a bottom sheet on phones. Focus moves into the
  dialog on open. `Esc` and the close button close it and return focus to the
  `(i)` button; an outside click closes it without moving focus. Leaving
  Quickstart closes it without restoring focus to the now-hidden control. Focus
  is not trapped.
- The four rows (Not run, Running, Verified, Failed) remain the panel's only
  content. The info control and close button are at least 44 px on coarse
  pointers, and the open sheet has no horizontal overflow at 390 px.

### 3.3 Profile v0.1 (Sprint 7B, 2026-12-12)

The fifth Tests tab exposes the named v0.1 profile through one fixed-workload
card. Its selector offers Graphics (320×320), GLSL (256×256), Compute · Sobel
(128×128) and Compute · TileDiff (128×128); each runs through
`gpu_run_profile(index)` and is compared with its pinned SHA-256:

```text
Graphics          d0ced4cbe71be9ac94c0a04e8257a2eb817bd00528d450c0584e5dde7e0035f7
GLSL              f41d259598496738f4352b8aafab1108b98dc2e1056fd66791138a4402a50d01
Compute · Sobel   7729ac9181f8987d3f298cc1ea67987f30927eb48fee9e09f597b6007ca259be
Compute · TileDiff eba3927f651b0fee61f19a013d88194488680692208b990309482ca486b84729
```

The card reuses the existing verdict, evidence, canvas, host-time and simulated
counter patterns. Selecting a different workload resets the badge and evidence,
so a previous PASS is never inherited. The compute entries are deterministic
wasm CPU compute and are labelled that way; nothing in this card claims WebGPU
or hardware execution. There is no general GL API, shader editor or arbitrary
command input. `?demo=profile` opens Tests and runs the selected workload.

### 3.4 Snapshot & resume (V2 M1, 2026-12-09)

The final Tests tab exercises real continuation state rather than a replay:

1. `gpu_checkers_session_begin()` resets the Checkers scene to tick 0.
2. One `gpu_checkers_session_step()` applies only the tick-20 move.
3. `gpu_snapshot_store()` copies the live Checkers context into a
   bridge-owned static slot.
4. A second step reaches tick 40; its full-frame SHA-256 is **hash A**.
5. `gpu_snapshot_restore()` restores the saved tick-20 context.
6. A final step reaches tick 40 again; its hash is **hash B**.

Both hashes must equal the pinned tick-40 fixture hash
`0ae34bf74b49ec117c6b40c698e6dc686889c3e3ab17516b92001d60950667a3`.
The card states that the restored continuation matched, and keeps the tick,
both full hashes and the expected pin visible after the drill. Evidence adds
the operation timeline, saved tick, snapshot byte length, host wall time and
counters. The continuation also verifies the saved tick-20 frame after restore,
so hash B cannot come from a tick-0 rebuild. `?demo=snapshot` opens Tests and
runs the drill. The restored path is never a destructive control in production;
absent/corrupt snapshot failures are covered by the wasm smoke gate.

On `gpu_snapshot_store()` the bridge computes SHA-256 over the complete `LGLE`
format-version-2 byte stream and keeps the 32-byte digest in a fixed static.
On `gpu_snapshot_restore()` it checks the magic and version-2 header, recomputes
and compares the digest, and only then calls `Context::restore`, which validates
the full structure before replacing live state. Version-1 streams are rejected
by both the bridge header check and `Error::SnapshotVersion`; snapshots are
same-build only, and archived cross-build snapshots are not promised. A header
or payload change returns nonzero, records the snapshot error, and leaves the
live frame, hash, session tick and stored slot unchanged. Atomic replacement
applies to checksummed snapshots; the digest is what makes a payload edit
detectable.

At phone width the five tabs use a two-row grid instead of shrinking labels.
Hashes wrap with `overflow-wrap: anywhere`; neither the summary nor evidence
introduces horizontal scrolling at 390 px.

## 4. Visual language

- White / `#F2F2F7` grouped background, white cards, hairline separators.
- System UI font stack; 34 px large title, 17 px body, 13 px secondary.
- 10–14 px card radii, 44 px minimum row height, safe-area padding.
- One accent colour for actions/selection; green/amber/red only for health.
- iOS-like grouped rows and switches; NVIDIA/Android-like category grouping.
- No literal phone bezel on desktop: a centered 420 px panel is enough.
- Gauges are SVG arcs with large monospaced readouts, not chart libraries.
- Pass/fail uses text + icon, not colour alone.

## 5. Minimal interface service

### 5.1 Manifest

Served as `web/manifest.json`, generated by the build. The hypervisor refuses
to boot if the schema or ABI does not match.

`capabilities` is an enforced contract, not decorative metadata. At boot the
panel requires `capabilities` to be an object whose known flags
(`reference`, `checkers`, `gemSpin`, `modelSpin`, `compute`, `glsl`,
`profile`, `snapshot`) are present booleans. It then checks both directions:

- a declared test requires its capability to be `true` (`reference` test →
  `reference`; `checkers` test → `checkers`; `model-spin` or any
  `kind: "spin"` test → `modelSpin`; `snapshot` or any `kind: "snapshot"` test
  → `snapshot`); otherwise boot fails with `CAPABILITY_MISMATCH`, naming the
  test and flag;
- a capability that is `true` requires a handler and the exports this panel
  build uses (`gpu_run_reference`; `gpu_run_checkers`; `gpu_run_spin`,
  `gpu_spin_models`, `gpu_spin_frames`; `gpu_run_gem`, `gpu_gem_frames`;
  `gpu_checkers_session_begin`, `gpu_checkers_session_step`,
  `gpu_snapshot_store`, `gpu_snapshot_restore`, `gpu_snapshot_tick`,
  `gpu_snapshot_len`; `gpu_profile_workloads`, `gpu_run_profile`). `compute`
  and `glsl` remain `false` and have no handler, so setting them `true` fails
  boot with `CAPABILITY_UNSUPPORTED` instead of being ignored.

A missing or non-boolean known flag fails with `CAPABILITY_INVALID`. All three
codes reuse the normal boot-failure recovery panel, including the offending
flag or test in expected/observed and the raw detail. The checks run after the
schema, ABI and reference diagnostics, so a broken schema still reports the
schema error first. Unknown flags are ignored; this introduces no new ABI.

```json
{
  "schema": "lodolite.gpu.harness/1",
  "ui": { "minVersion": "0.1.1" },
  "build": {
    "id": "wasm-<date>",
    "renderer": "cad3580",
    "wasmSha256": "<sha256>",
    "builtAt": "<iso-8601>",
    "toolchain": { "rustc": "...", "cargo": "...", "wasmOpt": "..." }
  },
  "abi": { "version": 1, "transport": "wasm" },
  "limits": { "maxWidth": 1280, "maxHeight": 720 },
  "capabilities": {
    "reference": true,
    "checkers": true,
    "modelSpin": true,
    "gemSpin": true,
    "compute": false,
    "glsl": false,
    "profile": true,
    "snapshot": true
  },
  "tests": [
    { "id": "model-spin", "label": "3D Workloads", "kind": "spin", "frames": 50, "width": 320, "height": 320,
      "models": [
        { "id": "gem", "label": "Lodolite gem", "fixture": "fixtures/gem-spin/gem_spin.json", "framesDir": "fixtures/gem-spin/frames" },
        { "id": "npu", "label": "NPU board", "fixture": "fixtures/npu-spin/npu_spin.json", "framesDir": "fixtures/npu-spin/frames" },
        { "id": "human", "label": "Human-in-the-Loop", "fixture": "fixtures/human-spin/human_spin.json", "framesDir": "fixtures/human-spin/frames" },
        { "id": "buddha", "label": "Digital Buddha", "fixture": "fixtures/buddha-spin/buddha_spin.json", "framesDir": "fixtures/buddha-spin/frames" }
      ] },
    { "id": "reference", "label": "Reference frame", "expected": "0x09bf7db223e17525", "width": 128, "height": 128 },
    { "id": "checkers", "label": "Checkers parity", "expected": ["6c76c346...", "3836c929...", "0ae34bf7..."], "width": 1280, "height": 720 },
    { "id": "profile-v01", "label": "Profile v0.1", "kind": "profile", "hash": "sha256",
      "workloads": [
        { "id": "graphics", "label": "Graphics", "width": 320, "height": 320, "expected": "d0ced4cb..." },
        { "id": "glsl", "label": "GLSL", "width": 256, "height": 256, "expected": "f41d2595..." },
        { "id": "compute-sobel", "label": "Compute · Sobel", "width": 128, "height": 128, "expected": "7729ac91..." },
        { "id": "compute-tilediff", "label": "Compute · TileDiff", "width": 128, "height": 128, "expected": "eba3927f..." }
      ] },
    { "id": "snapshot", "label": "Snapshot & resume", "kind": "snapshot",
      "expected": "0ae34bf74b49ec117c6b40c698e6dc686889c3e3ab17516b92001d60950667a3",
      "width": 1280, "height": 720, "hash": "sha256" }
  ]
}
```

### 5.2 Wasm ABI

Minimal control/data plane. No wasm-bindgen; static buffers and plain
`extern "C"` exports. One allocator inside wasm; no allocator crossing the ABI.

```text
gpu_abi_version()        -> u32
gpu_health()             -> u32      0 = ok, bitmask otherwise
gpu_last_error()         -> u32
gpu_reset()              -> u32
gpu_run_reference()      -> i32      render the 128x128 reference scene
gpu_run_checkers(frame)  -> i32      frame 0 initial, 1 first, 2 second, 3 tick600
gpu_checkers_session_begin() -> i32  reset Checkers session to tick 0
gpu_checkers_session_step()  -> i32  advance one move: 0→20 or 20→40
gpu_snapshot_store()     -> i32      capture Checkers context + SHA-256 into the slot
gpu_snapshot_restore()   -> i32      verify header/digest/structure, then restore

gpu_snapshot_tick()      -> u32      saved snapshot tick (20 in the drill)
gpu_snapshot_len()       -> u32      saved snapshot byte length

gpu_profile_workloads()  -> u32      fixed Profile v0.1 workload count (4)
gpu_run_profile(workload)-> i32      run fixed workload 0..3 into frame/hash/stats
gpu_frame_ptr()          -> *const u8
gpu_frame_len()          -> u32
gpu_frame_width()        -> u32
gpu_frame_height()       -> u32
gpu_hash_ptr()           -> *const u8   ASCII hex / 0x-prefixed FNV
gpu_hash_len()           -> u32
gpu_stats_ptr()          -> *const f64
gpu_stats_len()          -> u32
```

Stats layout (`f64[8]`):

```text
[draws, instances, vertices, fragments, texture_samples,
 bytes_written, simulated_cycles, parity]
```

`parity` is `1.0` when the renderer's own expected hash matched, else `0.0`.
Graphics profile workloads map draws/vertices/fragments/texture samples into
the same slots. Compute profile workloads reuse the array as
`[dispatches, workgroups, invocations, ssbo_reads, ssbo_writes, bytes_written,
cycles, parity]`; the panel relabels the counters for those entries. Host wall
time is measured only in JS with `performance.now()`.

### 5.3 Hypervisor state machine

```text
cold → booting → verifying → ready → running → done
                         ↘ error
```

Boot checks, in order:

1. fetch and parse `web/manifest.json`
2. instantiate `web/ldlt_gpu_web.wasm`
3. cross-check `gpu_abi_version` and required exports
4. run the reference frame; compare hash to the manifest
5. validate the manifest `capabilities` contract against declared tests and
   this panel build's handlers
6. enable the panel

## 6. V1 scope

Real in the first iteration:

- static page, committed wasm, committed manifest, no build at request time
- boot sequence and health checks
- Device screen with status, build, ABI, limits, source links
- **3D Workloads**: four deterministic 50-frame spins (gem, NPU board,
  Human-in-the-Loop, Digital Buddha) on a transparent `(0,0,0,0)` background,
  with a checkerboard viewer matte, model selector, per-model 50/50
  verification, playback, scrubber and golden toggle
- **Reference frame** test: 128×128, FNV-1a 64 hash `0x09bf7db223e17525`
- **Checkers parity** test: 1280×720, three pinned SHA-256 frame hashes
- **Profile v0.1** test: one fixed-workload selector for Graphics, GLSL and two
  compute workloads; exact SHA-256, dimensions, host time and simulated counters
- Instruments: coverage, traffic, velocity, parity, driven by real counters
- Configuration: preview scale, show/hide instruments, repeat-run
- Quickstart tab embedding the 4-page PDF
- About/provenance: UI, hypervisor, ABI, renderer commit, wasm SHA-256,
  rustc/cargo/wasm-opt, source links

Not in V1: a general compute/GLSL API, shader editor, multi-build selector,
native/remote transport or dark mode. Snapshot/restore was also out of V1; V2
M1 ships the Checkers session drill described in §3.4.

V2 M1 (implemented): `capabilities.snapshot = true`, six additive exports,
the Snapshot Tests card, and `?demo=snapshot`. Sprint 7B (implemented):
`capabilities.profile = true`, two additive exports, the Profile v0.1 card and
`?demo=profile`. Neither changes the panel version or ABI number.

## 7. Quickstart PDF

A committed **4-page PDF** at `web/quickstart.pdf`, embedded in the page and
linked for download.

| Page | Content |
|---|---|
| 1 | Cover: Lodolite GPU, URL, one-paragraph what it is, build/version |
| 2 | Boot and Device panel screenshot; health/version/provenance explained |
| 3 | 3D Workloads + tests screenshot; four-model contact sheet; how to read overdraw/traffic/velocity/parity |
| 4 | Configuration, About, source links, troubleshooting, next steps |

Constraints:

- exactly 4 pages, verified with `pdfinfo`
- screenshots captured from the actual local demo (desktop + mobile crop)
- printable at Letter/A4 with readable 10–12 pt body
- no external fonts or assets
- the page embeds it via an iframe with a direct download link

Generation is a committed script (`web/quickstart.sh` or equivalent) using
headless Chrome; the PDF is committed so Pages needs no build.

The PDF and screenshots were regenerated on 2026-12-09 for the Tests workbench
UX pass (`c0f584e`, `38cde9e`), on 2026-12-11 for the Snapshot tab and Sprint 5
failure-evidence wording, and on 2026-12-12 for the fifth Profile v0.1 tab. Captures and crop boxes are measured
from the live DOM at capture time, so the guide shows the current layout;
regenerate it again through the same workflow after any material UI change.

## 8. Static hosting

There is no GitHub Pages workflow, `CNAME` or custom domain in this repository.
The panel is a static artifact.

- Commit `index.html`, `web/panel.css`, `web/panel.js`, `web/manifest.json`,
  `web/ldlt_gpu_web.wasm`, `web/quickstart.pdf`, screenshots.
- Verify locally with `python3 -m http.server` and open `http://localhost:8000/`.
- Copy the same files to any static host if needed; verify the manifest, wasm
  sha and PDF after copying.

## 9. Acceptance

- Page loads white, runs the four boot checks, and reaches the Device panel.
- `gpu_run_reference()` reports `0x09bf7db223e17525`.
- Checkers frames report the three pinned fixture hashes.
- The Profile v0.1 card runs all four fixed workloads, matches each pinned
  SHA-256, reports dimensions and host time, and resets on workload switch.
- The Snapshot & resume card stores at tick 20, reports tick-40 hash A and hash
  B both equal to the pinned continuation, and survives a second drill and
  absent/header-corrupt/payload-corrupt restore failures without moving the
  live frame, hash or session tick.
- 3D Workloads verifies all 50 frames for each of the four models and reports
  50/50 per model; background alpha is 0, model alpha is 255, and the
  checkerboard is a viewer aid.
- Instruments update from real counters; virtual cycles and host wall time are
  visually separate.
- The Quickstart tab embeds a 4-page PDF; the download link works.
- Mobile 390 px and desktop layouts both boot and run a test.
- No console errors; no external network requests.
- `web/build.sh --check` (or the documented build equivalent) reproduces the
  committed wasm and manifest.
- Served locally from the checkout root; no custom domain is claimed.

## 10. Work split

| Owner | Paths | Deliverable |
|---|---|---|
| **Wasm bridge** | `crates/ldlt-gpu-web/**`, `web/build.sh`, `web/manifest.json`, `web/ldlt_gpu_web.wasm` | exports, reference + Checkers render, hashes, stats, native smoke test |
| **Frontend** | `index.html`, `web/panel.css`, `web/panel.js` | boot, device panel, test cards, instruments, Quickstart tab, About |
| **PDF/docs** | `web/quickstart.pdf`, `web/quickstart.html`, `web/screenshots/**`, `web/quickstart.sh` | 4-page guide with screenshots |
| **Review** | read-only | boot, tests, hashes, mobile/desktop screenshots, PDF page count, static-host boot |

Frontend may start against the manifest/ABI contract before the wasm lands; it
must not invent alternate exports. The PDF owner starts after the panel boots
locally.

## 11. Later phases

- **V2:** the remaining exposure work beyond the fixed Profile v0.1 card,
  feature flags and diagnostics sheet. Snapshot/restore landed in M1; Sprint 7B
  exposes the fixed profile without a general GL API or shader editor.
- **V3:** manifest-driven build selector and transport abstraction
  (`wasm` / native appliance / remote), cross-build parity.
