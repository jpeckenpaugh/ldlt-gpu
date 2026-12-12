# ux-verify

Local browser-level verification for the static Lodolite GPU panel. It boots the
committed panel in headless Chrome over the DevTools Protocol and asserts the
observable UX and behaviour: landing screens, deep links, the four 3D models,
Reference/Checkers/Profile v0.1/Snapshot results, evidence disclosure, Quickstart and About,
capability-gated failure modes, recovery screens, focus/keyboard behaviour,
touch targets, reduced motion, three viewports and horizontal overflow.

**This is a local tool, not a CI gate.** CI (`.github/workflows/web-panel.yml`)
stays the static gate: JavaScript syntax, manifest/panel consistency, wasm smoke
and PDF page count. This harness needs a real browser and an HTTP server, so run
it manually before a panel or UX change.

## Requirements

- Node 22+ (built-in `WebSocket`; the harness has no npm dependencies)
- Chrome or Chromium (headless `--headless=new`)
- `python3` (serves the repo root over HTTP)
- `curl` (readiness checks)

## Usage

From anywhere:

```sh
sh tools/ux-verify/run.sh
```

Defaults: repo root derived from the script location, an ephemeral free HTTP
port, a temp directory for screenshots/results, a temp Chrome profile, and the
first Chrome/Chromium found at the usual macOS/Linux paths.

Common overrides:

```sh
# Keep the captures somewhere specific
OUT=/tmp/ux-shots sh tools/ux-verify/run.sh

# Pin the port or browser
PORT=8123 CHROME="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" \
  sh tools/ux-verify/run.sh

# Point at a different checkout
ROOT=/path/to/lodolite sh tools/ux-verify/run.sh
```

The run exits `0` only when every assertion passes. Failures print a `FAIL:`
line with the assertion and a JSON snapshot of the observed state, then a final
summary such as:

```text
FAIL: 48 passed, 1 failed, 49 assertions
```

A passing run ends with `PASS: 197 passed, 0 failed, 197 assertions`. Screenshots
and `results.json` are written to `OUT`; the server, Chrome and temporary profile
are always torn down on exit.

If you need to run the driver directly, supply the same environment it expects
from the script:

```sh
CDP_PORT=9222 BASE=http://127.0.0.1:8123 OUT=/tmp/shots node tools/ux-verify/drive.mjs
```

## What it covers

- Boot at `390×844`, `834×1194` and `1194×834`, with no horizontal overflow,
  no console errors and no external network requests.
- Device/Tests/Quickstart/About navigation, deep links and aliases
  (`?demo=gem`, `?demo=gem-spin`, `?demo=model-spin&model=npu`,
  `?demo=reference`, `?demo=checkers`).
- Five workload tabs; four 50/50 model runs (gem, NPU, Human-in-the-Loop, Digital Buddha), playback,
  golden-frame toggle, frame persistence and model-switch resets.
- Reference and Checkers results, closed-then-opened evidence disclosures,
  provenance text and full hash counts.
- Profile v0.1: the fixed-workload selector, Graphics and Compute · Sobel
  hashes, dimensions, host time and counters, `WASM CPU compute` labelling,
  arrow-key selection, workload-switch reset with no inherited PASS, and 390 px
  wrapping.
- Snapshot & resume: the drill card, `?demo=snapshot`, tick and both
  continuation hashes, evidence timeline and byte length, a two-row five-tab
  phone layout, 390 px hash wrapping, and a mismatched-manifest failure display.
- Fixture and run failure recovery: a fixture whose sequence pin disagrees with
  the manifest shows an ERROR badge, populated code/expected/observed evidence,
  no stale "No run yet" body and a retry action; a snapshot mismatch offers the
  same retry from its evidence.
- Run all from Device, disable-while-running, keyboard tab order and visible
  focus, reduced-motion media emulation and coarse-pointer touch target sizes.
- Quickstart info dialog: open/close/Escape/outside-click/navigation/keyboard
  focus return; embedded PDF and download state.
- Capability negative boots by intercepting `web/manifest.json`: declared test
  with capability `false` (`CAPABILITY_MISMATCH`), non-boolean flag
  (`CAPABILITY_INVALID`) and unsupported `compute`/`glsl`
  (`CAPABILITY_UNSUPPORTED`), plus unchanged-manifest boot afterwards.
- Blocked `manifest.json` and blocked wasm recovery screens.

## What it does not cover

- A real frame-hash mismatch against tampered golden PNGs: fixtures are
  protected and under version control. The harness simulates a fixture-pin
  mismatch by intercepting the fixture JSON, not by editing goldens. The
  Profile v0.1 hash path is asserted against the committed wasm; a tampered
  profile frame is covered by the wasm smoke repeat-run gate.
- 390 px Quickstart guide captures (the committed PDF is regenerated separately
  by `web/quickstart.sh`).
- Byte-identical wasm rebuilds (`sh web/build.sh --check` is the local check) or
  the 6,023-assertion wasm smoke (`node web/wasm/smoke.mjs`).
- Safari, Firefox, WebGPU, or any remote/live deployment. It only exercises the
  local checkout.

Goldens, fixtures, panel code, manifest, wasm, Quickstart assets, version and ABI
are read-only inputs. The tool only writes into `OUT` (and its own temp dirs).
