# Web panel build notes

Static, device-first ldlt-gpu control panel. There is no request-time build,
no npm dependency and no wasm-bindgen. The committed wasm and manifest are the
artifact. Serve the checkout root with any static server.

## Files

```text
index.html                 page shell: boot, Device, Tests, Quickstart, About
web/panel.css              panel styles, checkerboard preview
web/panel.js               hypervisor: manifest/ABI boot, tests, playback, gauges
web/manifest.json          build facts, capabilities, tests, model sequence pins
web/ldlt_gpu_web.wasm  committed raw wasm
crates/ldlt-gpu-web/       Rust cdylib bridge and Node smoke
web/build.sh               build wasm, wasm-opt, update manifest build object
crates/ldlt-gpu-web/smoke.mjs  Node ABI/hash/alpha/200-frame smoke
web/quickstart.html        print template with {{...}} placeholders
web/quickstart.sh          screenshots + contact sheet + 4-page PDF
web/quickstart.pdf         committed guide
web/screenshots/           guide captures/crops
```

## Build and verify

```sh
sh web/build.sh                 # build wasm, wasm-opt -Oz, update manifest build
node crates/ldlt-gpu-web/smoke.mjs         # 6,023 assertions, spins, profile + snapshot integrity
sh web/build.sh --check         # rebuild and fail unless wasm is byte-identical
sh web/quickstart.sh            # regenerate screenshots + 4-page PDF
python3 -m http.server 8000     # local: http://localhost:8000/
```

Local UX/behaviour checks live in `tools/ux-verify/`. They boot the committed
panel in headless Chrome and assert navigation, model runs, evidence, recovery,
focus and three viewports:

```sh
sh tools/ux-verify/run.sh       # 197 assertions; OUT=... keeps captures
```

They are a local tool, not part of the CI static gate. See
`tools/ux-verify/README.md` for requirements and overrides.

Requirements: Rust `wasm32-unknown-unknown`, `wasm-opt`, Python 3 + Pillow,
Node 22+ (the quickstart screenshot wait uses built-in WebSocket/CDP), Chrome at
the documented macOS path for `quickstart.sh`. `tools/ux-verify/run.sh` needs
Node 22+, `python3`, `curl` and a Chrome/Chromium binary.

## Manifest and ABI

`web/manifest.json` is the contract. The panel refuses to boot if the schema,
ABI or reference hash does not match. Current committed build:
`wasm-20261212-041405`, 413,347 bytes, sha256
`24ff34a36ca3ab2ba94cb4237aa704b1245b2de4b87329c41dda37e600020e06`.
Current shape:

- `schema: lodolite.gpu.harness/1`
- `abi: { version: 1, transport: wasm }`
- `build`: generated id, wasm sha256, built-at, rustc/cargo/wasm-opt
- `capabilities`: `reference`, `checkers`, `modelSpin`, `gemSpin`, `profile`
  and `snapshot` are `true`; `compute` and `glsl` are `false` (the Profile
  v0.1 card is the fixed exposure)
- `tests`: `model-spin` first, then reference, checkers, profile-v01 and
  snapshot. `model-spin.models[]` carries the four fixture paths, `framesDir`
  and `expectedSequence`; `profile-v01.workloads[]` pins the four fixed
  workload hashes; the snapshot test pins the tick-40 continuation hash.

The wasm exports:

```text
gpu_abi_version, gpu_health, gpu_last_error, gpu_reset
gpu_run_reference, gpu_run_checkers, gpu_run_gem (alias), gpu_run_spin(model, frame)
gpu_profile_workloads, gpu_run_profile(workload)
gpu_checkers_session_begin, gpu_checkers_session_step
gpu_snapshot_store, gpu_snapshot_restore, gpu_snapshot_tick, gpu_snapshot_len
gpu_gem_frames, gpu_spin_models, gpu_spin_frames
gpu_frame_ptr/len/width/height, gpu_hash_ptr/len, gpu_stats_ptr/len
```

Stats is `f64[8]`: draws, instances, vertices, fragments, texture_samples,
bytes_written, simulated_cycles, parity. Profile compute maps the same slots to
dispatches, workgroups, invocations, SSBO reads, SSBO writes, bytes written,
cycles and parity. Spin and profile hashes are SHA-256 over raw RGBA.

## Profile v0.1

The fifth Tests card exposes one fixed-workload selector:

| Index | Workload | Frame | SHA-256 |
|---:|---|---|---|
| 0 | Graphics | 320×320 | `d0ced4cbe71be9ac94c0a04e8257a2eb817bd00528d450c0584e5dde7e0035f7` |
| 1 | GLSL | 256×256 | `f41d259598496738f4352b8aafab1108b98dc2e1056fd66791138a4402a50d01` |
| 2 | Compute · Sobel | 128×128 | `7729ac9181f8987d3f298cc1ea67987f30927eb48fee9e09f597b6007ca259be` |
| 3 | Compute · TileDiff | 128×128 | `eba3927f651b0fee61f19a013d88194488680692208b990309482ca486b84729` |

