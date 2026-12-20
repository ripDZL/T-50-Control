# ZELOTES T-50 protocol (reverse-engineered)

**Hardware-confirmed 2026-11-25** (PID 1440): enumeration, feature len 8 on FF01/1, FF00/1 input len 3,
read sequence, header, status, image decode (DPI, colours, polling, buttons, layer prefix `A0 00 00 23`),
key-action table (buttons 7/8 = consumer `B5` next track / `CD` play-pause, macro pointer `0x400`),
**write path**: block `0x18` written, committed, read back identical, restored; apply is live (DPI level change took
effect immediately, no replug) (2026-11-25).

**Concurrency hazard (hardware, 2026-11-25):** one command buffer. Two hosts reading at once (GUI start-up read + CLI
dump) returned blocks with bytes 0-2 = copies of bytes 5-7 (e.g. `08: A6 6F 6F 65 64 A6 6F 6F`). Flash unaffected (reads
never commit). Mitigation in T-50 Control: named mutex `Local\T50ControlDevice` per transaction; settings-area blocks
read until two reads agree; header plausibility gate. The official software cannot be locked out: close it first.
Clean re-dump after the incident (v0.4.1) matched the original byte for byte except `18[0]` = `13` (stage 4 active):
the firmware stores the active DPI stage itself when the DPI button is used [inferred: no host write in between].

Source: official bundle `ZELOTES T-50 MOUSE.[20231206].exe` (Inno Setup) -> `app/Gaming Mouse 3.0.exe`
(MFC, x86, static). Facts below come from Ghidra 11.4 decompilation of that exe; `FUN_xxxxxxxx` =
function entry address, `DAT_xxxxxxxx` = global. Status tags: **[code]** = read straight from code,
**[inferred]** = derived, needs a hardware dump to confirm.

## Device / transport
- VID `0x30FA`; PID `0x1440` or `0x1E01` (both accepted; `DAT_0064e024` = 1 for 1440, 0 for 1E01). [code] `FUN_00425e40`, `.data 0x64e008..0x64e010`
- Two vendor top-level collections on the same device:
  - usage page `0xFF00`, usage 1 -> opened `GENERIC_READ`, `ReadFile` input reports (events, report ID 6). [code] `FUN_00425e40`, `FUN_0042a7f0`
  - usage page `0xFF01`, usage 1 -> opened `GENERIC_WRITE`, **feature report ID 7** via `HidD_SetFeature` / `HidD_GetFeature`. Length = `FeatureReportByteLength` (`DAT_006543c8`); buffer is 8 bytes incl. ID. [code]
- No output reports used. Everything is feature reports on the `FF01` collection.

## Feature report 7 commands (byte 0 = 0x07, byte 1 = command)
| cmd | layout (bytes 2..7) | use | where |
|---|---|---|---|
| `18` | `flags, index, addrLo, addrHi, data, last` | config-memory access (below) | `FUN_00436600` |
| `10` | `01, keyCode, 0...` / `01 00` | software-macro key state | `FUN_00447e00`, `FUN_004483b0`, `FUN_00445570` |
| `11` | `00|02, 0...` | software fire start/stop | `FUN_00448790` |
| `13` | see "Live lighting" | live lighting state (RAM, not saved) | `FUN_004453d0`, `FUN_00470e70` |
| `14` | `stage<<5 | G, R<<4 | B` (nibbles, 0 = full) | live colour of one DPI stage (RAM) | `FUN_004451d0`, `FUN_00470ba0` |
| `15` | 6 keycodes | software macro: keyboard report | `FUN_0041fa60` |
| `16` | `00, buttonBits` | software macro: mouse buttons | `FUN_0041fa60` |
| `0B` | `xHi, xLo, yHi, yLo, 0, 0` | software macro: move | `FUN_0041fa60` |
| `17` | `hi, lo` | software macro (u16) | `FUN_004454f0` |
| `20` | `00 00 ...` | sent on driver exit | `FUN_00417650` |

