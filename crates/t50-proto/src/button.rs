//! Button byte: `code | react_en << 5 | react_type << 6` (official `FUN_0042ddc0`).

/// Firmware button function codes. `assignable` = no payload elsewhere in memory,
/// so the code alone fully defines the function.
pub const CODES: &[(u8, &str, bool)] = &[
    (0x00, "Disabled", true),
    (0x01, "Left click", true),
    (0x02, "Middle click", true),
    (0x03, "Right click", true),
    (0x04, "Back", true),
    (0x05, "Forward", true),
    (0x06, "DPI loop", true),
    (0x07, "Show desktop", true),
    (0x08, "Double click", true),
    (0x09, "Rapid fire", true),
    (0x0A, "Unknown 0A", false),
    (0x0B, "DPI +", true),
    (0x0C, "DPI -", true),
    (0x0D, "Key / shortcut", false),
    (0x0E, "Key / shortcut", false),
    (0x0F, "Media key", false),
    (0x10, "LED on/off", true),
    (0x14, "Software fire", false),
    (0x15, "LED mode loop", true),
    (0x16, "Profile loop", true),
    (0x17, "Profile 1", true),
    (0x18, "Profile 2", true),
    (0x19, "Profile 3", true),
    (0x1A, "Profile 4", true),
    (0x1B, "Unknown 1B", false),
    (0x1C, "Unknown 1C", false),
    (0x1E, "Macro", false),
    (0x1F, "Macro", false),
];

pub fn label(code: u8) -> &'static str {
    CODES.iter().find(|(c, _, _)| *c == code).map(|(_, l, _)| *l).unwrap_or("Unknown")
}

pub fn assignable(code: u8) -> bool {
    CODES.iter().any(|(c, _, a)| *c == code && *a)
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, ' ' | '_' | '/')).collect::<String>().to_ascii_lowercase()
}

/// Lookup by CLI name (case-insensitive, spaces ignored), e.g. "forward", "dpi+".
/// Only assignable codes resolve.
pub fn parse(name: &str) -> Option<u8> {
    let want = norm(name);
    let alias = match want.as_str() {
        "left" => Some(0x01),
        "middle" => Some(0x02),
        "right" => Some(0x03),
        "none" | "off" => Some(0x00),
        "dpiup" => Some(0x0B),
        "dpidown" => Some(0x0C),
        _ => None,
    };
    alias.or_else(|| CODES.iter().filter(|(_, _, a)| *a).find(|(_, l, _)| norm(l) == want).map(|(c, _, _)| *c))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Button {
    pub code: u8,
    pub react_en: bool,
    pub react_type: u8,
}

impl Button {
    pub fn decode(b: u8) -> Self {
        Button { code: b & 0x1F, react_en: b & 0x20 != 0, react_type: b >> 6 }
    }
    pub fn encode(self) -> u8 {
        (self.code & 0x1F) | (self.react_en as u8) << 5 | (self.react_type & 3) << 6
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_round_trip() {
        for b in 0..=255u8 {
            assert_eq!(Button::decode(b).encode(), b);
        }
        assert_eq!(Button { code: 1, react_en: true, react_type: 1 }.encode(), 0x61);
    }

    #[test]
    fn names() {
        assert_eq!(parse("forward"), Some(0x05));
        assert_eq!(parse("DPI+"), Some(0x0B));
        assert_eq!(parse("dpi-"), Some(0x0C));
        assert_eq!(parse("Left"), Some(0x01));
        assert_eq!(parse("profile 2"), Some(0x18));
        assert_eq!(parse("macro"), None, "payload codes are not assignable");
        assert_eq!(label(0x16), "Profile loop");
    }
}
