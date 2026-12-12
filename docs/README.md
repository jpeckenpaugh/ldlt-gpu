# Documentation index

Start here when you boot into the `ldlt-gpu` monorepo. The workspace is the
canonical GPU source of truth:

- the reusable crates under `crates/` (`ldlt-gpu-protocol`, `ldlt-gles`,
  `ldlt-gpu-device`, internal `ldlt-gpu-profile`, wasm `ldlt-gpu-web`), and
- the deterministic GPU control panel and committed wasm under `web/`.

The NPU simulator and its submodules are not part of this repository.

## Read first

| Document | Why |
|---|---|
| [`../README.md`](../README.md) | Workspace layout, package names, build and verification commands. |
| [`../AGENTS.md`](../AGENTS.md) | Working protocol, handoff fields and the versioning convention (build metadata is not a release version). |
| [`../PUBLISHING.md`](../PUBLISHING.md) | Crate publication contract and standalone packaging rules. |
| [`gles-profile.md`](gles-profile.md) | GLES capability profile: M0 pipeline, M1/M1b measurement, M2 compute, M3 debug, M4 GLSL. |
| [`lodolite-gpu-profile-v0.1-sow.md`](lodolite-gpu-profile-v0.1-sow.md) | Profile v0.1 statement of work: graphics, shaders, compute and panel exposure. |
| [`gles-glsl.md`](gles-glsl.md) | Restricted GLSL ES 3.00 grammar, IR, stage interface and limitations. |
| [`gles-es32-matrix.md`](gles-es32-matrix.md) | ES 3.2 core capability gap matrix. Source paths in the table describe the historical `poc/gles` layout; the implementation now lives in `crates/ldlt-gles`. |
| [`gles-m1-m3-plan.md`](gles-m1-m3-plan.md) | Historical M1–M3 dispatch plan; not an acceptance record. |
| [`WEB_PANEL.md`](WEB_PANEL.md) | Device-first web panel UX, manifest/ABI contract, V1 scope and acceptance. |
| [`MODEL_SPIN.md`](MODEL_SPIN.md) | 3D model-spin initiative: ablation, golden frames, transparent alpha and the four-model wave. |
| [`COMPONENT_NAMES.md`](COMPONENT_NAMES.md) | Component vocabulary: control panel, JavaScript host, wasm GPU and the manifest boundary. |
| [`../web/README.md`](../web/README.md) | Web build, ABI, smoke test, goldens, PDF and static-host notes. |

## Current state

- **GLES M0–M4** is accepted in `crates/ldlt-gles`: `no_std` + `alloc`,
  `#![forbid(unsafe_code)]`, no external production dependencies.
- **Panel 0.1.1** is the static harness in `web/`; manifest schema
  `lodolite.gpu.harness/1`, ABI `1`.
- **Wasm bridge** `crates/ldlt-gpu-web` builds `web/ldlt_gpu_web.wasm`.
  Current build `wasm-20261212-041405`, 413,347 bytes, sha256
  `24ff34a36ca3ab2ba94cb4237aa704b1245b2de4b87329c41dda37e600020e06`;
  `sh web/build.sh --check` reproduces it byte-for-byte.
- **3D Workloads** leads Tests: four 50-frame spins with transparent
  `(0,0,0,0)` background, checkerboard viewer matte and per-model 50/50
  verification.
- **Reference frame** (FNV-1a 64 `0x09bf7db223e17525`) and **Checkers parity**
  remain opaque baseline checks below the 3D card.
- **Profile v0.1** is the fifth Tests card: Graphics (320×320), GLSL (256×256),
  Compute · Sobel (128×128) and Compute · TileDiff (128×128), each compared
  with its pinned SHA-256. Compute is labelled WASM CPU compute, not WebGPU.
- **Snapshot & resume** is the final Tests card; both continuations are pinned
  to `0ae34bf7…67a3`.

## Commands