`GetFeature(7)` without a pending read = **status**: byte 6 bit 1 = large memory (macro end `0xFF8` vs `0x7F8`), bits 2-3 = active on-board profile. [code] `FUN_0042ddc0` start, `FUN_0042a7f0`

## Config-memory access (cmd 0x18)
Frame: `07 18 flags index addrLo addrHi data last`. Flags: `0x01` active, `0x02` stage byte, `0x04` read byte,
`0x08` commit, `0x10` apply/reload. [code] `FUN_00436600` (`flags = p1<<5|p2<<4|p4<<3|p3<<2|p5<<1|p6`)

- **Write block** (`FUN_00425bb0(addr, buf, n)`, n <= 8): for i in 0..n `07 18 03 i lo hi buf[i] n-1`; sleep 4 ms;
  `07 18 09 00 lo hi 00 n-1` (commit); sleep 2; `07 18 00 00 lo hi 00 00`.
- **Read block** (`FUN_00425ae0(addr, out, n)`): for i `07 18 03 i lo hi 00 n-1` + sleep 2 (clears stage, no commit);
  sleep 2; `07 18 00 00 lo hi 00 00`; then for i `07 18 05 i lo hi 00 n-1`, sleep 2, `GetFeature(7)` -> `out[i] = reply[1]`;
  sleep 2; `07 18 00 00 00 00 00 00`.
- **Apply** (`FUN_00425c60`): `07 18 10 00 00 00 00 00`; sleep 5; all-zero `07 18 00 ...`. Sent after a full save
  (`FUN_0042ddc0` end) and after DPI-level sync (`FUN_0041a660`).

## Config image (addresses, 8-byte blocks) — written by `FUN_0042ddc0`
| addr | bytes | meaning | status |
|---|---|---|---|
| `00` | 8 | header: `[0]` 5A/A5, `[1]` profile<<5 \| (3 if ext), `[2]` A5, `[3..4]` PID LE, `[5..6]` VID LE, `[7]` flags. PID-1440 path rewrites byte 1 only. **Never write.** | [code] |
| `08` | 8 | buttons, hardware positions 1-8 | [code] |
| `10` | 8 | `[0]` button pos 9, `[1..2]` 0, `[3]` DPI bit-4 mask (stages 0-5), `[4]` 08, `[5..7]` DPI low nibbles `s0<<4|s1, s2<<4|s3, s4<<4|s5` | [code] |
| `18` | 8 | `[0]` `0x10|level(0-5)`, `[1]` stage-enable mask, `[2..3]` fire/double-click time u16 LE (UI 0-300), `[4]` `0x80|mode<<4|flag<<3|speed`, `[5]` `0x80|cycle-colour mask(7)`, `[6]` polling (0=1000,1=500,3=250,7=125 Hz), `[7]` `x<<2` | [code] |
| `20`,`28`,`30`[0..1] | 18 nibbles | DPI stage colours, low nibble: s0 R,G,B, s1 R,G,B ... s5 R,G,B. High nibble: user colours (LED_USER0-5) same order | [code] |
| `30` | `[2..3]` | macro-slot mask (14 bits), `[3]` bit 6 set, bit 7 = LED mode bit 3 | [code] |
| `38` | 8 | `[2]` `x<<7|symmetry<<6|direction<<4|n`, `[3..5]` buttons pos 10-12, `[6]` `a<<4|b`, `[7]` `brightness<<4|c` | [code] |
| `40` | 8 | `A0 00 00 23`, then group B (layer 2) buttons pos 1-4 | [hw] |
| `44`-`4F` | 12 | group B (layer 2) buttons pos 1-12 (contiguous) | [hw] |
| `50`-`5B` | 12 | layer 3 buttons pos 1-12 | [code] |
| `60`-`6B` | 12 | layer 4 buttons pos 1-12 | [code] |
| `6E` | 2 | end of per-button records = table 0 start (u16 LE) | [code + hw] |
| `70` | 8 | `[0..5]` table 1/2/3 starts u16 LE, `[6]` `x<<7 \| y&3`, `[7]` `71` | [code + hw] |
| `78` | 8 | `[0]` 0, `[1..2]` end of tables (14 bits), `[3..4]` `0FA0` product-string area, `[5..6]` `0D 01`, `[7]` 0 (official writes `[0..2]` and `7F` only) | [code + hw] |
| `80`-`97` | 24 | not written by the official driver (factory data?) `00 18 94 09 49 14 78 4D 09 05 14 14 14 05 00 00 00 3D 07 07 ..` | [hw] |
| `98` | 8 | macro-slot ids per key (`k[2]+k[3]*8`, ...) | [code] |
| `A0`-`2CF` | 0x230 | key-action table: 10-byte entries at `A0 + layer*0x8C + (pos-1)*10`, 14 slots x 4 layers | [code] |
| `400`- | | per-button records, then 4 tables (see Macro area); official limit records < `0xF20`, tables < `0xF9F` | [code + hw] |
| `FA0`-`FD7` | 56 | custom USB strings (written only when the official "device name" option is on): 32 name + 8 + 16 | [code] |

