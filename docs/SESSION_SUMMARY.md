# SESSION_SUMMARY

## State (2026-12-20, v0.7.0, first public release)
- Objective: Rust replacement for the official T-50 driver, Kraken Control style.
- Done: protocol RE (docs/protocol-t50.md), `t50-proto`, CLI, GUI (DPI, buttons both groups, lighting, effects, settings/About). Tests/clippy/check-win clean.
- Hardware read + write verified (PID 1440); per-group rebinding confirmed on hardware.
- Repo: github.com/ripDZL/T-50-Control. Release zip built by `.github/workflows/release.yml` (tag push, or Actions > Release > Run workflow with a new tag: creates it after test+build) as a draft, then publish. Site: `pages.yml` (Pages source must be "GitHub Actions"). Agent proxy refuses tag pushes and repo-settings/release API writes: tags and releases are started by the user in the browser.
- Windows builds: `t50.cmd` / `packaging\package.ps1`. Linux CI cannot cross-compile for Windows.

## Decisions
- CLI first; GUI after dump verifies image map.
- Write guard: `mem::WRITABLE` (0x08..0x50, 0xA0..0x1B8), header plausibility gate, backup + verify.

## Failed approaches
- GitHub API for Ghidra release blocked; direct release URL download works (`Ghidra_11.4_build/ghidra_11.4_PUBLIC_20250620.zip`).
- Decompiler showed arg-less calls in big functions until callee params were committed (`re/Fix.java`).

## Immediate next step
v0.6.1 packaging untested on Windows. Keyboard keys: macro area decoded (protocol "Macro area"); next = user binds key `A` + `Ctrl+C` in official software, `dump --all`, diff -> record encoding, then write support (extend WRITABLE to 0x6E-0x7A, 0x98, 0x400+, move tables). v0.6.0: user tests Effects (Rainbow first: confirms 0x14 + Light on), Live lab findings (modes 12-15, LED mask, level), Lighting direction/symmetry, Windows pointer card.
