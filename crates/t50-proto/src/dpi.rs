//! DPI sensor codes (5-bit) <-> DPI values.
//!
//! Official UI slider uses `.data 0x64e06c` (index -> code); code -> DPI from `FUN_00421670`.

/// (sensor code, DPI) in slider order. Code 11 is skipped by the official UI.
pub const TABLE: [(u8, u16); 23] = [
    (1, 200),
    (2, 400),
    (3, 600),
    (4, 800),
    (5, 1000),
    (6, 1200),
    (7, 1400),
    (8, 1600),
    (9, 1800),
    (10, 2000),
    (12, 2400),
    (13, 3200),
    (14, 4000),
    (15, 4800),
    (16, 5600),
    (17, 6400),
    (18, 7200),
    (19, 8000),
    (20, 8800),
    (21, 9600),
    (22, 10400),
    (23, 11200),
    (24, 12800),
];

pub fn dpi_of(code: u8) -> Option<u16> {
    TABLE.iter().find(|(c, _)| *c == code).map(|(_, d)| *d)
}

pub fn code_of(dpi: u16) -> Option<u8> {
    TABLE.iter().find(|(_, d)| *d == dpi).map(|(c, _)| *c)
}

/// Nearest supported DPI value.
pub fn nearest(dpi: u16) -> u16 {
    TABLE.iter().map(|(_, d)| *d).min_by_key(|d| (*d as i32 - dpi as i32).abs()).unwrap_or(800)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        for (c, d) in TABLE {
            assert_eq!(dpi_of(c), Some(d));
            assert_eq!(code_of(d), Some(c));
            assert!(c < 32, "fits 5 bits");
        }
        assert_eq!(dpi_of(11), None);
        assert_eq!(nearest(2300), 2400);
    }
}