**LED (official `FUN_0042ddc0`, `LED_TYPE` = UI list index - 1, names from LanguageText `[UniqueName_LED]`):**
`18[4]` = `0x80 | (mode&7)<<4 | flag<<3 | speed`, mode bit 3 in `30[3]` bit 7, brightness `38[7]` bits 4-6.
Types 0-11 -> mode = type, flag 0: 0 DPI breathing, 1 cycle breathing, 2 light on, 3 flowing water, 4 mono water,
5 comet streak, 6 neon, 7 ambilight, 8 flicker, 9 star trek, 10 ripple, 11 enraptured. 12 button response -> mode 1 + flag.
13 **LED off -> speed field 7** (mode unchanged). Speed field otherwise = `LED_CYCTIME` (default 2); `LED_BRIGHT` default 4.
Hardware dump: `18[4]` = `87`, brightness 0 = LEDs off. [code + hw]

Colour nibbles are *inverted*: `n=0` = full, `n=15` = off. Official UI shows `255 - 16*n` (`FUN_0043b280`); T-50 Control maps `(15-n)*17`.

Layer 0 buttons: pos 1-8 `08..0F`, pos 9 `10`, pos 10-12 `3B..3D`. Official UI fills layers 0-1 (`local_f34 < 2`);
memory and key table hold 4. Active layer/profile: header `[1]` bits 5-6, status byte 6 bits 2-3.

**Button groups (2026-12-20):** layers 0 and 1 are the two button groups the mouse switches between with its
**mode button under the mouse** (hardware position 9; manual: "#9 key", light shows red = Group A, blue = Group B
for 3 s; official software names the profiles Office / Game, `skin_main.ini` PROFILE00/01). Factory function of
pos 9 = profile loop (`16`). A rebind of group A has no effect while the mouse is in group B. T-50 Control
v0.7.0 edits both groups (`Settings.buttons[g]`, key entries at `A0` / `12C`), polls the status report every 2 s
for the active group [code; status bits unconfirmed on hardware], and warns when a group's pos 9 is not profile
loop. User dumps: group A pos 9 = `07` (show desktop), group B pos 9 = `0D` then `16` (user-changed). [hw + manual]