```sh
# Rust workspace
cargo test --workspace --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo run --release -p ldlt-gles --example checkers_parity

# Native golden checks (gem, npu, human, buddha)
python3 tools/model_spin_frames.py --fixture fixtures/gem-spin --check
python3 tools/model_spin_frames.py --fixture fixtures/npu-spin --check
python3 tools/model_spin_frames.py --fixture fixtures/human-spin --check
python3 tools/model_spin_frames.py --fixture fixtures/buddha-spin --check

# Independent CPU oracle for the 3D goldens (standalone crate, no deps)
tools/spin-oracle/run.sh --model all --frame all --check \
  --report /tmp/spin-oracle-report.json

# Web build, smoke and PDF
sh web/build.sh
node crates/ldlt-gpu-web/smoke.mjs  # 6,023 assertions, 4 x 50 spins, profile and snapshot
sh web/build.sh --check
sh web/quickstart.sh                # regenerates screenshots + 4-page PDF

# Local panel UX/behaviour checks (headless Chrome, not CI)
sh tools/ux-verify/run.sh           # 197 assertions; OUT=... keeps captures

# Local panel
python3 -m http.server 8000
# http://localhost:8000/?demo=model-spin
```

The panel is a static artifact. There is no deployment workflow and no custom
domain in this repository; host the checkout root or `web/` with any static
server.

## Evidence map

- `reports/gles-m1.json`, `reports/gles-m1b.json` — 2D measurement/admission.
- `tools/spin-oracle/` — independent CPU rasterizer oracle; reproduces all four
  fixtures and 200/200 pinned frame hashes (see its `README.md`).
- `reports/{gem,npu,human,buddha}-spin.json` — 3D frame/hash evidence.
- `fixtures/{gem,npu,human,buddha}-spin/` — compact LGSP assets, JSON hashes,
  50 PNG goldens, preview and README.
- `web/manifest.json` — build, capabilities, tests and model sequence pins.
- `crates/ldlt-gles/tests/` — M0 through GLSL and the 3D smoke/gem regressions.
- `crates/ldlt-gpu-web/smoke.mjs` — wasm ABI, hashes, alpha, 200-frame spin
  gate and the snapshot store/restore drill.
- `tools/ux-verify/` — local headless-Chrome UX/behaviour checks; not a CI gate.
- `reports/ux-2026-12-09/` — the 2026-12-09 UX pass captures and `results.json`.

## Conventions and guardrails

- **No agent version bumps.** Panel version is `0.1.1`; release/version changes
  are a human release-owner decision. Build ids and wasm hashes change every
  build. See the versioning convention in [`AGENTS.md`](../AGENTS.md).
- **Build metadata ≠ release version.** The manifest build object is generated
  by `web/build.sh`.
- **Golden master vs oracle.** Native frames are the golden master for
  native/wasm parity. `tools/spin-oracle` is the independent CPU rasterizer
  oracle and reproduces the pinned hashes without linking `ldlt-gles`.
- **Source GLBs are external.** The 3D source models live outside the
  repository. Only the compact LGSP assets and their source hashes belong here.
- **Transparent alpha is binary.** Background `(0,0,0,0)`, model pixels alpha
  255; no antialiasing. The checkerboard is a viewer aid.
- **Pinned tables.** The wasm camera/projection and 50 cos/sin pairs are pinned
  as exact f32 bit patterns to reproduce native hashes without trig in `no_std`.
  They are covered by hash parity.

## Known deferred work

- Compute and GLSL test cards are not individually exposed in the panel; the
  Profile v0.1 card is the fixed exposure.
- Diagnostics/debug-message sheet.
- Browser/full WebGPU compute path; the compute tier is native/wasm CPU only.
- Legacy `gem_spin.rs`/`tests/gem_spin.rs` overlap with the generic
  `model_spin` renderer; keep them aligned until a cleanup pass.
- Quickstart screenshots are regenerated by `web/quickstart.sh`; the device/tab
  captures change bytes incidentally even when only one section is edited.

## Narrative

Non-canonical, lossy context notes live under
[`reflections/`](reflections/README.md). They preserve method, coordination
failures and lessons that the artifacts cannot teach. They are not acceptance
evidence; read them after the canonical docs and obey their trust order.

## Historical project register

[`../PROJECT.md`](../PROJECT.md) is retained from the original GPU app
repository as a historical register. It still mentions NPU submodules and the
old `poc/` layout that this monorepo does not carry; use the README, this index
and `PUBLISHING.md` for current operations.
