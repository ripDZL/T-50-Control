//! T-50 Control command-line tool (`t50-cli`). The GUI is `t50-control`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use t50_control::device::{hex, Mouse};
use t50_control::{backup, hid};
use t50_proto::image::{self, Image, Settings, EDIT_LEN, FULL_LEN, LAYERS, STAGES};
use t50_proto::keytable;
use t50_proto::{button, dpi};

const USAGE: &str = concat!(
    "T-50 Control v",
    env!("CARGO_PKG_VERSION"),
    " (ZELOTES T-50, VID 30FA)\n",
    "
USAGE: t50-cli <command> [options]

  list                     show every T-50 HID interface
  status                   read the status feature report
  dump [--out FILE]        read memory 0x000-0x2CF, print it, save a .bin backup
  dump --all [--out FILE]  read the whole memory incl. macros (to 0x7F8/0xFF8),
                           save it as a .mem file (read only, ~30 s)
  show [--from FILE]       decode settings (from the mouse or a .bin)
  buttons                  list assignable button functions
  set OPTIONS [--write]    change settings (dry run without --write)
      --dpi S=DPI          stage S (1-6) to DPI (200-12800)
      --stage-on S / --stage-off S
      --level S            active stage
      --polling HZ         1000 / 500 / 250 / 125
      --group A|B          button group the --button options change (default A);
                           the mode button under the mouse switches groups
      --button P=NAME      hardware position P (1-12), NAME from `buttons`,
                           or media:NAME (media:next track, media:volume+, ...)
      --dpi-color S=RRGGBB stage colour
      --led-effect off|0-12  (0 DPI breathing .. 12 button response, see `show`)
      --brightness 0-7  --led-speed 0-6  --fire N
  restore FILE --write     write the settings, both button groups and their key
                           entries back from a backup

Every --write saves a backup of the current memory first and refuses to run
if the header read back does not name a T-50. Backups: %LOCALAPPDATA%\\T50Control\\backups"
);

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

type Res<T> = Result<T, Box<dyn std::error::Error>>;

fn run(args: &[String]) -> Res<()> {
    let cmd = args.first().map(String::as_str).unwrap_or("help");
    let rest = &args[args.len().min(1)..];
    match cmd {
        "list" => list(),
        "status" => status(),
        "dump" if rest.iter().any(|a| a == "--all") => dump_all(opt(rest, "--out").map(PathBuf::from)),
        "dump" => dump(opt(rest, "--out").map(PathBuf::from)),
        "show" => show(opt(rest, "--from")),
        "buttons" => {
            for (c, l, a) in button::CODES {
                if *a {
                    println!("{c:#04x}  {l}");
                }
            }
            Ok(())
        }
        "set" => set(rest),
        "restore" => restore(rest),
        _ => {
            println!("{USAGE}");
            Ok(())
        }
    }
}

fn opt<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(String::as_str)
}

fn list() -> Res<()> {
    let all = hid::t50_interfaces();
    if all.is_empty() {
        println!("no T-50 found (VID 30FA, PID 1440/1E01)");
    }
    for d in all {
        println!(
            "PID {:04X}  page {:04X} usage {:04X}  in {:>2}  feature {:>2}  {}",
            d.pid,
            d.usage_page,
            d.usage,
            d.input_len,
            d.feature_len,
            d.path_lossy()
        );
    }
    Ok(())
}

fn status() -> Res<()> {
    let m = Mouse::open()?;
    let s = m.status()?;
    println!("PID {:04X}  raw {}", m.info.pid, hex(&s.0));
    println!("profile {}  large memory {}", s.profile(), s.large_memory());
    Ok(())
}

fn save_backup(img: &Image, path: Option<PathBuf>) -> Res<PathBuf> {
    Ok(backup::save(img, path)?)
}

fn print_hex(img: &Image) {
    for (i, row) in img.bytes().chunks(8).enumerate() {
        println!("  {:02X}: {}", i * 8, hex(row));
    }
}