## Key-action entry (10 bytes, `FUN_0042ddc0` ~`local_1258`)
`[0]` time base - 1, `[1]` flag<<7 | count lo7, `[2]` key (Windows VK, `FUN_00428ad0`), `[3..4]` HID consumer usage LE
(media, `FUN_004283f0`), `[5..6]` macro address (14 bits) + flags in `[6]` bits 6-7, `[7]` flag<<6 | count hi, `[8]` repeat flags, `[9]` 0.
Media usages (UI order): 223 web, 183 player, 18A mail, E9 vol+, EA vol-, B6 prev, B5 next, E2 mute, CD play/pause, 192 calc, B7 stop.
Media entry as written by the official driver (code `0F`; UI media codes skip the macro-size branch, so `[1]`, `[7]`, `[8]` = 0
and the macro pointer is the current one, `0x400` with no macros): `00 00 FF <usage LE> <ptr lo> <ptr hi&3F> 00 00 00`.
Hardware dump: button 7 `00 00 FF B5 00 00 04 00 00 00`, button 8 `00 00 FF CD 00 00 04 00 00 00`. [hw]
T-50 Control writes the entries of groups A and B (`mem::WRITABLE` 0xA0..0x1B8) and both groups' button bytes (0x08..0x50); a button moved off a media code keeps its stale entry (firmware reads the entry only for payload codes, as the official driver zeroes it — [inferred]).

## Macro area (`FUN_0042ddc0`, apply.c ~1263-2361; `dump --all` 2026-12-08)
Records: one per key-action entry whose UI function id is in `0x21..30000` (keyboard keys, shortcuts, macros), 2 layers x 14
slots, packed from `0x400`, each padded to 8; identical functions share one record (entry `[5..6]` points to it).
`0x6E` = end of records. With no records the tables start at `0x400`.
Record: `[0..1]` repeat count u16 LE (1 for modes 1/2), then events of 2 bytes `delay | release<<7, key` (delays > 0x7F
split with extra `7F 00` pairs), special key bytes `F6` (+4: mouse move dx, dy s16, signs per direction type 3-6),
`F8` (+2: value, 0), `F9` (+2: address lo, `kind<<6 | addr hi&3F`, kind 0/1/2: link to a sub-record placed after the events).
Size = `2 + 2*events + 4*moves + 2*(other kinds)` rounded to 8, plus string sub-records (`n*4+4`, first byte `n-1`).
Single keys use built-in templates (function id `>= 0x32`, `DAT_00691690 + (id-0x32)*0xB92`); entry `[2]` = VK
(`FUN_00428ad0`) for display. Event key-byte encoding (HID usage vs VK) **not confirmed**: needs a dump after binding a key
in the official software.
Tables after the records, each `n*4+4` bytes padded to 8, byte 0 = `n-1`: table 0 at `[6E]`, 1 at `[70]`, 2 at `[72]`,
3 at `[74]`, end `[79..7A]`. Official apply writes tables 0-2 (`DAT_00653E88`, `+0x44`, `DAT_00654298`); table 3 not
written there. Purpose unknown.
User mouse (no keyboard bindings, layer 2 pos 9 = empty shortcut): record `0x400` = 8 x `00`; `6E`=`408`, `70`=`410 418 420`,
`79`=`428`; tables `408: 00 00 00 00 02 05 1E 01`, `410`/`418: 00 00 00 00 02 02 1E 00`,
`420: 01 00 DD E3 BE 08 03 E3 0A 08 ..`; `430`-`44F` rows `FF 00 ..`, `460`-`F9F` erased `FF`; `FA0`-`FBF` bit-noise
(first byte 00 = no custom name). [hw]
Writing records needs `0x6E`-`0x7A`, `0x98` and `0x400+` writable and the tables moved: not implemented.

## Button byte (blocks 08 / 10[0] / 38[3..5])
`code | react_en<<5 | react_type<<6`. Defaults `react_en=1, react_type=1` -> left click = `0x61`.
Hardware position order (from `config.ini [KEYMAP]`): pos1 left, pos2 middle, pos3 right, pos4 forward(K4), pos5 back(K5), pos6-9 side/top.

