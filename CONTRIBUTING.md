# Contributing to T-50 Control

Bug reports, hardware test results and pull requests are welcome. For anything
bigger than a small fix, open an issue first so we can agree on the approach.

## Build and test

You need Rust (stable, MSVC toolchain) and the Visual Studio Build Tools with
"Desktop development with C++".

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo run -p t50-control -- --demo        # UI without a mouse
```

On Linux the UI runs in demo mode only (the HID transport is Windows-only), and
`cargo clippy -p t50-control --all-targets --features check-win -- -D warnings`
type-checks the Win32 code. CI runs clippy and the tests on Windows for every
pull request.

## Ground rules

- **Never write firmware, and never write the memory header** (`0x00–0x07`,
  which holds the mouse's USB IDs). T-50 Control must not be able to brick a
  mouse.
- **Writes stay inside `mem::WRITABLE`.** Widening it needs a hardware dump
  that shows what the new range holds, written up in `docs/protocol-t50.md`.
- **Back up before writing and read back after.** Every write path goes
  through `Mouse::write_settings` (or does the same).
- **Live lighting stays live.** Effects and the Live lab use the RAM-only
  commands and never commit to flash.
- **Protocol facts come from the official driver or from a hardware dump**,
  written up in prose in `docs/protocol-t50.md` with the function address or
  the dump they come from. Don't copy decompiled code.
- `crates/t50-proto` stays pure (no I/O). Every new frame builder or memory
  field gets a golden test.
- UI colours come from `theme::pal()` only, so every theme keeps readable text
  (the theme tests check WCAG contrast).
- Keep changes focused; avoid unrelated refactors in the same pull request.

## Hardware testing

The most useful things to share are `t50-cli dump --all` output (read only,
saves a `.mem` file) and the log, together with the mouse's USB ID and what
you changed in the official software before the dump.
