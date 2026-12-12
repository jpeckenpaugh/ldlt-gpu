# GPU publication contract

Status: **published 2026-12-12**. The `ldlt-gpu` monorepo is the canonical
source of truth for the app and reusable crates.

## Policy

- The `ldlt-gpu` monorepo is the canonical source of truth for the app and the
  reusable crates. The temporary `ldlt-gpu-protocol`, `ldlt-gles`, and
  `ldlt-gpu-device` repos are archived.
- The three reusable crates are published at `0.1.0`.
- Release tags and GitHub releases describe this monorepo release.
- Preserve deterministic behavior and the pinned native GPU frame hash
  `0x09bf7db223e17525`.

## Crate boundaries

```text
crates/ldlt-gpu-protocol   frozen syscall-400 command stream (no_std, zero deps)
crates/ldlt-gles           software GLES-style capability profile (no_std + alloc)
crates/ldlt-gpu-device     deterministic GPU device over protocol + GLES
crates/ldlt-gpu-profile    internal named Profile v0.1 workloads (publish = false)
crates/ldlt-gpu-web        wasm bridge / cdylib (publish = false)
```

The three published crates use `ldlt-*` package names and `ldlt_*` library
names, and resolve sibling crates through workspace path dependencies that also
carry the `0.1.0` version requirement.

## Versions

- First release: `0.1.0` for each crate.
- Semver `0.1.x` may still move; the accepted M0–M4 behavior must not change
  without an explicit API decision.
- The demo/panel release version is separate and human-owned. Current panel
  version is `0.1.1`.

## Package rules

Each published crate must:

- build and test from a clean packaged tarball
- have README, LICENSE, CHANGELOG, repository, docs.rs metadata, keywords,
  categories, and an explicit include list
- pass `cargo fmt --check`
- pass `cargo clippy --all-targets -- -D warnings`
- pass `cargo test`
- pass `RUSTDOCFLAGS='-D warnings' cargo doc --no-deps`
- pass `cargo package`
- pass `cargo publish --dry-run`
- build for `wasm32-unknown-unknown` where the crate is wasm-compatible

## Commands

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked --offline
cargo package -p ldlt-gpu-protocol
cargo package -p ldlt-gles
cargo test -p ldlt-gpu-device
```

## Published crates

```text
ldlt-gpu-protocol 0.1.0  https://crates.io/crates/ldlt-gpu-protocol
ldlt-gles         0.1.0  https://crates.io/crates/ldlt-gles
ldlt-gpu-device   0.1.0  https://crates.io/crates/ldlt-gpu-device
```

`ldlt-gpu-device` is published after its two dependencies. The local-registry
bootstrap in `crates/ldlt-gpu-device/Makefile` remains useful for offline
development but is no longer required for normal package verification.

## Deferred

- GitHub Pages/custom-domain deployment (not part of this repository)
- B28d browser appliance
- compute/GLSL panel cards beyond the fixed Profile v0.1 exposure