Firmware codes (UI code -> firmware, `FUN_0042ddc0` top loop): [code]
`00` none (UI 30001), `01` left, `02` middle, `03` right, `04` back, `05` forward, `06` DPI loop,
`07` show desktop (UI 12), `08` double click (13), `09` rapid fire (14), `0A` ? (UI 30000), `0B` DPI+ (16), `0C` DPI- (17),
`0D`/`0E`/`1E`/`1F` keyboard/shortcut/macro (payload in `A0` table), `0F` media (payload), `10` LED on/off (30002),
`14` ? (UI 18, software fire), `15` LED mode loop (15), `16` profile loop (40000), `17`-`1A` profile 1-4 (UI 19-22),
`1B`/`1C` ? (UI 30003/30004).

## DPI
Stage value = 5-bit sensor code. UI slider index 0-22 -> code table `.data 0x64e06c` =
`01..0A, 0C..18`. Code -> DPI (`FUN_00421670`): 1:200 2:400 3:600 4:800 5:1000 6:1200 7:1400 8:1600 9:1800 10:2000
12:2400 13:3200 14:4000 15:4800 16:5600 17:6400 18:7200 19:8000 20:8800 21:9600 22:10400 23:11200 24:12800. [code]

## Live lighting (cmd 0x13 / 0x14, RAM only) — `FUN_00470e70`, hidden music page `FUN_004715d0`
`07 13 b2 b3 b4 b5 b6 b7`:
- `b2` = `0x80 | cycle-colour mask (7)` (same as flash `18[5]`)
- `b3` = `0x80 | (mode&7)<<4 | flag<<3 | speed` (same as flash `18[4]`)
- `b4` = `symmetry<<6 | direction<<4 | level` (same as flash `38[2]`; official level = 5)
- `b5` = brightness 0-7 (flash `38[7]` bits 4-6)
- `b6` = `mode bit 3 <<7 | LED mask bits 8-9`, `b7` = LED mask bits 0-7: **10-bit per-LED mask** (official `0x3FFF` -> `3FF`
  all on, `0x3FEB` -> `3EB` some off). [code]
Hidden music-lighting page (skin_sound.ini: Wave / Flicker / Starlight; WINMM mixer + COM audio meter), behaviours:
mode 1 = "Light on" with brightness from volume; mode 2 = mode 6 with `level` swept 0..N like a VU bar, mode 9 when quiet;
mode 3 = alternate mode 2 and **hidden firmware mode 13** (mask `3EB`) while `0x14` cycles the active stage colour
(red, magenta, yellow, blue, cyan); mode 4 = mode 8 (flicker) with speed / brightness from volume. [code]
So: "Light on" (mode 2) shows the active DPI stage colour, which `0x14` changes live. [code, inferred from usage]
Official UI rules (`FUN_00411be0`): speed slider (0-5) for all effects but light on / star trek / button response;
brightness for light on, flowing water, mono water, comet streak; direction clockwise / anti for 3,4,5,7,10, two way
for 3,4,5, overwrite for 3 only; symmetry for 3,4,5,7. [code]

## Not on the device
"Mouse sensitivity" (1-11) and "scroll speed" are Windows settings: `SystemParametersInfoW(SPI_SETMOUSESPEED / SPI_SETWHEELSCROLLLINES)` at the end of `FUN_0042ddc0`. [code]

## Input report 6 (FF00 collection, `FUN_0042a7f0`)
`06 code flags ...`: `code 03` = on-board profile changed (then read status). `code >= F0` = macro-assigned key event,
key = `code + 0x10` index, `flags bit7` = released. `01`/`02` = macro step counters. [code]

## Open questions (need hardware)
- Real status reply: `07 00 6A 09 4A 00 03 2B` (byte 6 = 03: large memory, profile 0; other bytes unknown).
- Speed direction (0 fast or slow); bytes 18[7], 38[6], 38[7] low nibble.
- Live: does `0x14` + mode 2 change the visible colour (effects rely on it); LED mask bit order / LED count;
  what hidden modes 12-15 and the level nibble do (T-50 Control Effects page -> Live lab).
- Whether on-board profiles hold separate images (header byte 1 carries profile index).
