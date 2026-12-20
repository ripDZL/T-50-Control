//! Config image (memory 0x00..IMAGE_LEN) decode / encode.
//!
//! Layout from official `FUN_0042ddc0`; see docs/protocol-t50.md. Editing is
//! read-modify-write: only the bits of known fields change, every other bit is
//! kept as read from the mouse.

use crate::button::Button;
use crate::keytable::{self, KeyAction};
use crate::mem::{self, PlanError, BLOCK};

/// Settings area (blocks 0x00..0xA0): enough for `settings()` and edits.
pub const IMAGE_LEN: usize = 0xA0;
/// Settings + the key-action entries of both button groups (blocks 0x00..0x1B8):
/// what an edit reads and may write.
pub const EDIT_LEN: usize = keytable::ADDR + GROUPS * keytable::LAYER_STRIDE;
/// Edit reads of v0.4-v0.6 (group A entries only); still accepted for backups.
pub const LEGACY_EDIT_LEN: usize = 0x130;
/// Settings + key-action table (0x00..0x2D0): full backup / decode.
pub const FULL_LEN: usize = keytable::ADDR + keytable::LEN;
/// Button layers (official loops 2, memory holds 4; status / header carry the active one).
pub const LAYERS: usize = 4;
/// Button groups the mouse switches between with its bottom mode button (Group A, red
/// light / Group B, blue light): layers 0 and 1. Status byte 6 bits 2-3 = the active one.
pub const GROUPS: usize = 2;

pub const STAGES: usize = 6;
pub const BUTTONS: usize = 12;

/// Memory offset of the layer-0 button byte for hardware position 1..=12.
pub fn button_addr(pos: usize) -> usize {
    layer_button_addr(0, pos)
}

/// Button byte for `layer` (0..4) and hardware position 1..=12 (official `FUN_0042ddc0`,
/// codes array stride 0x0E per layer).
pub fn layer_button_addr(layer: usize, pos: usize) -> usize {
    assert!((1..=BUTTONS).contains(&pos), "button position 1..=12");
    match (layer, pos) {
        (0, 1..=8) => 0x08 + pos - 1,
        (0, 9) => 0x10,
        (0, _) => 0x3B + pos - 10,
        (1, _) => 0x44 + pos - 1,
        (2, _) => 0x50 + pos - 1,
        (3, _) => 0x60 + pos - 1,
        _ => panic!("layer 0..4"),
    }
}

const DPI_HI_MASK: usize = 0x13;
const DPI_NIBBLES: usize = 0x15;
const LEVEL: usize = 0x18;
const ENABLE: usize = 0x19;
const FIRE: usize = 0x1A;
const LED: usize = 0x1C;
const CYCLE: usize = 0x1D;
const POLL: usize = 0x1E;
const COLORS: usize = 0x20;
const LED_MODE_HI: usize = 0x33;
const BRIGHT: usize = 0x3F;
/// `38[2]`: `flag2<<7 | symmetry<<6 | direction<<4 | level` (official LED_FEATURE_SYMMETRY / _DIREC, DAT_006542e4).
const LED_FEATURE: usize = 0x3A;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub magic_ok: bool,
    pub profile: u8,
    pub pid: u16,
    pub vid: u16,
}

/// LED byte `18[4]` = `0x80 | mode<<4 | flag<<3 | speed`, mode bit 3 in `30[3]` bit 7,
/// brightness `38[7]` bits 4-6. Official `FUN_0042ddc0` maps `LED_TYPE` (UI list index - 1):
/// 0-11 -> mode = type; 12 -> mode 1 + flag; 13 (off) -> speed field 7, mode unchanged.
/// Otherwise speed field = `LED_CYCTIME` (default 2); `LED_BRIGHT` default 4.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Led {
    /// 4-bit firmware mode.
    pub mode: u8,
    pub flag: bool,
    /// Cycle time 0..=6; 7 = LEDs off.
    pub speed: u8,
    /// 0..=7
    pub brightness: u8,
    /// 7-bit "colours in cycle" mask.
    pub cycle_mask: u8,
    /// Flow direction 0..=3: clockwise, anti-clockwise, two way, overwrite.
    pub direction: u8,
    pub symmetry: bool,
}

/// Direction names (official skin_color.ini LED_FLOW_P / _N / _PN / LED_NITIAN).
pub const DIRECTIONS: [&str; 4] = ["Clockwise", "Anti-clockwise", "Two way", "Overwrite"];

/// Effect names by `LED_TYPE` 0..=12 (official LanguageText.ini `[UniqueName_LED]` 1..=13).
pub const EFFECTS: [&str; 13] = [
    "DPI breathing",
    "Cycle breathing",
    "Light on",
    "Flowing water",
    "Mono water",
    "Comet streak",
    "Neon",
    "Ambilight",
    "Flicker",
    "Star trek",
    "Ripple",
    "Enraptured",
    "Button response",
];

