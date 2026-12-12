# ldlt-gpu

The canonical monorepo for the **ldlt-gpu** deterministic software GPU: the
reusable `no_std` Rust crates, the wasm bridge, and the static GPU control
panel in one workspace.

The renderer is a deterministic `no_std` Rust capability profile with
`wasm32` support. The test harness uses fixed fixtures and byte-exact hashes to
verify rendering, replay and snapshot state. The project explores how reduced
dimensionality can make graphics and model workloads easier to model, inspect
and compare.

- **Panel:** [`index.html`](index.html) with committed assets under [`web/`](web/)
- **Documentation index:** [`docs/README.md`](docs/README.md)
- **Web build notes:** [`web/README.md`](web/README.md)
- **Quickstart (4-page PDF):** [`web/quickstart.pdf`](web/quickstart.pdf)
- **3D model-spin record:** [`docs/MODEL_SPIN.md`](docs/MODEL_SPIN.md)
- **Publication contract:** [`PUBLISHING.md`](PUBLISHING.md)
- **crates.io:** [`ldlt-gpu-protocol`](https://crates.io/crates/ldlt-gpu-protocol) · [`ldlt-gles`](https://crates.io/crates/ldlt-gles) · [`ldlt-gpu-device`](https://crates.io/crates/ldlt-gpu-device)

## Workspace layout

```text
crates/ldlt-gpu-protocol/  published crate: frozen syscall-400 command stream
crates/ldlt-gles/          published crate: deterministic GLES-style profile
crates/ldlt-gpu-device/    published crate: GPU device over protocol + GLES
crates/ldlt-gpu-profile/   internal: named Profile v0.1 workloads
crates/ldlt-gpu-web/       wasm bridge (cdylib) and Node smoke test
web/                       panel, manifest, committed wasm, PDF, screenshots
fixtures/                  GPU golden assets and replay fixtures
docs/                      current GPU documentation
tools/                     spin, UX and performance tooling
reports/                   GPU evidence
```

Package and library names:

| Directory | Package | Library | Version |
|---|---|---|---|
| `crates/ldlt-gpu-protocol` | `ldlt-gpu-protocol` | `ldlt_gpu_protocol` | 0.1.0 |
| `crates/ldlt-gles` | `ldlt-gles` | `ldlt_gles` | 0.1.0 |
| `crates/ldlt-gpu-device` | `ldlt-gpu-device` | `ldlt_gpu_device` | 0.1.0 |
| `crates/ldlt-gpu-profile` | `ldlt-gpu-profile` | `ldlt_gpu_profile` | 0.1.0 (unpublished) |
| `crates/ldlt-gpu-web` | `ldlt-gpu-web` | `ldlt_gpu_web` | 0.1.0 (unpublished) |

The published crates remain at `0.1.0`. The panel version is `0.1.1`.

## Build and verify

```sh
# Rust workspace
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked --offline
cargo build --workspace --locked --offline --target wasm32-unknown-unknown

# Committed wasm bridge
sh web/build.sh --check
node crates/ldlt-gpu-web/smoke.mjs

# Panel UX (headless Chrome, local tool)
sh tools/ux-verify/run.sh

# Publication gates for the standalone crates
cargo package -p ldlt-gpu-protocol
cargo package -p ldlt-gles
cargo test -p ldlt-gpu-device
```

Serve the checkout root and open `http://localhost:8000/` for the panel. The
committed wasm, manifest and PDF mean there is no request-time build and no npm
dependency.

## Current wasm build pin

- Build: `wasm-20261212-041405`
- Artifact: `web/ldlt_gpu_web.wasm`
- Size: 413,347 bytes
- SHA-256: `24ff34a36ca3ab2ba94cb4237aa704b1245b2de4b87329c41dda37e600020e06`
- Toolchain: rustc 1.99.1, cargo 1.99.1, wasm-opt 133

`sh web/build.sh --check` reproduces the artifact byte-for-byte.

## License

MIT. See [`LICENSE`](LICENSE).