fn dump(out: Option<PathBuf>) -> Res<()> {
    let m = Mouse::open()?;
    let img = m.read_image_checked(FULL_LEN)?;
    print_hex(&img);
    let path = save_backup(&img, out)?;
    println!("saved {}", path.display());
    print_settings(&img);
    if !img.plausible() {
        return Err("header is not a T-50: this read is not trustworthy (another program using the mouse?)".into());
    }
    Ok(())
}

/// Prints `bytes` (starting at address 0) 8 per row; runs of identical rows collapse to `*`.
fn print_rows(bytes: &[u8]) {
    let mut prev: Option<&[u8]> = None;
    let mut starred = false;
    for (i, row) in bytes.chunks(8).enumerate() {
        if prev == Some(row) {
            if !starred {
                println!("  *");
                starred = true;
            }
            continue;
        }
        println!("  {:03X}: {}", i * 8, hex(row));
        prev = Some(row);
        starred = false;
    }
    println!("  {:03X}: end", bytes.len());
}

/// Whole memory, read only: settings, key-action table and macro area up to the
/// status report's macro end. Saved as `.mem` (not a restorable `.bin` backup).
fn dump_all(out: Option<PathBuf>) -> Res<()> {
    let m = Mouse::open()?;
    let end = m.status()?.macro_end() as usize;
    // Settings area read until stable, like every backup; the rest once.
    let mut bytes = m.read_image_checked(FULL_LEN)?.bytes().to_vec();
    for addr in (FULL_LEN..end).step_by(8) {
        if addr & 0xFF == 0 {
            eprint!("\rreading {addr:#05x} / {end:#05x}");
        }
        bytes.extend(m.read(addr as u16, 8.min(end - addr))?);
    }
    eprintln!("\rread {end:#05x} bytes          ");
    print_rows(&bytes);
    let ok = Image::new(bytes[..FULL_LEN].to_vec())?.plausible();
    let path = match out {
        Some(p) => p,
        None => {
            let d = backup::dir();
            std::fs::create_dir_all(&d)?;
            d.join(format!("t50-memory{}-{}.mem", if ok { "" } else { "-unverified" }, backup::stamp()))
        }
    };
    std::fs::write(&path, &bytes)?;
    println!("saved {}", path.display());
    if !ok {
        return Err("header is not a T-50: this read is not trustworthy (another program using the mouse?)".into());
    }
    Ok(())
}

fn load(from: Option<&str>) -> Res<Image> {
    Ok(match from {
        Some(f) => {
            let mut bytes = std::fs::read(f)?;
            // A `dump --all` .mem file: the settings image is its first FULL_LEN bytes.
            if bytes.len() > FULL_LEN {
                bytes.truncate(FULL_LEN);
            }
            Image::new(bytes)?
        }
        None => Mouse::open()?.read_image(FULL_LEN)?,
    })
}

fn show(from: Option<&str>) -> Res<()> {
    let img = load(from)?;
    print_settings(&img);
    Ok(())
}

fn describe(img: &Image, layer: usize, pos: usize, b: button::Button) -> String {
    let base = button::label(b.code).to_string();
    let Some(k) = img.key_action(layer, pos) else { return base };
    match b.code {
        0x0F => match keytable::media_label(k.consumer()) {
            Some(l) => format!("Media: {l}"),
            None => format!("Media: usage {:#05x}", k.consumer()),
        },
        0x0D | 0x0E => format!("{base} (VK {:#04x})", k.key()),
        0x1E | 0x1F => format!("{base} @ {:#05x}", k.macro_addr()),
        _ => base,
    }
}

fn rgb(n: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", image::nibble_to_channel(n[0]), image::nibble_to_channel(n[1]), image::nibble_to_channel(n[2]))
}

