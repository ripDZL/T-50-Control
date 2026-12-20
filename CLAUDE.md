# T-50 Control — agent rules

- Read `docs/AI_CONTEXT.md`, `docs/TODO.md`, `docs/SESSION_SUMMARY.md` first.
- Protocol facts come from the official driver only (`docs/protocol-t50.md`); cite function addresses. Never commit decompiled vendor code.
- `t50-proto` stays pure (no I/O). Golden test for every new frame builder / image field.
- Never widen `mem::WRITABLE` or write the header without a hardware-verified dump.
- Verify: `cargo test --workspace`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo clippy -p t50-control --features check-win -- -D warnings`.
