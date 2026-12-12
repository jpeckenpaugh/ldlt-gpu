# ldlt-gpu-device

[![Crates.io](https://img.shields.io/crates/v/ldlt-gpu-device.svg)](https://crates.io/crates/ldlt-gpu-device)
[![Docs.rs](https://docs.rs/ldlt-gpu-device/badge.svg)](https://docs.rs/ldlt-gpu-device)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

A deterministic `no_std` + `alloc` GPU device for the **arm-rs** appliance's
`SYS_GPU_SUBMIT` (syscall 400) hypercall.

`ldlt-gpu-device` owns one [`ldlt_gles::Context`], a solid program, a textured
program, a reusable vertex buffer/VAO pair, and an 8×8 built-in gem texture. It
decodes the frozen [`ldlt_gpu_protocol`] command stream, validates the entire
frame before touching the renderer, draws through the general pipeline, and
reads back the full RGBA8 framebuffer. The same byte stream always produces the
same framebuffer, so callers can pin an FNV-1a hash.

The crate is `#![no_std]`, requires `alloc`, and `#![forbid(unsafe_code)]`, so
the deferred wasm host can reuse it unchanged.

## Install

```toml
[dependencies]
ldlt-gpu-device = "0.1"
```

The library name is `ldlt_gpu_device`.

## Usage

```rust
use ldlt_gpu_device::{fnv1a64, GpuDevice};
use ldlt_gpu_protocol::{write_reference_scene, Writer};

let mut writer = Writer::<256>::new();
write_reference_scene(&mut writer).unwrap();

let mut device = GpuDevice::new(128, 128).unwrap();
let mut fb = [0u8; 128 * 128 * 4];
device.submit(writer.as_bytes(), &mut fb).unwrap();

assert_eq!(fnv1a64(&fb), 0x09bf_7db2_23e1_7525);
```

## Validation rules

A submission is rejected before any draw when:

* the request or framebuffer length does not match the device dimensions,
* the command stream is malformed or has no drawing command,
* a rectangle or sprite would extend past the framebuffer,
* a protocol cap is exceeded.

Rejections map to the frozen errno table: `EINVAL` (-22), `E2BIG` (-7), and
`EIO` (-5). A rejected frame leaves the caller's framebuffer untouched.

## Package contents

The published crate intentionally includes only the library source, manifest,
README, changelog, license, and Makefile. Tests are inline in `src/lib.rs`.

## Pre-publication packaging

`ldlt-gpu-protocol` and `ldlt-gles` are not on crates.io yet, so a plain
`cargo package` or `cargo publish --dry-run` fails while resolving them. The
manifest carries a `[patch.crates-io]` block for local development, but Cargo
ignores path patches when preparing a package for upload.

For a verified package and publish dry-run before the dependencies are public,
build a small local registry from the sibling checkouts:

```sh
# Package both dependencies, then lay out <registry>/{index,*.crate}.
# The crate names both start with "ld", so index entries live under
# <registry>/index/ld/lt/.
cargo package --manifest-path ../ldlt-gpu-protocol/Cargo.toml --no-verify
cargo package --manifest-path ../ldlt-gles/Cargo.toml --no-verify
```

Place the resulting `.crate` files at the registry root, add a
`<registry>/index/config.json` and one index entry per crate (checksum from
sha256 of the `.crate`), then run:

```sh
make dry-run LOCAL_REGISTRY=/path/to/registry
```

`make dry-run` uses source replacement to resolve the dependencies locally and
`--registry crates-io` so the publish target stays crates.io. The tarball is
fully verified. The patch block can be deleted after both dependencies are
published.

## License

MIT. See [LICENSE](LICENSE).
