# GPU publication contract

Status: active publication contract for the public `ldlt-gpu` monorepo.
Repository pushes are complete; crates.io upload remains gated on an explicit
release-owner decision.

## Policy

- The `ldlt-gpu` monorepo is the canonical source of truth for the app and the
  reusable crates. The temporary `ldlt-gpu-protocol`, `ldlt-gles`, and
  `ldlt-gpu-device` repos are archived.
- No crates.io publication has happened. Every package gate uses
  `cargo publish --dry-run` or a local-registry dry-run.
- Actual crates.io upload, release tags, and GitHub releases require explicit
  release-owner approval.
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

## Pre-publication dependency note

`ldlt-gpu-device` depends on `ldlt-gpu-protocol` and `ldlt-gles`, neither of
which is on crates.io. A plain `cargo package`/`cargo publish --dry-run` for
the device therefore cannot resolve them yet.

`crates/ldlt-gpu-device/Makefile` documents the verified local-registry
bootstrap. Package the two dependencies, place the `.crate` files and index
entries in a local registry, then run the device `package`/`dry-run` targets
with source replacement. The registry is intentionally not committed. Once both
dependencies are public, the path dependencies still work locally and the
registry bootstrap can be removed.

## Current dry-run evidence

```text
ldlt-gpu-protocol 0.1.0  cargo publish --dry-run  PASS  (upload aborted)
ldlt-gles         0.1.0  cargo publish --dry-run  PASS  (upload aborted)
ldlt-gpu-device   0.1.0  local-registry dry-run   PASS  (upload aborted)
```

## Deferred

- actual crates.io publication
- release tags and GitHub releases
- GitHub Pages/custom-domain deployment (not part of this repository)
- B28d browser appliance
- compute/GLSL panel cards beyond the fixed Profile v0.1 exposure