The bridge adds `gpu_profile_workloads()` and `gpu_run_profile(workload)` and
reuses the existing frame/hash/stats pointers. The workloads call the shared
`crates/ldlt-gpu-profile` crate, so native evidence and wasm cannot drift. Compute is
deterministic wasm CPU compute; it does not claim WebGPU or hardware execution.
Selecting a workload clears the prior badge, evidence and counters.

## Snapshot & resume

The final Tests card runs the Checkers session drill:

```text
Begin → step to tick 20 → Store → step to tick 40 (hash A)
      → Restore → step to tick 40 (hash B)
```

A and B must both match the pinned tick-40 hash
`0ae34bf74b49ec117c6b40c698e6dc686889c3e3ab17516b92001d60950667a3`.
`?demo=snapshot` opens Tests and runs it. The live session is bounded to
0→20→40; a further step returns `-3` and does not wrap.

`gpu_snapshot_store()` keeps the `LGLE` format-version-2 bytes, saved tick,
length and a SHA-256 digest over the complete byte stream in bridge statics.
`gpu_snapshot_restore()` checks magic and the version-2 header, recomputes and
compares the digest, then lets `Context::restore` validate structure before
replacing live state. Version-1 streams are rejected with `SnapshotVersion`;
only same-build snapshots are supported. Absent, header-corrupt or
payload-corrupt snapshots return nonzero and leave the live frame, hash,
session tick and stored slot untouched.

```sh
node crates/ldlt-gpu-web/smoke.mjs   # includes header/payload corruption and a second drill
```

The smoke gate locates the live slot in exported wasm memory, corrupts the
header and a byte at slot offset +2,000,000, then repairs both. It also checks
that a fresh store from the restored tick-20 context is byte-identical.

## 3D Workloads

Four compact `LGSP` assets are embedded in the wasm registry:

| Index | Model | Goldens |
|---:|---|---|
| 0 | Lodolite gem | `fixtures/gem-spin/frames/` |
| 1 | NPU board | `fixtures/npu-spin/frames/` |
| 2 | Human-in-the-Loop | `fixtures/human-spin/frames/` |
| 3 | Digital Buddha | `fixtures/buddha-spin/frames/` |

The spins render on a transparent `(0,0,0,0)` background; model pixels are alpha
255. The panel shows a checkerboard behind the canvas/golden image as a viewer
aid. Reference and Checkers remain opaque.

The native golden master is `crates/ldlt-gles/examples/model_spin.rs`, driven by
`tools/model_spin_frames.py`:

```sh
python3 tools/model_spin_frames.py --fixture fixtures/gem-spin --check
python3 tools/model_spin_frames.py --fixture fixtures/gem-spin --render --determinism
```

Camera/projection and the 50 cos/sin pairs are pinned as exact f32 bit patterns
in `crates/ldlt-gpu-web/src/lib.rs` to reproduce native hashes without trig in `no_std`.
Hash parity is the guard; the independent CPU rasterizer oracle is
`tools/spin-oracle`, which reproduces all four fixtures and 200/200 pinned frame
hashes without linking `crates/ldlt-gles`.

## Adding or changing a model

1. Produce `fixtures/<id>-spin/<id>_spin.bin` + JSON + preview with a
   `tools/<id>_spin_prepare.py`, following the LGSP layout and camera contract.
2. Generate 50 PNG goldens with `tools/model_spin_frames.py --render
   --determinism`; update `frames[]` and `sequence_rgba_sha256`.
3. Add the bin to the wasm registry, camera constants and model index.
4. Add the model to `web/manifest.json` `model-spin.models[]` with `fixture`,
   `framesDir` and `expectedSequence`.
5. Extend `smoke.mjs` to all 50 frames, rebuild, and verify the panel.
6. Run `sh web/quickstart.sh` once; do not update the PDF per small iteration.

## Static hosting

This repository does not include a Pages workflow, a `CNAME`, or a custom
domain. Host the checkout root (or copy `index.html` + `web/` + `fixtures/`) on
any static server and open the panel. Verify the committed manifest, wasm sha
and PDF after copying the artifact.

## Caveats

- Committed wasm is the source of truth; `build.sh --check` guards drift.
- Pinned f32 tables are a maintenance cost; verify hash parity when changing
  camera math.
- Transparent alpha is binary (0/255); edges are hard (no MSAA).
- `preview.png` files are dark inspection aids and are not golden frames.
- `web/quickstart.html` is a template; unresolved `{{...}}` placeholders mean
  you need to run `web/quickstart.sh`.
- Panel version stays `0.1.1`; no agent version bumps. Build ids change per
  deploy, releases are human-owned.
