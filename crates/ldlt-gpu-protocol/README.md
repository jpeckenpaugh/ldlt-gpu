# ldlt-gpu-protocol

The frozen command stream for the **arm-rs GPU appliance** (`SYS_GPU_SUBMIT`,
syscall 400).

This crate is the single source of truth for the syscall number, ABI caps,
command opcodes, the fixed-capacity guest writer, and the host pull parser. It
is `#![no_std]`, uses no allocator, has no external dependencies, and forbids
unsafe code, so the freestanding guest and the host device share one
implementation.

## Install

```toml
[dependencies]
ldlt-gpu-protocol = "0.1"
```

The library name is `ldlt_gpu_protocol`.

## Quick start

Build a frame on the guest:

```rust
use ldlt_gpu_protocol::{write_reference_scene, Writer, MAX_CMD_BYTES};

let mut writer = Writer::<{ MAX_CMD_BYTES }>::new();
writer.clear([8, 10, 18, 255]).unwrap();
writer.rect(0, 0, 128, 16, [24, 120, 128, 255]).unwrap();
writer.present().unwrap();

assert_eq!(writer.len(), 20 + 36 + 4);
```

Decode it on the host:

```rust
use ldlt_gpu_protocol::{Command, Parser};

let mut parser = Parser::new(writer.as_bytes()).unwrap();
while let Some(command) = parser.next_command().unwrap() {
    match command {
        Command::Clear { color } => { let _ = color; }
        Command::Present => break,
        _ => {}
    }
}
parser.finish().unwrap();
```

The frozen 128×128 demo scene is available byte-for-byte through
`write_reference_scene`, so the guest demo and host self-test cannot drift.

## ABI

- All command words are little-endian `u32`.
- One submit is one frame: zero or more draw commands followed by exactly one
  `PRESENT`, which must be the final word.
- `CLEAR` = 5 words, `RECT`/`ALPHA_RECT`/`SPRITE` = 9 words, `PRESENT` = 1
  word.
- Command streams are `4..=16 KiB`; dimensions are `1..=256`; framebuffers
  are RGBA8.

`validate_request` checks the six-argument syscall shape in the frozen order:
caps, length shape, dimensions, framebuffer length. Guest pointer ranges are
the host's responsibility.

## Testing

```sh
cargo test
cargo test --release
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo build --target wasm32-unknown-unknown
RUSTDOCFLAGS='-D warnings' cargo doc --no-deps
```

13 unit tests cover writer round-trips, cap boundaries, every parser error,
and capacity exhaustion without panicking.

## Lineage

Extracted from the `gpu-protocol` crate in
[`jpeckenpaugh/arm-rs-livive-net`](https://github.com/jpeckenpaugh/arm-rs-livive-net).
The public API and wire format are unchanged.

## License

MIT — see [LICENSE](LICENSE).
