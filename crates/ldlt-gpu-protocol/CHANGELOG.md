# Changelog

## 0.1.0 — 2026-12-11

- Extracted the frozen syscall-400 GPU command protocol from
  `arm-rs-livive-net/rust/gpu-protocol` as a standalone crate.
- Preserved the ABI caps, errnos, opcodes, fixed-capacity `Writer`, pull
  `Parser`, and the 13 unit tests.
- Added standalone packaging, CI, and documentation.