fn print_settings(img: &Image) {
    let h = img.header();
    println!(
        "header: magic {}  VID {:04X} PID {:04X}  profile {}  -> {}",
        if h.magic_ok { "ok" } else { "BAD" },
        h.vid,
        h.pid,
        h.profile,
        if img.plausible() { "read path OK" } else { "NOT a T-50 header (read path unverified)" }
    );
    let s = img.settings();
    for st in 0..STAGES {
        let d = dpi::dpi_of(s.dpi_codes[st]).map(|d| d.to_string()).unwrap_or(format!("code {}", s.dpi_codes[st]));
        println!(
            "  DPI {}{} {:>6}  {}  colour {}",
            st + 1,
            if st as u8 == s.dpi_level { "*" } else { " " },
            d,
            if s.dpi_enabled[st] { "on " } else { "off" },
            rgb(s.dpi_colors[st])
        );
    }
    let poll = image::polling_hz(s.polling).map(|h| format!("{h} Hz")).unwrap_or(format!("raw {}", s.polling));
    println!("polling {poll}  fire time {}", s.fire_time);
    let effect = match s.led.effect() {
        None => "off".to_string(),
        Some(t) => format!("{t} {}", image::EFFECTS.get(t as usize).copied().unwrap_or("(unknown)")),
    };
    println!(
        "LED effect {effect}  speed {} brightness {}  (raw mode {} flag {}) cycle mask {:07b}",
        s.led.speed, s.led.brightness, s.led.mode, s.led.flag as u8, s.led.cycle_mask
    );
    for layer in 0..LAYERS {
        let btns = img.layer_buttons(layer);
        if layer > 0 && btns.iter().all(|b| b.code == 0) {
            continue;
        }
        let name = match layer {
            0 => "group A (red), --group A".to_string(),
            1 => "group B (blue), --group B".to_string(),
            n => format!("layer {}, not used by the T-50", n + 1),
        };
        println!("buttons, {name}:");
        for (i, b) in btns.iter().enumerate() {
            if b.code == 0 && i >= 9 {
                continue;
            }
            println!(
                "  {:>2}: {:#04x} {:<22} react {} type {}",
                i + 1,
                b.code,
                describe(img, layer, i + 1, *b),
                b.react_en as u8,
                b.react_type
            );
        }
    }
    let users: Vec<String> = s.user_colors.iter().map(|c| rgb(*c)).collect();
    println!("user colours {}", users.join(" "));
    // Macro area pointers (docs/protocol-t50.md "Macro area"): records 0x400..[6E], tables at [6E] [70] [72] [74], end [79].
    let b = img.bytes();
    let word = |a: usize| u16::from_le_bytes([b[a], b[a + 1]]);
    println!(
        "macro records 0x400-{:#05x}  tables {:#05x} {:#05x} {:#05x} {:#05x}  end {:#05x}  strings {:#05x}",
        word(0x6E),
        word(0x6E),
        word(0x70),
        word(0x72),
        word(0x74),
        word(0x79) & 0x3FFF,
        word(0x7B)
    );
}

fn kv(v: &str) -> Res<(usize, &str)> {
    let (k, val) = v.split_once('=').ok_or_else(|| format!("expected N=VALUE, got {v}"))?;
    Ok((k.trim().parse()?, val.trim()))
}

fn stage(n: usize) -> Res<usize> {
    if (1..=STAGES).contains(&n) {
        Ok(n - 1)
    } else {
        Err(format!("stage {n} not in 1-6").into())
    }
}

fn small(v: &str, max: u8) -> Res<u8> {
    let n: u8 = v.parse()?;
    if n > max {
        return Err(format!("{v} > {max}").into());
    }
    Ok(n)
}

