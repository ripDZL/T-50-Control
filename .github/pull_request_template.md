## What this changes

<!-- One or two sentences. Link the issue if there is one. -->

## Checklist

- [ ] `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` pass
- [ ] Tested on a real T-50 (say which USB ID), or explained why not
- [ ] No firmware writes, no header writes, `mem::WRITABLE` not widened without a hardware dump
- [ ] New protocol facts are written up in `docs/protocol-t50.md`; no official driver code copied
- [ ] Screenshots attached for UI changes
