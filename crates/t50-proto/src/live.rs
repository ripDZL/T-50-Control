//! Live (RAM-only) lighting commands. These are what the official software sends
//! for previews and from its hidden music-lighting page (`FUN_004715d0`); nothing
//! here writes flash. [`crate::mem::apply_plan`] reloads the saved lighting.

use crate::image::Led;
use crate::mem::Frame;
use crate::REPORT_ID;

/// Live lighting state (`FUN_00470e70`, `FUN_004453d0`).
pub const CMD_LED: u8 = 0x13;
/// Live colour of one DPI stage (`FUN_004451d0`, `FUN_00470ba0`).
pub const CMD_DPI_COLOR: u8 = 0x14;
/// 10-bit LED mask with every LED on (official calls use `0x3FFF`, of which 10 bits are sent).
pub const ALL_LEDS: u16 = 0x3FF;
/// Value the official software puts in the level nibble (`DAT_006542e4 = 5`).
pub const DEFAULT_LEVEL: u8 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveLed {
    /// 7-bit colours-in-cycle mask.
    pub cycle_mask: u8,
    /// Firmware mode 0..=15 (0-11 = official effects, 13 used only by the music page).
    pub mode: u8,
    pub flag: bool,
    /// 0..=7 (7 = off).
    pub speed: u8,
    /// 0..=3.
    pub direction: u8,
    pub symmetry: bool,
    /// Byte 4 low nibble. Saved as `38[2]` low nibble; the music page sweeps it with
    /// mode 6 like a level meter. Meaning not confirmed.
    pub level: u8,
    /// 0..=7.
    pub brightness: u8,
    /// 10-bit LED mask (music page: `3FF` all, `3EB` some off). Bit order not confirmed.
    pub leds: u16,
}

impl LiveLed {
    /// The saved lighting, as the official software re-sends it after a DPI sync (`FUN_0041a660`).
    pub fn from_saved(led: &Led, level: u8) -> LiveLed {
        LiveLed {
            cycle_mask: led.cycle_mask,
            mode: led.mode,
            flag: led.flag,
            speed: led.speed,
            direction: led.direction,
            symmetry: led.symmetry,
            level,
            brightness: led.brightness,
            leds: ALL_LEDS,
        }
    }

    /// Solid colour canvas: "Light on" (mode 2) shows the active DPI stage colour,
    /// which [`dpi_color_frame`] changes live (official music mode 3 does exactly this).
    pub fn solid(brightness: u8) -> LiveLed {
        LiveLed {
            cycle_mask: 0,
            mode: 2,
            flag: false,
            speed: 1,
            direction: 1,
            symmetry: false,
            level: DEFAULT_LEVEL,
            brightness,
            leds: ALL_LEDS,
        }
    }

    /// `07 13 80|cycle 80|mode<<4|flag<<3|speed dir<<4|sym<<6|level bright mode3<<7|leds_hi leds_lo`.
    pub fn frame(&self) -> Frame {
        [
            REPORT_ID,
            CMD_LED,
            0x80 | (self.cycle_mask & 0x7F),
            0x80 | (self.mode & 7) << 4 | (self.flag as u8) << 3 | (self.speed & 7),
            (self.direction & 3) << 4 | (self.symmetry as u8) << 6 | (self.level & 0xF),
            self.brightness & 7,
            ((self.mode >> 3) & 1) << 7 | ((self.leds >> 8) & 3) as u8,
            (self.leds & 0xFF) as u8,
        ]
    }
}

/// `07 14 stage<<5|G R<<4|B 00 00 00 00`; nibbles inverted (0 = full, 15 = off).
pub fn dpi_color_frame(stage: u8, nibbles: [u8; 3]) -> Frame {
    let [r, g, b] = nibbles.map(|n| n & 0xF);
    [REPORT_ID, CMD_DPI_COLOR, (stage & 7) << 5 | g, r << 4 | b, 0, 0, 0, 0]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Official music mode 1: `FUN_00470e70(this, 0, 1, 2, 1, 1, 1, 1, 5, 7, 0, 0x3fff, 0)`.
    #[test]
    fn music_mode_1_frame() {
        let f = LiveLed {
            cycle_mask: 0,
            mode: 2,
            flag: false,
            speed: 1,
            direction: 1,
            symmetry: false,
            level: 5,
            brightness: 7,
            leds: 0x3FF,
        }
        .frame();
        assert_eq!(f, [0x07, 0x13, 0x80, 0xA1, 0x15, 0x07, 0x03, 0xFF]);
        assert_eq!(LiveLed::solid(7).frame(), f);
    }

    /// Official music mode 3, hidden mode 13: `FUN_00470e70(this, 0x7f, 1, 0xd, 2, 1, 1, 0, 5, 0, 0, 0x3feb, 0)`.
    #[test]
    fn hidden_mode_13_frame() {
        let f = LiveLed {
            cycle_mask: 0x7F,
            mode: 13,
            flag: false,
            speed: 2,
            direction: 0,
            symmetry: false,
            level: 5,
            brightness: 0,
            leds: 0x3EB,
        }
        .frame();
        assert_eq!(f, [0x07, 0x13, 0xFF, 0xD2, 0x05, 0x00, 0x83, 0xEB]);
    }

    /// Official `FUN_00470ba0` step 0: stage colour R0 G15 B15 (red).
    #[test]
    fn dpi_colour_frame() {
        assert_eq!(dpi_color_frame(2, [0, 15, 15]), [0x07, 0x14, 0x4F, 0x0F, 0, 0, 0, 0]);
    }

    #[test]
    fn saved_lighting_as_live() {
        let led = Led { mode: 9, flag: false, speed: 2, brightness: 4, cycle_mask: 0x7F, direction: 1, symmetry: true };
        let f = LiveLed::from_saved(&led, 5).frame();
        assert_eq!(f, [0x07, 0x13, 0xFF, 0x80 | 1 << 4 | 2, 0x10 | 0x40 | 5, 4, 0x80 | 3, 0xFF]);
    }
}
