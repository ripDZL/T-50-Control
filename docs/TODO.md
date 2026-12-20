# TODO

## Next (needs hardware)
1. DONE read path, key table (7/8 = next / play-pause), write path (0x18 write + verify + restore).
2. GUI v0.4.0 first run on Windows: build, connect, Apply one change per page.
3. DONE apply is live (cursor faster right after `set --level 2 --write`).
3b. DONE v0.4.1 re-dump: memory intact. GUI Apply works (user, 2026-11-26).
3c. v0.5.0: media binding (button 7 -> Next track etc.) on hardware.
3d. DONE v0.5.1 (user: "everything looks good").
3e. v0.6.0 on hardware: Effects -> Rainbow (does the colour move?), Chase (which LEDs?), Live lab modes 12-15 + LED mask + level; Lighting direction/symmetry; Windows pointer card.
3f. DONE `dump --all` received (2026-12-08): pointers + tables decoded (protocol "Macro area"); no keyboard records on the mouse.
3h. (Rebinding per group confirmed 2026-12-20.) Still check: press the mode button under the mouse; Buttons page "active" label must follow (status byte 6 bits 2-3). If not, find the real group indicator (input report 6 code 03?).
3g. User: bind keyboard key + shortcut in official software, close it, `dump --all` -> confirms record event key encoding.
4. LED: map effect numbers 0-15 to names by trying each (mode 0 / speed 7 / brightness 0 now).

## After verification
- Tray / background mode so effects run with the window closed (Kraken agent pattern).
- Music-reactive effect (WASAPI peak meter), like the official hidden music page.
- Name hidden modes / LED mask once the lab results are in.
- Keyboard keys / shortcuts on buttons (codes 0D/0E: VK in entry [2], combos in macro data) and macros (1E/1F, 0x400+).
- Zero the key-action entry when a button leaves a payload code (match official).
- LED mode numbering -> UI names (17 UI effects vs 4-bit field); bytes 18[7], 38[2], 38[6..7] low nibbles.
- Live previews: cmd 0x13 (LED), 0x14 (DPI colour) without saving.
- On-board profiles: does each profile have its own image? (header byte 1 bits 5-6, status byte 6 bits 2-3, button codes 0x16-0x1A).
- Key-action table 0xA0 (keyboard / media / shortcut payloads) and macros (0x400+), product string area 0x70-0x7F.
- Events listener (FF00 input report 6) for profile-change notifications.
- Windows sensitivity / scroll speed (SystemParametersInfo) if wanted.
- CI (Windows).
