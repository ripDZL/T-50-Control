//! Key-action table: payloads for buttons whose code needs one
//! (0x0D/0x0E key/shortcut, 0x0F media, 0x1E/0x1F macro).
//!
//! Official `FUN_0042ddc0`: 10-byte entries at `0xA0 + layer * 0x8C + pos * 10`
//! (pos 0 = hardware position 1, 14 slots per layer, 4 layers = 0x230 bytes).

pub const ADDR: usize = 0xA0;
pub const ENTRY: usize = 10;
pub const SLOTS: usize = 14;
pub const LAYER_STRIDE: usize = SLOTS * ENTRY;
pub const LEN: usize = 4 * LAYER_STRIDE;

/// Memory address of the entry for `layer` (0..4) and hardware position `pos` (1..=14).
pub fn entry_addr(layer: usize, pos: usize) -> usize {
    assert!(layer < 4 && (1..=SLOTS).contains(&pos));
    ADDR + layer * LAYER_STRIDE + (pos - 1) * ENTRY
}

/// HID consumer usages the official UI offers (`FUN_004283f0`, UI media index 0..=10).
pub const MEDIA: &[(u16, &str)] = &[
    (0x223, "Web home"),
    (0x183, "Media player"),
    (0x18A, "Mail"),
    (0x0E9, "Volume +"),
    (0x0EA, "Volume -"),
    (0x0B6, "Previous track"),
    (0x0B5, "Next track"),
    (0x0E2, "Mute"),
    (0x0CD, "Play / pause"),
    (0x192, "Calculator"),
    (0x0B7, "Stop"),
];

pub fn media_label(usage: u16) -> Option<&'static str> {
    MEDIA.iter().find(|(u, _)| *u == usage).map(|(_, l)| *l)
}

/// Lookup by name (case-insensitive, spaces / `/` ignored): "next track", "volume+", "playpause".
pub fn media_parse(name: &str) -> Option<u16> {
    let norm = |s: &str| s.chars().filter(|c| !matches!(c, ' ' | '/' | '_')).collect::<String>().to_ascii_lowercase();
    let want = norm(name);
    MEDIA.iter().find(|(_, l)| norm(l) == want).map(|(u, _)| *u)
}

/// Button code that reads its media usage from the key-action entry.
pub const MEDIA_CODE: u8 = 0x0F;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyAction(pub [u8; ENTRY]);

impl KeyAction {
    pub const EMPTY: KeyAction = KeyAction([0; ENTRY]);

    /// Entry for a media button, as the official driver writes it (`FUN_0042ddc0`;
    /// matches the real dump `00 00 FF B5 00 00 04 00 00 00` for Next track):
    /// no key (`FF`), consumer usage, macro pointer kept from `prev` (0x400 if none).
    pub fn media(usage: u16, prev: KeyAction) -> KeyAction {
        let addr = if prev.macro_addr() != 0 { prev.macro_addr() } else { 0x400 };
        let [u_lo, u_hi] = usage.to_le_bytes();
        let [a_lo, a_hi] = addr.to_le_bytes();
        KeyAction([prev.0[0], 0, 0xFF, u_lo, u_hi, a_lo, a_hi & 0x3F, 0, 0, 0])
    }

    /// Byte 2: key (Windows VK code via official `FUN_00428ad0`).
    pub fn key(&self) -> u8 {
        self.0[2]
    }
    /// Bytes 3..4: HID consumer usage for media buttons.
    pub fn consumer(&self) -> u16 {
        u16::from_le_bytes([self.0[3], self.0[4]])
    }
    /// Bytes 5..6 (low 14 bits): macro data address.
    pub fn macro_addr(&self) -> u16 {
        u16::from_le_bytes([self.0[5], self.0[6] & 0x3F])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geometry() {
        assert_eq!(LEN, 0x230);
        assert_eq!(entry_addr(0, 1), 0xA0);
        assert_eq!(entry_addr(0, 7), 0xA0 + 60);
        assert_eq!(entry_addr(1, 1), 0xA0 + 0x8C);
        assert_eq!(entry_addr(3, 14) + ENTRY, ADDR + LEN);
    }

    #[test]
    fn media_entry_matches_official() {
        let real_next = KeyAction([0x00, 0x00, 0xFF, 0xB5, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00]);
        assert_eq!(KeyAction::media(0xB5, KeyAction::EMPTY), real_next);
        assert_eq!(KeyAction::media(0xB5, real_next), real_next);
        let play = KeyAction::media(0xCD, real_next);
        assert_eq!(play.0, [0x00, 0x00, 0xFF, 0xCD, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00]);
        assert_eq!(KeyAction::media(0x223, KeyAction::EMPTY).consumer(), 0x223);
    }

    #[test]
    fn media_names() {
        assert_eq!(media_parse("next track"), Some(0xB5));
        assert_eq!(media_parse("Play/Pause"), Some(0xCD));
        assert_eq!(media_parse("volume+"), Some(0xE9));
        assert_eq!(media_parse("nope"), None);
    }

    #[test]
    fn fields() {
        let k = KeyAction([0x07, 0x81, 0x00, 0xE9, 0x00, 0x08, 0x04, 0x00, 0x00, 0x00]);
        assert_eq!(k.consumer(), 0xE9);
        assert_eq!(media_label(k.consumer()), Some("Volume +"));
        assert_eq!(k.macro_addr(), 0x408);
    }
}
