# ARCHITECTURE

- `crates/t50-proto` (pure, no I/O):
  - `lib.rs`: VID/PIDS, usage pages, report IDs, `is_t50`.
  - `mem.rs`: `frame()`, `Step {Set, Get{slot}, Sleep}`, `read_plan(addr,len)`, `write_plan(addr,data)` (refuses outside `WRITABLE` 0x08..0x40), `apply_plan()`, `Status` (profile, large memory), `parse_event` (input report 6). Plans mirror official sequences + sleeps; golden tests.
  - `image.rs`: `Image` (0xA0 bytes), `header()`, `plausible()`, `settings()` -> `Settings` (buttons x12, DPI codes/enable/level, polling raw, fire time, `Led`, DPI + user colour nibbles), `with_settings()` (bit-exact RMW; identity round-trip test over random bytes), `changed_blocks()` (errors on protected change). Colour helpers `nibble_to_channel` / `channel_to_nibble`, `polling_hz` / `polling_raw`.
  - `dpi.rs`: `TABLE` (code, DPI) in official slider order, `dpi_of`, `code_of`, `nearest`.
  - `button.rs`: `CODES` (code, label, assignable), `parse(name)`, `Button {code, react_en, react_type}` encode/decode.
- `app` lib (`t50_control`): `hid`, `device`, `backup` (data dir: `data\` next to exe if a `portable` file is there, else `%LOCALAPPDATA%\T50Control`; save/load/list `.bin`; `dump --all` writes `.mem`, not listed/restorable). Bins: `src/main.rs` (GUI `t50-control`), `src/bin/t50-cli.rs` (CLI). `build.rs` embeds `res/t50.ico` + version info (.res, Kraken port); `icon.rs` decodes it for the window. `picture.rs`: embedded PNGs (logo, mouse drawing) box-scaled to exact pixels, cached per name. `mousemap.rs`: Buttons page diagram: `res/t50-mouse.png` (from `t50-mouse.svg`) as a texture box-scaled to the exact pixel size, cached in egui temp data; `MARKERS` per hw position in official-photo coordinates, `VIEW` = SVG view box origin. `packaging/package.ps1`: static-CRT portable zip.
- GUI modules: `ui.rs` (App: header Apply/Revert/Reload, nav, pages DPI & polling / Buttons / Lighting / Backups / Settings, apply guards `App::problems`), `worker.rs` (device thread: `Cmd::{Read, Write{base, edit}, Backup}` -> `Reply`), `store.rs` (settings.json: theme, font, renderer), `log.rs`, `sys.rs` (named mutex single instance, open folder, respawn), `demo.rs` (real dump), `soft.rs`/`raster.rs`/`theme.rs` (from Kraken).
- `t50-proto/live.rs`: `LiveLed` (0x13 frame), `dpi_color_frame` (0x14); `effects.rs`: `Effect` enum, `render(effect, t_ms, Inputs) -> Output {led, color}`, `hue`, `rgb_to_nibbles`.
- `t50-proto/image.rs`: `Led` has `direction`, `symmetry` (`38[2]`), `uses_speed/uses_brightness/directions/uses_symmetry` (official UI rules), `EFFECTS`, `DIRECTIONS`. `Settings::rebase(base, fresh)` (field-level replay), `layer_button_addr(layer, pos)`, `key_action(layer, pos)`; `keytable.rs`.
- `app` device code:
  - `hid.rs`: `enumerate()` (SetupDi + HidD_GetAttributes + HidP_GetCaps incl. FeatureReportByteLength), `HidDevice::open` (RW, fallback W-only), `set_feature`, `get_feature`; `config_interface()` = T-50 + page FF01 usage 1 + feature len > 0.
  - `device.rs`: `Mouse::open/run(plan)/status/read/read_image/write_changes(before, after, log)` (plausible check, per-block write + read-back verify, apply).
  - `bin/t50-cli.rs`: CLI. `set` = read image -> edit `Settings` -> `with_settings` -> diff -> dry run unless `--write` (then backup + write). `restore` copies only `WRITABLE` from a backup.
- `re/`: Ghidra headless scripts used to extract the protocol.