fn edit(s: &mut Settings, args: &[String]) -> Res<()> {
    let group = match opt(args, "--group").map(|g| g.to_ascii_uppercase()) {
        None => 0,
        Some(g) if g == "A" => 0,
        Some(g) if g == "B" => 1,
        Some(g) => return Err(format!("--group {g}: A or B").into()),
    };
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--write" {
            i += 1;
            continue;
        }
        let v = args.get(i + 1).ok_or_else(|| format!("{a} needs a value"))?.as_str();
        match a {
            "--dpi" => {
                let (st, d) = kv(v)?;
                let want: u16 = d.parse()?;
                let code = dpi::code_of(want).ok_or_else(|| format!("{want} DPI unsupported; nearest {}", dpi::nearest(want)))?;
                s.dpi_codes[stage(st)?] = code;
            }
            "--stage-on" => s.dpi_enabled[stage(v.parse()?)?] = true,
            "--stage-off" => s.dpi_enabled[stage(v.parse()?)?] = false,
            "--level" => s.dpi_level = stage(v.parse()?)? as u8,
            "--polling" => s.polling = image::polling_raw(v.parse()?).ok_or("polling must be 1000/500/250/125")?,
            "--group" => {} // read up front: applies to every --button
            "--button" => {
                let (pos, name) = kv(v)?;
                if !(1..=12).contains(&pos) {
                    return Err("button position 1-12".into());
                }
                if let Some(m) = name.strip_prefix("media:") {
                    let usage = keytable::media_parse(m).ok_or_else(|| format!("unknown media key {m}"))?;
                    let acts = &mut s.actions.as_mut().ok_or("media keys need the key-action table (read with EDIT_LEN)")?[group];
                    acts[pos - 1] = keytable::KeyAction::media(usage, acts[pos - 1]);
                    s.buttons[group][pos - 1].code = keytable::MEDIA_CODE;
                } else {
                    s.buttons[group][pos - 1].code = button::parse(name).ok_or_else(|| format!("unknown button function {name}"))?;
                }
            }
            "--dpi-color" => {
                let (st, c) = kv(v)?;
                let c = c.trim_start_matches('#');
                let n = u32::from_str_radix(c, 16)?;
                let ch = |sh: u32| image::channel_to_nibble((n >> sh) as u8);
                s.dpi_colors[stage(st)?] = [ch(16), ch(8), ch(0)];
            }
            "--brightness" => s.led.brightness = small(v, 7)?,
            "--led-speed" => s.led.speed = small(v, 6)?,
            "--led-effect" => s.led.set_effect(if v.eq_ignore_ascii_case("off") { None } else { Some(small(v, 12)?) }),
            "--fire" => s.fire_time = v.parse()?,
            _ => return Err(format!("unknown option {a}").into()),
        }
        i += 2;
    }
    if !s.dpi_enabled[s.dpi_level as usize] {
        return Err("active stage is disabled".into());
    }
    Ok(())
}

fn print_diff(before: &Image, after: &Image) -> Res<usize> {
    let blocks = before.changed_blocks(after)?;
    for (addr, data) in &blocks {
        let a = *addr as usize;
        println!("  {a:02X}: {}  ->  {}", hex(&before.bytes()[a..a + 8]), hex(data));
    }
    if blocks.is_empty() {
        println!("no change");
    }
    Ok(blocks.len())
}

fn commit(m: &Mouse, before: &Image, after: &Image) -> Res<()> {
    let path = save_backup(before, None)?;
    println!("backup {}", path.display());
    let n = m.write_changes(before, after, &mut |l| println!("{l}"))?;
    println!("{n} block(s) written and verified");
    Ok(())
}

fn set(args: &[String]) -> Res<()> {
    let write = args.iter().any(|a| a == "--write");
    let m = Mouse::open()?;
    let before = m.read_image(EDIT_LEN)?;
    let base = before.settings();
    let mut s = base;
    edit(&mut s, args)?;
    let after = before.with_settings(&s);
    if print_diff(&before, &after)? == 0 {
        return Ok(());
    }
    if !write {
        println!("dry run: add --write to apply");
        return Ok(());
    }
    let started = std::time::Instant::now();
    let out = m.write_settings(&before, &base, &s, &mut |l| println!("{l}"))?;
    println!("{} block(s) written and verified in {:.1} s", out.blocks, started.elapsed().as_secs_f32());
    Ok(())
}

