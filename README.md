<p align="center">
  <img src="app/res/t50-logo.png" width="384" height="384" alt="T-50 Control logo: a dithered android head with its skull open on a glowing scroll wheel">
</p>

<h1 align="center">T-50 Control</h1>

<p align="center">
  Native Windows control app for the ZELOTES T-50 gaming mouse.<br>
  Buttons, DPI, polling rate, lighting and live RGB effects, without the official driver.
</p>

<p align="center">
  <a href="https://github.com/ripDZL/T-50-Control/releases"><img alt="Latest release" src="https://img.shields.io/github/v/release/ripDZL/T-50-Control?include_prereleases&sort=semver&label=release&color=EC4FA6"></a>
  <a href="https://github.com/ripDZL/T-50-Control/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/ripDZL/T-50-Control/total?color=EC4FA6"></a>
  <a href="https://github.com/ripDZL/T-50-Control/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/ripDZL/T-50-Control/actions/workflows/ci.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="MIT licence" src="https://img.shields.io/github/license/ripDZL/T-50-Control"></a>
  <img alt="Windows 10 and 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4">
</p>

<p align="center">
  <a href="https://github.com/ripDZL/T-50-Control/releases"><b>Download</b></a> &nbsp;|&nbsp;
  <a href="https://ripdzl.github.io/T-50-Control/">Website</a> &nbsp;|&nbsp;
  <a href="#features">Features</a> &nbsp;|&nbsp;
  <a href="#safety">Safety</a> &nbsp;|&nbsp;
  <a href="#build">Build from source</a> &nbsp;|&nbsp;
  <a href="CHANGELOG.md">Changelog</a>
</p>

![Buttons page, Dark Grey theme](docs/screenshots/buttons.png)

T-50 Control does what the official "Gaming Mouse 3.0" driver does in a single
exe: no installer, no background service, no .NET. It talks to the mouse
directly over USB HID and writes only the settings it understands, backing up
the mouse's memory first and reading every write back. It is an unofficial
project, not made by or affiliated with ZELOTES.

## Supported mice

| Mouse | USB ID | Status |
| --- | --- | --- |
| ZELOTES T-50 | `30FA:1440` | Supported, tested |
| ZELOTES T-50 (other revision) | `30FA:1E01` | Detected, untested |