/// Speed field value meaning "LEDs off" (official LED_TYPE 13).
pub const LED_OFF_SPEED: u8 = 7;
const DEFAULT_SPEED: u8 = 2;
const DEFAULT_BRIGHTNESS: u8 = 4;

impl Led {
    /// Which controls the official UI enables per effect (`FUN_00411be0` click handler):
    /// speed for all but light on / star trek / button response; brightness for light on,
    /// flowing water, mono water, comet streak; directions and symmetry as listed.
    pub fn uses_speed(effect: u8) -> bool {
        !matches!(effect, 2 | 9 | 12)
    }
    pub fn uses_brightness(effect: u8) -> bool {
        matches!(effect, 2..=5)
    }
    /// Directions the official UI allows for `effect` (indices into [`DIRECTIONS`]).
    pub fn directions(effect: u8) -> &'static [u8] {
        match effect {
            3 => &[0, 1, 2, 3],
            4 | 5 => &[0, 1, 2],
            7 | 10 => &[0, 1],
            _ => &[],
        }
    }
    pub fn uses_symmetry(effect: u8) -> bool {
        matches!(effect, 3 | 4 | 5 | 7)
    }

    pub fn is_off(&self) -> bool {
        self.speed == LED_OFF_SPEED
    }

    /// `None` = off; `Some(0..=12)` = official LED_TYPE; `Some(13..=15)` = modes the official UI never writes.
    pub fn effect(&self) -> Option<u8> {
        if self.is_off() {
            None
        } else if self.flag && self.mode == 1 {
            Some(12)
        } else {
            Some(self.mode)
        }
    }

    /// Sets the effect the way the official driver encodes it. Turning the LEDs on
    /// from off also restores the official default speed / brightness if they would
    /// leave the LEDs dark.
    pub fn set_effect(&mut self, effect: Option<u8>) {
        let was_off = self.is_off();
        match effect {
            None => {
                self.speed = LED_OFF_SPEED;
                self.flag = false;
            }
            Some(t) => {
                if t == 12 {
                    self.mode = 1;
                    self.flag = true;
                } else {
                    self.mode = t & 0xF;
                    self.flag = false;
                }
                if was_off {
                    self.speed = DEFAULT_SPEED;
                    if self.brightness == 0 {
                        self.brightness = DEFAULT_BRIGHTNESS;
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Per group (0 = A, 1 = B), hardware positions 1..=12 (index 0 = position 1).
    pub buttons: [[Button; BUTTONS]; GROUPS],
    /// 5-bit sensor codes, see [`crate::dpi`].
    pub dpi_codes: [u8; STAGES],
    pub dpi_enabled: [bool; STAGES],
    /// Active stage 0..=5.
    pub dpi_level: u8,
    /// Raw polling byte: 0 = 1000 Hz, 1 = 500, 3 = 250, 7 = 125.
    pub polling: u8,
    /// Fire / double-click interval (official UI 0..=300).
    pub fire_time: u16,
    pub led: Led,
    /// Stage colours, nibbles R,G,B (0 = full, 15 = off).
    pub dpi_colors: [[u8; 3]; STAGES],
    /// User LED colours LED_USER0-5, same nibble scale.
    pub user_colors: [[u8; 3]; STAGES],
    /// Per group, key-action entries for positions 1..=12 (media / key payloads).
    /// `None` when the image does not include both groups' entries (shorter than
    /// `EDIT_LEN`): then nothing in the table is ever written.
    pub actions: Option<[[KeyAction; BUTTONS]; GROUPS]>,
}

impl Settings {
    /// Edits made on top of `base` (what the UI loaded), replayed onto `fresh`
    /// (read just before writing). Fields the user did not touch take `fresh`'s
    /// value, so changes made on the mouse meanwhile (DPI button) survive.
    pub fn rebase(&self, base: &Settings, fresh: &Settings) -> Settings {
        fn pick<T: PartialEq + Copy>(edit: T, base: T, fresh: T) -> T {
            if edit != base {
                edit
            } else {
                fresh
            }
        }
        fn each<T: PartialEq + Copy, const N: usize>(edit: &[T; N], base: &[T; N], fresh: &[T; N]) -> [T; N] {
            std::array::from_fn(|i| pick(edit[i], base[i], fresh[i]))
        }
        Settings {
            buttons: std::array::from_fn(|g| each(&self.buttons[g], &base.buttons[g], &fresh.buttons[g])),
            dpi_codes: each(&self.dpi_codes, &base.dpi_codes, &fresh.dpi_codes),
            dpi_enabled: each(&self.dpi_enabled, &base.dpi_enabled, &fresh.dpi_enabled),
            dpi_level: pick(self.dpi_level, base.dpi_level, fresh.dpi_level),
            polling: pick(self.polling, base.polling, fresh.polling),
            fire_time: pick(self.fire_time, base.fire_time, fresh.fire_time),
            led: Led {
                mode: pick(self.led.mode, base.led.mode, fresh.led.mode),
                flag: pick(self.led.flag, base.led.flag, fresh.led.flag),
                speed: pick(self.led.speed, base.led.speed, fresh.led.speed),
                brightness: pick(self.led.brightness, base.led.brightness, fresh.led.brightness),
                cycle_mask: pick(self.led.cycle_mask, base.led.cycle_mask, fresh.led.cycle_mask),
                direction: pick(self.led.direction, base.led.direction, fresh.led.direction),
                symmetry: pick(self.led.symmetry, base.led.symmetry, fresh.led.symmetry),
            },
            dpi_colors: each(&self.dpi_colors, &base.dpi_colors, &fresh.dpi_colors),
            user_colors: each(&self.user_colors, &base.user_colors, &fresh.user_colors),
            actions: match (&self.actions, &base.actions, &fresh.actions) {
                (Some(e), Some(b), Some(f)) => Some(std::array::from_fn(|g| each(&e[g], &b[g], &f[g]))),
                _ => fresh.actions,
            },
        }
    }
}

pub fn polling_hz(raw: u8) -> Option<u16> {
    match raw {
        0 => Some(1000),
        1 => Some(500),
        3 => Some(250),
        7 => Some(125),
        _ => None,
    }
}

pub fn polling_raw(hz: u16) -> Option<u8> {
    match hz {
        1000 => Some(0),
        500 => Some(1),
        250 => Some(3),
        125 => Some(7),
        _ => None,
    }
}

/// Nibble (0 = full, 15 = off) -> 8-bit channel. (Official UI shows `255 - 16n`,
/// which never reaches 0; this maps off to 0.)
pub fn nibble_to_channel(n: u8) -> u8 {
    (15 - (n & 0xF)) * 17
}

/// 8-bit channel -> nearest nibble.
pub fn channel_to_nibble(c: u8) -> u8 {
    15 - ((c as u16 + 8) / 17).min(15) as u8
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image(pub Vec<u8>);

#[derive(Debug, PartialEq, Eq)]
pub enum ImageError {
    Size(usize),
}

impl std::fmt::Display for ImageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ImageError::Size(n) => write!(f, "image is {n} bytes, expected {IMAGE_LEN}, {LEGACY_EDIT_LEN}, {EDIT_LEN} or {FULL_LEN}"),
        }
    }
}

impl std::error::Error for ImageError {}

impl Image {
    /// Accepts the settings area (`IMAGE_LEN`), an edit read (`EDIT_LEN`) or a full dump (`FULL_LEN`).
    pub fn new(bytes: Vec<u8>) -> Result<Self, ImageError> {
        if ![IMAGE_LEN, LEGACY_EDIT_LEN, EDIT_LEN, FULL_LEN].contains(&bytes.len()) {
            return Err(ImageError::Size(bytes.len()));
        }
        Ok(Image(bytes))
    }

    pub fn layer_buttons(&self, layer: usize) -> [Button; BUTTONS] {
        let mut out = [Button::decode(0); BUTTONS];
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = Button::decode(self.0[layer_button_addr(layer, i + 1)]);
        }
        out
    }

    /// Key-action entry, if this image includes the table.
    pub fn key_action(&self, layer: usize, pos: usize) -> Option<KeyAction> {
        let a = keytable::entry_addr(layer, pos);
        self.0.get(a..a + keytable::ENTRY).map(|b| KeyAction(b.try_into().unwrap()))
    }

    pub fn bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn header(&self) -> Header {
        let b = &self.0;
        Header {
            magic_ok: matches!(b[0], 0x5A | 0xA5) && b[2] == 0xA5,
            profile: (b[1] >> 5) & 3,
            pid: u16::from_le_bytes([b[3], b[4]]),
            vid: u16::from_le_bytes([b[5], b[6]]),
        }
    }

    /// Header names a T-50: the cheapest check that the read path works.
    pub fn plausible(&self) -> bool {
        let h = self.header();
        h.magic_ok && crate::is_t50(h.vid, h.pid)
    }

    fn nibble(&self, k: usize, high: bool) -> u8 {
        let b = self.0[COLORS + k];
        if high {
            b >> 4
        } else {
            b & 0xF
        }
    }

    fn set_nibble(&mut self, k: usize, high: bool, v: u8) {
        let b = &mut self.0[COLORS + k];
        *b = if high { (*b & 0x0F) | (v & 0xF) << 4 } else { (*b & 0xF0) | (v & 0xF) };
    }

    pub fn settings(&self) -> Settings {
        let b = &self.0;
        let buttons = [self.layer_buttons(0), self.layer_buttons(1)];
        let mut dpi_codes = [0u8; STAGES];
        let mut dpi_enabled = [false; STAGES];
        for s in 0..STAGES {
            let byte = b[DPI_NIBBLES + s / 2];
            let lo = if s % 2 == 0 { byte >> 4 } else { byte & 0xF };
            dpi_codes[s] = lo | ((b[DPI_HI_MASK] >> s) & 1) << 4;
            dpi_enabled[s] = (b[ENABLE] >> s) & 1 != 0;
        }
        let mut dpi_colors = [[0u8; 3]; STAGES];
        let mut user_colors = [[0u8; 3]; STAGES];
        for s in 0..STAGES {
            for c in 0..3 {
                dpi_colors[s][c] = self.nibble(s * 3 + c, false);
                user_colors[s][c] = self.nibble(s * 3 + c, true);
            }
        }
        Settings {
            buttons,
            dpi_codes,
            dpi_enabled,
            dpi_level: b[LEVEL] & 7,
            polling: b[POLL],
            fire_time: u16::from_le_bytes([b[FIRE], b[FIRE + 1]]),
            led: Led {
                mode: ((b[LED] >> 4) & 7) | (b[LED_MODE_HI] >> 7) << 3,
                flag: b[LED] & 0x08 != 0,
                speed: b[LED] & 7,
                brightness: (b[BRIGHT] >> 4) & 7,
                cycle_mask: b[CYCLE] & 0x7F,
                direction: (b[LED_FEATURE] >> 4) & 3,
                symmetry: b[LED_FEATURE] & 0x40 != 0,
            },
            dpi_colors,
            user_colors,
            actions: self.group_actions(),
        }
    }

    /// Both groups' key-action entries for positions 1..=12, if the image has them.
    fn group_actions(&self) -> Option<[[KeyAction; BUTTONS]; GROUPS]> {
        if self.0.len() < EDIT_LEN {
            return None;
        }
        Some(std::array::from_fn(|g| std::array::from_fn(|i| self.key_action(g, i + 1).expect("EDIT_LEN covers both groups"))))
    }

    /// Copy of `self` with `s` written into the known bits only.
    pub fn with_settings(&self, s: &Settings) -> Image {
        let mut out = self.clone();
        let b = &mut out.0;
        for (g, group) in s.buttons.iter().enumerate() {
            for (i, btn) in group.iter().enumerate() {
                b[layer_button_addr(g, i + 1)] = btn.encode();
            }
        }
        let mut hi = b[DPI_HI_MASK] & !0x3F;
        let mut en = b[ENABLE] & !0x3F;
        for st in 0..STAGES {
            let code = s.dpi_codes[st] & 0x1F;
            let at = DPI_NIBBLES + st / 2;
            b[at] = if st % 2 == 0 { (b[at] & 0x0F) | (code & 0xF) << 4 } else { (b[at] & 0xF0) | (code & 0xF) };
            hi |= (code >> 4) << st;
            en |= (s.dpi_enabled[st] as u8) << st;
        }
        b[DPI_HI_MASK] = hi;
        b[ENABLE] = en;
        b[LEVEL] = (b[LEVEL] & !7) | (s.dpi_level & 7);
        b[POLL] = s.polling;
        b[FIRE..FIRE + 2].copy_from_slice(&s.fire_time.to_le_bytes());
        b[LED] = (b[LED] & 0x80) | (s.led.mode & 7) << 4 | (s.led.flag as u8) << 3 | (s.led.speed & 7);
        b[LED_MODE_HI] = (b[LED_MODE_HI] & 0x7F) | ((s.led.mode >> 3) & 1) << 7;
        b[CYCLE] = (b[CYCLE] & 0x80) | (s.led.cycle_mask & 0x7F);
        b[BRIGHT] = (b[BRIGHT] & 0x8F) | (s.led.brightness & 7) << 4;
        b[LED_FEATURE] = (b[LED_FEATURE] & 0x8F) | (s.led.direction & 3) << 4 | (s.led.symmetry as u8) << 6;
        for st in 0..STAGES {
            for c in 0..3 {
                out.set_nibble(st * 3 + c, false, s.dpi_colors[st][c]);
                out.set_nibble(st * 3 + c, true, s.user_colors[st][c]);
            }
        }
        if let (Some(actions), true) = (&s.actions, out.0.len() >= EDIT_LEN) {
            for (g, group) in actions.iter().enumerate() {
                for (i, a) in group.iter().enumerate() {
                    let at = keytable::entry_addr(g, i + 1);
                    out.0[at..at + keytable::ENTRY].copy_from_slice(&a.0);
                }
            }
        }
        out
    }

    /// Blocks holding fields that differ between `base` (decoded from `self`) and
    /// `edit`: the only blocks a write needs to re-read and may change.
    pub fn touched_blocks(&self, base: &Settings, edit: &Settings) -> Result<Vec<u16>, PlanError> {
        let planned = self.with_settings(&edit.rebase(base, &self.settings()));
        Ok(self.changed_blocks(&planned)?.into_iter().map(|(a, _)| a).collect())
    }

    /// 8-byte blocks that differ between `self` (as read) and `new` (over their
    /// common length). Errors if any change lies outside [`WRITABLE`].
    pub fn changed_blocks(&self, new: &Image) -> Result<Vec<(u16, [u8; BLOCK])>, PlanError> {
        let mut out = Vec::new();
        for addr in (0..self.0.len().min(new.0.len())).step_by(BLOCK) {
            let (a, b) = (&self.0[addr..addr + BLOCK], &new.0[addr..addr + BLOCK]);
            if a == b {
                continue;
            }
            let a16 = addr as u16;
            if !mem::writable(a16, BLOCK) {
                return Err(PlanError::Protected { addr: a16, len: BLOCK });
            }
            out.push((a16, b.try_into().unwrap()));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dpi;

    /// Image as the official driver would write it for config.ini [Config0] defaults
    /// (built by hand from FUN_0042ddc0, PID 1E01 path).
    fn sample() -> Image {
        let mut b = vec![0u8; IMAGE_LEN];
        b[0..8].copy_from_slice(&[0x5A, 0x03, 0xA5, 0x01, 0x1E, 0xFA, 0x30, 0x00]);
        // pos1..8: left, middle, right, forward, back, DPI loop, LED loop, LED on/off; react 1/1
        b[0x08..0x10].copy_from_slice(&[0x61, 0x62, 0x63, 0x65, 0x64, 0x66, 0x75, 0x70]);
        // pos9 profile loop; DPI codes 800,1200,1600,1800,2000,3200 = 4,6,8,9,10,13 -> none >15
        b[0x10..0x18].copy_from_slice(&[0x76, 0, 0, 0x00, 0x08, 0x46, 0x89, 0xAD]);
        b[0x18..0x20].copy_from_slice(&[0x10, 0x3F, 0x00, 0x00, 0x92, 0xFF, 0x01, 0x00]);
        b[0x3F] = 0x40;
        Image(b)
    }

    #[test]
    fn header_and_plausible() {
        let img = sample();
        let h = img.header();
        assert!(h.magic_ok);
        assert_eq!((h.vid, h.pid), (0x30FA, 0x1E01));
        assert!(img.plausible());
        let mut bad = img.clone();
        bad.0[5] = 0;
        assert!(!bad.plausible());
    }

    #[test]
    fn decode_sample() {
        let s = sample().settings();
        assert_eq!(s.buttons[0][0], Button { code: 1, react_en: true, react_type: 1 });
        assert_eq!(s.buttons[0][8].code, 0x16);
        let dpis: Vec<u16> = s.dpi_codes.iter().map(|c| dpi::dpi_of(*c).unwrap()).collect();
        assert_eq!(dpis, [800, 1200, 1600, 1800, 2000, 3200]);
        assert_eq!(s.dpi_enabled, [true; 6]);
        assert_eq!(polling_hz(s.polling), Some(500));
        assert_eq!(s.led.mode, 1);
        assert_eq!(s.led.speed, 2);
        assert_eq!(s.led.brightness, 4);
        assert_eq!(s.led.cycle_mask, 0x7F);
    }

    #[test]
    fn identity_round_trip_keeps_every_byte() {
        // Random-ish bytes everywhere: decode -> encode must not change a single bit.
        let mut b = vec![0u8; IMAGE_LEN];
        let mut x = 0x1234_5678u32;
        for v in b.iter_mut() {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            *v = x as u8;
        }
        let img = Image(b);
        let again = img.with_settings(&img.settings());
        assert_eq!(img, again);
        assert!(img.changed_blocks(&again).unwrap().is_empty());
    }

    #[test]
    fn high_dpi_codes_use_bit4_mask() {
        let img = sample();
        let mut s = img.settings();
        s.dpi_codes[5] = dpi::code_of(12800).unwrap(); // 24 = 0b11000
        s.dpi_codes[0] = dpi::code_of(5600).unwrap(); // 16
        let new = img.with_settings(&s);
        assert_eq!(new.0[0x13], 0b10_0001);
        assert_eq!(new.0[0x15] >> 4, 0);
        assert_eq!(new.0[0x17] & 0xF, 8);
        assert_eq!(new.settings().dpi_codes[5], 24);
        let blocks = img.changed_blocks(&new).unwrap();
        assert_eq!(blocks.iter().map(|(a, _)| *a).collect::<Vec<_>>(), [0x10]);
    }

    #[test]
    fn edits_touch_only_their_blocks() {
        let img = sample();
        let mut s = img.settings();
        s.buttons[0][3].code = 0x0B; // forward -> DPI+
        s.polling = polling_raw(1000).unwrap();
        s.led.brightness = 7;
        let new = img.with_settings(&s);
        let addrs: Vec<u16> = img.changed_blocks(&new).unwrap().iter().map(|(a, _)| *a).collect();
        assert_eq!(addrs, [0x08, 0x18, 0x38]);
        assert_eq!(new.0[0x0B], 0x6B);
        assert_eq!(new.0[0x1E], 0);
        assert_eq!(new.0[0x3F], 0x70);
    }

    #[test]
    fn protected_change_is_refused() {
        let img = sample();
        let mut new = img.clone();
        new.0[0x03] ^= 1;
        assert!(img.changed_blocks(&new).is_err());
        let mut new = img.clone();
        new.0[0x98] ^= 1;
        assert!(img.changed_blocks(&new).is_err());
    }

    /// First 0xA0 bytes read from a real T-50 (PID 1440), 2026-11-25.
    const REAL: [u8; IMAGE_LEN] = [
        0x5A, 0x03, 0xA5, 0x40, 0x14, 0xFA, 0x30, 0x00, 0x61, 0x62, 0x63, 0x65, 0x64, 0xA6, 0x6F, 0x6F, //
        0x67, 0x00, 0x00, 0x24, 0x08, 0x5E, 0x85, 0xE8, 0x10, 0x3F, 0x08, 0x00, 0x87, 0xFF, 0x00, 0x00, //
        0x0F, 0x10, 0xFF, 0xFF, 0x8F, 0x00, 0x00, 0xFF, 0x8F, 0xFF, 0x00, 0xBF, 0x0F, 0xFF, 0xF0, 0xF0, //
        0x0F, 0x0F, 0xFF, 0x7F, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00, 0x8F, 0x00, //
        0xA0, 0x00, 0x00, 0x23, 0x61, 0x62, 0x63, 0x65, 0x64, 0x66, 0x75, 0x70, 0x6D, 0x00, 0x00, 0x00, //
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, //
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x08, 0x04, //
        0x10, 0x04, 0x18, 0x04, 0x20, 0x04, 0x00, 0x71, 0x00, 0x28, 0x04, 0xA0, 0x0F, 0x0D, 0x01, 0x00, //
        0x00, 0x18, 0x94, 0x09, 0x49, 0x14, 0x78, 0x4D, 0x09, 0x05, 0x14, 0x14, 0x14, 0x05, 0x00, 0x00, //
        0x00, 0x3D, 0x07, 0x07, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, //
    ];

    #[test]
    fn real_device_dump() {
        let img = Image::new(REAL.to_vec()).unwrap();
        assert!(img.plausible());
        assert_eq!(img.header().pid, 0x1440);
        let s = img.settings();
        let dpis: Vec<u16> = s.dpi_codes.iter().map(|c| dpi::dpi_of(*c).unwrap()).collect();
        assert_eq!(dpis, [1000, 4000, 12800, 1000, 4000, 12800]);
        assert_eq!(s.dpi_level, 0);
        assert_eq!(polling_hz(s.polling), Some(1000));
        assert_eq!(s.dpi_colors[0], [15, 0, 15], "stage 1 green");
        assert_eq!(s.dpi_colors[1], [15, 15, 0], "stage 2 blue");
        assert_eq!(s.dpi_colors[2], [0, 15, 15], "stage 3 red");
        let codes: Vec<u8> = s.buttons[0].iter().map(|b| b.code).collect();
        assert_eq!(codes, [1, 2, 3, 5, 4, 6, 0x0F, 0x0F, 7, 0, 0, 0]);
        let l1: Vec<u8> = img.layer_buttons(1).iter().map(|b| b.code).collect();
        assert_eq!(l1, [1, 2, 3, 5, 4, 6, 0x15, 0x10, 0x0D, 0, 0, 0]);
        assert!(img.layer_buttons(2).iter().all(|b| b.code == 0));
        assert!(img.key_action(0, 7).is_none(), "settings-only image has no key table");
        assert_eq!(img.with_settings(&s), img);
    }

    #[test]
    fn rebase_keeps_device_side_changes() {
        let img = Image::new(REAL.to_vec()).unwrap();
        let base = img.settings();
        let mut edit = base;
        edit.polling = 1; // user edit
        edit.dpi_codes[2] = 8;
        let mut fresh = base;
        fresh.dpi_level = 2; // DPI button pressed on the mouse meanwhile
        let merged = edit.rebase(&base, &fresh);
        assert_eq!(merged.polling, 1);
        assert_eq!(merged.dpi_codes[2], 8);
        assert_eq!(merged.dpi_level, 2);
        assert_eq!(base.rebase(&base, &fresh), fresh, "no edits = fresh");
    }

    /// REAL settings area + the layer-1 key-action bytes of the same dump (EDIT_LEN).
    fn real_edit() -> Image {
        let mut b = REAL.to_vec();
        b.resize(EDIT_LEN, 0);
        b[0xDC..0xE6].copy_from_slice(&[0x00, 0x00, 0xFF, 0xB5, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00]);
        b[0xE6..0xF0].copy_from_slice(&[0x00, 0x00, 0xFF, 0xCD, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00]);
        Image::new(b).unwrap()
    }

    #[test]
    fn media_binding_writes_code_and_entry() {
        let img = real_edit();
        let s = img.settings();
        let acts = s.actions.unwrap();
        assert_eq!(acts[0][6].consumer(), 0xB5, "button 7 next track");
        assert_eq!(acts[0][7].consumer(), 0xCD, "button 8 play/pause");
        assert_eq!(img.with_settings(&s), img, "identity incl. table");

        // Button 9 (show desktop) -> media volume +; button 7 -> previous track.
        let mut e = s;
        e.buttons[0][8].code = keytable::MEDIA_CODE;
        let mut a = acts;
        a[0][8] = KeyAction::media(0xE9, a[0][8]);
        a[0][6] = KeyAction::media(0xB6, a[0][6]);
        e.actions = Some(a);
        let new = img.with_settings(&e);
        assert_eq!(new.0[0x10] & 0x1F, 0x0F);
        assert_eq!(new.key_action(0, 9).unwrap().0, [0, 0, 0xFF, 0xE9, 0, 0, 0x04, 0, 0, 0]);
        assert_eq!(new.key_action(0, 7).unwrap().consumer(), 0xB6);
        assert_eq!(new.key_action(0, 8).unwrap().consumer(), 0xCD, "neighbour untouched");
        let blocks: Vec<u16> = img.changed_blocks(&new).unwrap().iter().map(|(a, _)| *a).collect();
        // 0x10 (button 9 code); button 7 entry: only byte 0xDF changes (block 0xD8);
        // button 9 entry 0xF0..0xFA: bytes 0xF2, 0xF3, 0xF6 change (block 0xF0).
        assert_eq!(blocks, [0x10, 0xD8, 0xF0]);
    }

    #[test]
    fn group_b_edits_its_own_layer_and_entries() {
        let img = real_edit();
        let s = img.settings();
        let b_codes: Vec<u8> = s.buttons[1].iter().map(|b| b.code).collect();
        assert_eq!(b_codes, [1, 2, 3, 5, 4, 6, 0x15, 0x10, 0x0D, 0, 0, 0], "group B = layer at 0x44");
        // Group B button 6 -> media play/pause: byte 0x49 and the entry at 0x12C + 5 * 10.
        let mut e = s;
        e.buttons[1][5].code = keytable::MEDIA_CODE;
        let mut a = e.actions.unwrap();
        a[1][5] = KeyAction::media(0xCD, a[1][5]);
        e.actions = Some(a);
        let new = img.with_settings(&e);
        assert_eq!(new.0[0x49] & 0x1F, 0x0F);
        assert_eq!(new.0[0x0D], img.0[0x0D], "group A button 6 untouched");
        assert_eq!(new.key_action(1, 6).unwrap().consumer(), 0xCD);
        let blocks: Vec<u16> = img.changed_blocks(&new).unwrap().iter().map(|(a, _)| *a).collect();
        assert_eq!(blocks, [0x48, 0x160], "0x15E..0x168: bytes 0x160..0x165 change");
        assert_eq!(img.touched_blocks(&s, &e).unwrap(), blocks);
    }

    #[test]
    fn legacy_edit_backups_still_load() {
        let mut b = REAL.to_vec();
        b.resize(LEGACY_EDIT_LEN, 0);
        let img = Image::new(b).unwrap();
        assert!(img.settings().actions.is_none(), "group B entries missing: table never written");
    }

    #[test]
    fn settings_only_image_never_touches_table() {
        let small = Image::new(REAL.to_vec()).unwrap();
        assert!(small.settings().actions.is_none());
        let full = real_edit();
        // Settings from a small image (no actions) applied to an edit image: table stays.
        let mut s = small.settings();
        s.polling = 1;
        let new = full.with_settings(&s);
        assert_eq!(new.key_action(0, 7), full.key_action(0, 7));
        // Rebase with an edit lacking actions keeps the fresh table.
        let merged = s.rebase(&small.settings(), &full.settings());
        assert_eq!(merged.actions, full.settings().actions);
        assert_eq!(merged.polling, 1);
    }

    #[test]
    fn led_effects() {
        // Real dump: 18[4] = 0x87 (mode 0, speed 7), brightness 0 -> off.
        let s = Image::new(REAL.to_vec()).unwrap().settings();
        assert!(s.led.is_off());
        assert_eq!(s.led.effect(), None);
        let mut led = s.led;
        led.set_effect(Some(1));
        assert_eq!((led.mode, led.flag, led.speed, led.brightness), (1, false, 2, 4), "on from off: official defaults");
        led.speed = 5;
        led.set_effect(Some(12));
        assert_eq!((led.mode, led.flag, led.speed), (1, true, 5), "button response = mode 1 + flag, speed kept");
        assert_eq!(led.effect(), Some(12));
        led.set_effect(Some(9));
        assert_eq!((led.mode, led.flag, led.effect()), (9, false, Some(9)));
        led.set_effect(None);
        assert_eq!((led.mode, led.speed, led.flag), (9, 7, false), "off keeps mode, like the official driver");
        // Encoded bytes: mode 9 = 0b1001 -> 18[4] bits 4-6 = 1, 30[3] bit 7 = 1.
        let mut e = s;
        e.led = led;
        e.led.set_effect(Some(9));
        let img = Image::new(REAL.to_vec()).unwrap().with_settings(&e);
        assert_eq!(img.0[0x1C], 0x80 | 1 << 4 | 2);
        assert_eq!(img.0[0x33] >> 7, 1);
        assert_eq!(img.0[0x3F] >> 4, 4);
        assert_eq!(EFFECTS[12], "Button response");
    }

    #[test]
    fn led_direction_symmetry() {
        let img = Image::new(REAL.to_vec()).unwrap();
        let s = img.settings();
        assert_eq!((s.led.direction, s.led.symmetry), (0, false), "real 38[2] = 05");
        let mut e = s;
        e.led.direction = 2;
        e.led.symmetry = true;
        let new = img.with_settings(&e);
        assert_eq!(new.0[0x3A], 0x40 | 0x20 | 0x05, "level nibble 5 kept");
        assert_eq!(img.changed_blocks(&new).unwrap().iter().map(|(a, _)| *a).collect::<Vec<_>>(), [0x38]);
        assert_eq!(Led::directions(3), &[0, 1, 2, 3]);
        assert_eq!(Led::directions(7), &[0, 1]);
        assert!(Led::directions(2).is_empty());
        assert!(Led::uses_brightness(2) && !Led::uses_brightness(6));
        assert!(!Led::uses_speed(2) && Led::uses_speed(0));
    }

    /// Mirrors `Mouse::write_settings`: re-read header + touched blocks, replay, write.
    #[test]
    fn targeted_write_plan() {
        let shown = real_edit(); // what the app displayed
        let base = shown.settings();
        let mut edit = base;
        edit.polling = 1;
        edit.led.set_effect(Some(9)); // 18[4], 30[3] bit 7, 38[7]
        let touched = shown.touched_blocks(&base, &edit).unwrap();
        assert_eq!(touched, [0x18, 0x30, 0x38]);

        // Meanwhile the DPI button moved the active stage on the mouse (block 0x18).
        let mut device = shown.clone();
        device.0[0x18] = 0x13;
        let mut fresh = shown.clone();
        for a in std::iter::once(0u16).chain(touched.iter().copied()) {
            let a = a as usize;
            fresh.0[a..a + 8].copy_from_slice(&device.0[a..a + 8]);
        }
        let after = fresh.with_settings(&edit.rebase(&base, &fresh.settings()));
        let changes = fresh.changed_blocks(&after).unwrap();
        assert!(changes.iter().all(|(a, _)| touched.contains(a)), "never writes a block it did not re-read");
        let s = after.settings();
        assert_eq!(s.dpi_level, 3, "device-side stage change kept");
        assert_eq!(s.polling, 1);
        assert_eq!(s.led.effect(), Some(9));
        // No edits: nothing touched.
        assert!(shown.touched_blocks(&base, &base).unwrap().is_empty());
    }

    #[test]
    fn layer_addresses() {
        assert_eq!(layer_button_addr(1, 1), 0x44);
        assert_eq!(layer_button_addr(1, 12), 0x4F);
        assert_eq!(layer_button_addr(2, 12), 0x5B);
        assert_eq!(layer_button_addr(3, 1), 0x60);
        assert_eq!(layer_button_addr(3, 12), 0x6B);
    }

    #[test]
    fn colours() {
        assert_eq!(nibble_to_channel(0), 255);
        assert_eq!(nibble_to_channel(15), 0);
        assert_eq!(channel_to_nibble(0x88), 7);
        for n in 0..16 {
            assert_eq!(channel_to_nibble(nibble_to_channel(n)), n);
        }
        let img = sample();
        let mut s = img.settings();
        s.dpi_colors[5] = [1, 2, 3];
        s.user_colors[0] = [0xA, 0xB, 0xC];
        let new = img.with_settings(&s);
        assert_eq!(new.0[0x2F] & 0xF, 1);
        assert_eq!(new.0[0x30] & 0xF, 2);
        assert_eq!(new.0[0x31] & 0xF, 3);
        assert_eq!(new.0[0x20] >> 4, 0xA);
        assert_eq!(new.settings().dpi_colors[5], [1, 2, 3]);
    }

    #[test]
    fn button_addresses() {
        assert_eq!(button_addr(1), 0x08);
        assert_eq!(button_addr(8), 0x0F);
        assert_eq!(button_addr(9), 0x10);
        assert_eq!(button_addr(12), 0x3D);
    }
}