fn restore(args: &[String]) -> Res<()> {
    let file = args.iter().find(|a| !a.starts_with("--")).ok_or("restore needs a .bin file")?;
    let backup = Image::new(std::fs::read(Path::new(file))?)?;
    if !backup.plausible() {
        return Err("backup header does not name a T-50".into());
    }
    let m = Mouse::open()?;
    // Raw byte copy: read everything it may write until two reads agree.
    let before = m.read_image_checked(EDIT_LEN)?;
    // Take only the writable ranges, as far as the backup covers them (older backups
    // end at 0x130 and hold group A's key entries only).
    let mut bytes = before.bytes().to_vec();
    for r in t50_proto::mem::WRITABLE {
        let (a, b) = (r.start as usize, (r.end as usize).min(backup.bytes().len()));
        if a < b {
            bytes[a..b].copy_from_slice(&backup.bytes()[a..b]);
        }
    }
    let after = Image::new(bytes)?;
    if print_diff(&before, &after)? == 0 {
        return Ok(());
    }
    if !args.iter().any(|a| a == "--write") {
        println!("dry run: add --write to apply");
        return Ok(());
    }
    commit(&m, &before, &after)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn img() -> Image {
        let mut b = vec![0u8; EDIT_LEN];
        b[0..8].copy_from_slice(&[0x5A, 0x03, 0xA5, 0x40, 0x14, 0xFA, 0x30, 0x00]);
        b[0x15..0x18].copy_from_slice(&[0x46, 0x89, 0xAD]);
        b[0x19] = 0x3F;
        Image::new(b).unwrap()
    }

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn edit_options() {
        let base = img();
        let mut s = base.settings();
        edit(&mut s, &args("--dpi 2=12800 --polling 1000 --button 4=dpi+ --dpi-color 1=FF0000 --write")).unwrap();
        assert_eq!(s.dpi_codes[1], 24);
        assert_eq!(s.polling, 0);
        assert_eq!(s.buttons[0][3].code, 0x0B);
        assert_eq!(s.dpi_colors[0], [0, 15, 15]);
        let after = base.with_settings(&s);
        assert!(base.changed_blocks(&after).is_ok());
    }

    #[test]
    fn media_binding() {
        let base = img();
        let mut s = base.settings();
        edit(&mut s, &args("--button 7=media:next_track --button 8=media:volume+")).unwrap();
        assert_eq!(s.buttons[0][6].code, 0x0F);
        let a = s.actions.unwrap();
        assert_eq!(a[0][6].0, [0, 0, 0xFF, 0xB5, 0, 0, 0x04, 0, 0, 0]);
        assert_eq!(a[0][7].consumer(), 0xE9);
        let mut b = base.settings();
        edit(&mut b, &args("--group b --button 6=media:play/pause")).unwrap();
        assert_eq!(b.buttons[1][5].code, 0x0F, "group B");
        assert_eq!(b.buttons[0][5], base.settings().buttons[0][5], "group A untouched");
        assert!(edit(&mut b, &args("--group c --button 6=left")).is_err());
        let after = base.with_settings(&s);
        assert!(base.changed_blocks(&after).is_ok());
        assert!(edit(&mut s, &args("--button 7=media:nope")).is_err());
    }

    #[test]
    fn edit_rejects() {
        let mut s = img().settings();
        assert!(edit(&mut s, &args("--dpi 7=800")).is_err());
        assert!(edit(&mut s, &args("--dpi 1=850")).is_err());
        assert!(edit(&mut s, &args("--button 3=macro")).is_err());
        assert!(edit(&mut s, &args("--stage-off 1")).is_err(), "level 0 would be disabled");
        assert!(edit(&mut s, &args("--polling 300")).is_err());
    }
}