The official driver accepts both product IDs. If you have the `1E01`
revision, a log or a `t50-cli dump` helps confirm it (see
[Reporting problems](#reporting-problems-and-contributing)).

## Features

- **DPI & polling:** six DPI stages from 200 to 12,800 DPI, each switched on or
  off with its own indicator colour; polling rate 125 / 250 / 500 / 1000 Hz;
  fire interval for the rapid-fire and double-click buttons. Windows pointer
  speed and "Enhance pointer precision" sit on the same page.
- **Buttons:** remap all nine buttons in both button groups (the mode button
  under the mouse switches between group A and B; the page shows which one is
  active) from a picker: clicks, back and forward,
  DPI loop / up / down, double click, rapid fire, show desktop, LED on/off and
  mode loop, profile switching, and eleven media keys (play/pause, next,
  previous, volume, mute, mail, calculator and more). A drawing of the mouse
  shows which number is which button. Keyboard keys and macros made in the
  official driver are shown; editing them comes later.
- **Lighting:** all 13 effects of the official driver, under their official
  names, with speed, brightness, direction, symmetry, the colours in the
  cycle and the six effect colours. The controls each effect doesn't use are
  hidden, as in the official app.
- **Live effects:** Rainbow, Breathing, Colour cycle, Strobe, CPU load and
  Chase (experimental), drawn by the app while it is open. Nothing is saved
  to the mouse, so closing the app returns it to its saved lighting.
- **Live lab:** sends the official live-lighting command straight to the
  mouse to explore what the firmware can do, including modes the official
  app never offers. RAM only, nothing saved.
- **Backups:** every save backs up the mouse's settings first. The Backups
  page lists them and restores any one with a click.
- **Command line:** `t50-cli` lists devices, prints and decodes the mouse's
  memory, saves and restores backups, and changes settings from scripts.
- Six themes (Dark Grey, Dark, White, two colour-blind themes and
  Black-Plumb) and eight free fonts, shared with
  [Kraken Control](https://github.com/ripDZL/Kraken-Control).
- Light on resources: the window is drawn on the CPU by default, so no
  graphics driver is loaded.
- Portable mode: a file named `portable` next to the exe keeps settings,
  backups and the log in a `data` folder beside it.
- Settings › About shows the version and opens the releases page to update;
  the app never connects to the internet by itself.

## Screenshots

<table>
  <tr>
    <td width="33%"><img src="docs/screenshots/dpi.png" alt="DPI and polling page"></td>
    <td width="33%"><img src="docs/screenshots/lighting.png" alt="Lighting page"></td>
    <td width="33%"><img src="docs/screenshots/effects.png" alt="Effects page"></td>
  </tr>
  <tr>
    <td align="center">DPI &amp; polling</td>
    <td align="center">Lighting</td>
    <td align="center">Live effects</td>
  </tr>
</table>

## Safety

- Never writes firmware and never touches the memory header that holds the
  mouse's USB IDs.
- Writes only the settings areas it knows (`0x08–0x3F` and the button table
  at `0xA0–0x12F`), and only the blocks that changed.
- Backs up the mouse's memory before every write and reads every written
  block back to check it.
- Live effects and the Live lab use the mouse's RAM-only lighting command:
  nothing they do is stored.
- Close the official Gaming Mouse software first. The mouse has one command
  buffer, and two programs talking to it at once garble each other's reads.
  T-50 Control's window and command-line tool share a lock, so they never
  collide with each other.

To undo a change, restore an earlier backup on the Backups page, or with
`t50-cli restore <file> --write`.

## Install

Download `T50Control-<version>-portable.zip` from
[Releases](https://github.com/ripDZL/T-50-Control/releases), unzip it
somewhere you can write to (Desktop or Documents, not Program Files) and run
`t50-control.exe`. Nothing is installed; settings, backups and the log stay in
the `data` folder next to the exe.

The exe isn't code-signed, so Windows SmartScreen may warn on first start:
click **More info**, then **Run anyway**. Each release lists the zip's SHA-256
so you can check the download (`Get-FileHash <zip>` in PowerShell).

Requirements: Windows 10 or 11, 64-bit. Settings › Drawing switches from CPU
drawing to the graphics card (OpenGL).

## Build

You need Rust (stable, MSVC toolchain) and the Visual Studio Build Tools with
"Desktop development with C++".

```powershell
cargo build --release
.\target\release\t50-control.exe          # the app
.\target\release\t50-cli.exe              # the command-line tool
```

`t50.cmd` in the repo root does both: `.\t50` builds if needed and opens the
app, `.\t50 dump` (or any other command) runs the command-line tool.

Portable zip (static C runtime, runs on a PC without the VC++ runtime):

```powershell
.\packaging\package.cmd
# -> dist\T50Control-<version>-portable.zip
```

### Command line

```powershell
t50-cli list                              # every T-50 HID interface
t50-cli dump                              # read and print the settings, save a backup
t50-cli dump --all                        # whole memory incl. macros, read only
t50-cli show                              # decoded settings
t50-cli set --dpi 2=1600 --polling 1000 --write
t50-cli set --button "7=media:next track" --write
t50-cli set --group B --button 6=dpi+ --write    # group B
t50-cli restore <backup.bin> --write
```

`set` without `--write` only shows what would change.

### Development

```powershell
cargo test --workspace                                # protocol + app tests
cargo run -p t50-control -- --demo                    # UI without a mouse
cargo run -p t50-control -- --demo --tab=lighting --theme=plumb
```

Other switches: `--software` / `--gpu` (renderer for this run).

On Linux the UI builds and runs in demo mode (used for screenshots); the HID
transport is Windows-only. `cargo clippy -p t50-control --all-targets
--features check-win` type-checks the Win32 code from a non-Windows host.

## Project layout

```
crates/t50-proto   wire protocol, memory map, effects (pure, no I/O, tested)
app                the Windows app and t50-cli: UI, HID transport, backups, software renderer
docs               protocol notes, architecture, project status, screenshots
packaging          portable zip build
site               website (GitHub Pages)
tools/brand        generator for the logo, app icon and social preview
re                 Ghidra scripts used to read the official driver
```

Settings live in `%LOCALAPPDATA%\T50Control` (`settings.json`, `t50-control.log`,
`backups\`), or in `data\` next to the exe in portable mode.

## How the protocol was worked out

The official "Gaming Mouse 3.0" driver was taken apart with Ghidra to learn
how it talks to the mouse, for interoperability. The findings are written up
in prose in [docs/protocol-t50.md](docs/protocol-t50.md), with the addresses
of the functions they come from and which facts have been confirmed on real
hardware. No code from the official driver is included. The scripts in `re/`
are the Ghidra helpers used to find those functions.

## Credits

- [Kraken Control](https://github.com/ripDZL/Kraken-Control): the themes,
  fonts, software renderer and Windows plumbing come from its code.
- [egui](https://github.com/emilk/egui), [winit](https://github.com/rust-windowing/winit),
  [softbuffer](https://github.com/rust-windowing/softbuffer),
  [windows-sys](https://github.com/microsoft/windows-rs) and
  [png](https://github.com/image-rs/image-png).
- Fonts (SIL OFL 1.1): [Atkinson Hyperlegible Next](https://github.com/googlefonts/atkinson-hyperlegible-next),
  [Inter](https://github.com/rsms/inter), [Roboto](https://github.com/googlefonts/roboto-classic),
  [Open Sans](https://github.com/googlefonts/opensans), [Noto Sans](https://github.com/notofonts/latin-greek-cyrillic),
  [Fira Sans](https://github.com/mozilla/Fira), [Figtree](https://github.com/erikdkennedy/figtree)
  and [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono); symbol glyphs
  from Hack (MIT / Bitstream Vera) and emoji-icon-font (MIT). Licence texts are
  in `app/res/fonts/`.

## Reporting problems and contributing

- Bugs and requests: [open an issue](https://github.com/ripDZL/T-50-Control/issues/new/choose). For bugs, attach
  `t50-control.log` (in `data\` next to the exe, or `%LOCALAPPDATA%\T50Control\`).
- Code: see [CONTRIBUTING.md](CONTRIBUTING.md). Security issues: see [SECURITY.md](SECURITY.md).

## Licence

MIT. See [LICENSE](LICENSE).
