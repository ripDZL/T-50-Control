//! Config-memory access over feature report 7, command 0x18.
//!
//! Frame: `07 18 flags index addrLo addrHi data last` (official `FUN_00436600`).
//! Sequences mirror the official driver byte for byte, including its sleeps.

use crate::{FEATURE_LEN, REPORT_ID};
use std::ops::Range;

pub const CMD_MEM: u8 = 0x18;

/// Flag bits in byte 2 of a 0x18 frame.
pub mod flag {
    pub const ACTIVE: u8 = 0x01;
    pub const STAGE: u8 = 0x02;
    pub const READ: u8 = 0x04;
    pub const COMMIT: u8 = 0x08;
    pub const APPLY: u8 = 0x10;
}

/// Largest block the official driver moves in one sequence.
pub const BLOCK: usize = 8;

/// Addresses this crate will ever generate write plans for: settings 0x08..0x40,
/// group B's buttons 0x40..0x50 (block 0x40 starts with the `A0 00 00 23` prefix
/// the official driver writes there, rewritten unchanged) and the key-action
/// entries of groups A and B (0xA0..0x1B8). All of these are blocks the official
/// driver rewrites on every save. Header (0x00..0x08, holds VID/PID), layers 3-4,
/// macro pointers, USB string and macro data stay untouched.
pub const WRITABLE: [Range<u16>; 2] = [0x08..0x50, 0xA0..0x1B8];

/// The whole span `addr..addr+len` lies inside one [`WRITABLE`] range.
pub fn writable(addr: u16, len: usize) -> bool {
    let end = addr as usize + len;
    WRITABLE.iter().any(|r| addr >= r.start && end <= r.end as usize)
}

pub type Frame = [u8; FEATURE_LEN];

/// One transport action. `Get { slot }` = `GetFeature(7)` whose reply byte 1
/// is result byte `slot` of the plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Set(Frame),
    Get { slot: usize },
    Sleep(u32),
}

pub fn frame(flags: u8, index: u8, addr: u16, data: u8, last: u8) -> Frame {
    let [lo, hi] = addr.to_le_bytes();
    [REPORT_ID, CMD_MEM, flags, index, lo, hi, data, last]
}

fn idle(addr: u16) -> Frame {
    frame(0, 0, addr, 0, 0)
}

/// Read `len` (1..=8) bytes at `addr` (official `FUN_00425ae0` + `FUN_00439a90`).
pub fn read_plan(addr: u16, len: usize) -> Vec<Step> {
    assert!((1..=BLOCK).contains(&len), "block length 1..=8");
    let last = (len - 1) as u8;
    let mut s = Vec::with_capacity(len * 5 + 4);
    for i in 0..len {
        s.push(Step::Set(frame(flag::STAGE | flag::ACTIVE, i as u8, addr, 0, last)));
        s.push(Step::Sleep(2));
    }
    s.push(Step::Sleep(2));
    s.push(Step::Set(idle(addr)));
    for i in 0..len {
        s.push(Step::Set(frame(flag::READ | flag::ACTIVE, i as u8, addr, 0, last)));
        s.push(Step::Sleep(2));
        s.push(Step::Get { slot: i });
    }
    s.push(Step::Sleep(2));
    s.push(Step::Set(idle(0)));
    s
}

#[derive(Debug, PartialEq, Eq)]
pub enum PlanError {
    Length(usize),
    Protected { addr: u16, len: usize },
}

impl std::fmt::Display for PlanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlanError::Length(n) => write!(f, "block length {n} not in 1..=8"),
            PlanError::Protected { addr, len } => write!(f, "refusing write {addr:#06x}+{len}: outside the writable ranges"),
        }
    }
}

impl std::error::Error for PlanError {}

/// Write `data` (1..=8 bytes) at `addr` (official `FUN_00425bb0`). Refuses
/// anything outside [`WRITABLE`].
pub fn write_plan(addr: u16, data: &[u8]) -> Result<Vec<Step>, PlanError> {
    let len = data.len();
    if !(1..=BLOCK).contains(&len) {
        return Err(PlanError::Length(len));
    }
    if !writable(addr, len) {
        return Err(PlanError::Protected { addr, len });
    }
    let last = (len - 1) as u8;
    let mut s = Vec::with_capacity(len + 4);
    for (i, &b) in data.iter().enumerate() {
        s.push(Step::Set(frame(flag::STAGE | flag::ACTIVE, i as u8, addr, b, last)));
    }
    s.push(Step::Sleep(4));
    s.push(Step::Set(frame(flag::COMMIT | flag::ACTIVE, 0, addr, 0, last)));
    s.push(Step::Sleep(2));
    s.push(Step::Set(idle(addr)));
    Ok(s)
}

/// Make the mouse reload its config after writes (official `FUN_00425c60`).
pub fn apply_plan() -> Vec<Step> {
    vec![Step::Set(frame(flag::APPLY, 0, 0, 0, 0)), Step::Sleep(5), Step::Set(idle(0))]
}

/// Reply to a bare `GetFeature(7)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status(pub Frame);

impl Status {
    /// Macro memory ends at 0xFF8 instead of 0x7F8.
    pub fn large_memory(&self) -> bool {
        self.0[6] & 0x02 != 0
    }
    /// Active on-board profile 0..=3.
    pub fn profile(&self) -> u8 {
        (self.0[6] >> 2) & 3
    }
    pub fn macro_end(&self) -> u16 {
        if self.large_memory() {
            0xFF8
        } else {
            0x7F8
        }
    }
}

/// Input report 6 on the events collection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    ProfileChanged,
    /// Button assigned to a software macro; `key` = official index (`code + 0x10`).
    MacroKey { key: u8, released: bool },
    Other { code: u8 },
}

pub fn parse_event(report: &[u8]) -> Option<Event> {
    if report.len() < 3 || report[0] != crate::EVENT_REPORT_ID {
        return None;
    }
    let code = report[1];
    Some(match code {
        0x03 => Event::ProfileChanged,
        c if c >= 0xF0 => Event::MacroKey { key: c.wrapping_add(0x10), released: report[2] & 0x80 != 0 },
        c => Event::Other { code: c },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_layout() {
        assert_eq!(frame(0x03, 2, 0x0118, 0xAB, 7), [0x07, 0x18, 0x03, 0x02, 0x18, 0x01, 0xAB, 0x07]);
    }

    #[test]
    fn read_plan_matches_official() {
        let p = read_plan(0x18, 2);
        let want = vec![
            Step::Set([7, 0x18, 0x03, 0, 0x18, 0, 0, 1]),
            Step::Sleep(2),
            Step::Set([7, 0x18, 0x03, 1, 0x18, 0, 0, 1]),
            Step::Sleep(2),
            Step::Sleep(2),
            Step::Set([7, 0x18, 0x00, 0, 0x18, 0, 0, 0]),
            Step::Set([7, 0x18, 0x05, 0, 0x18, 0, 0, 1]),
            Step::Sleep(2),
            Step::Get { slot: 0 },
            Step::Set([7, 0x18, 0x05, 1, 0x18, 0, 0, 1]),
            Step::Sleep(2),
            Step::Get { slot: 1 },
            Step::Sleep(2),
            Step::Set([7, 0x18, 0, 0, 0, 0, 0, 0]),
        ];
        assert_eq!(p, want);
    }

    #[test]
    fn write_plan_matches_official() {
        let p = write_plan(0x08, &[0x61, 0x63]).unwrap();
        let want = vec![
            Step::Set([7, 0x18, 0x03, 0, 0x08, 0, 0x61, 1]),
            Step::Set([7, 0x18, 0x03, 1, 0x08, 0, 0x63, 1]),
            Step::Sleep(4),
            Step::Set([7, 0x18, 0x09, 0, 0x08, 0, 0, 1]),
            Step::Sleep(2),
            Step::Set([7, 0x18, 0x00, 0, 0x08, 0, 0, 0]),
        ];
        assert_eq!(p, want);
    }

    #[test]
    fn write_plan_refuses_protected() {
        assert!(matches!(write_plan(0x00, &[0; 8]), Err(PlanError::Protected { .. })));
        assert!(matches!(write_plan(0x01, &[0]), Err(PlanError::Protected { .. })));
        assert!(write_plan(0x40, &[0; 8]).is_ok(), "group B buttons 1-4");
        assert!(write_plan(0x48, &[0; 8]).is_ok(), "group B buttons 5-12");
        assert!(matches!(write_plan(0x50, &[0; 8]), Err(PlanError::Protected { .. })), "layer 3");
        assert!(matches!(write_plan(0x4C, &[0; 8]), Err(PlanError::Protected { .. })), "crosses into layer 3");
        assert!(matches!(write_plan(0x08, &[]), Err(PlanError::Length(0))));
        assert!(write_plan(0x38, &[0; 8]).is_ok());
        assert!(matches!(write_plan(0x6E, &[0; 2]), Err(PlanError::Protected { .. })), "macro pointers");
        assert!(matches!(write_plan(0x98, &[0; 8]), Err(PlanError::Protected { .. })), "macro slot ids");
        assert!(write_plan(0xA0, &[0; 8]).is_ok(), "key table group A");
        assert!(write_plan(0x1B0, &[0; 8]).is_ok(), "key table group B, last block");
        assert!(matches!(write_plan(0x1B8, &[0; 8]), Err(PlanError::Protected { .. })), "layer 3 entries");
        assert!(matches!(write_plan(0x1B4, &[0; 8]), Err(PlanError::Protected { .. })), "crosses the end");
    }

    #[test]
    fn apply_plan_matches_official() {
        assert_eq!(
            apply_plan(),
            vec![Step::Set([7, 0x18, 0x10, 0, 0, 0, 0, 0]), Step::Sleep(5), Step::Set([7, 0x18, 0, 0, 0, 0, 0, 0])]
        );
    }

    #[test]
    fn status_bits() {
        let s = Status([7, 0, 0, 0, 0, 0, 0b0000_1110, 0]);
        assert!(s.large_memory());
        assert_eq!(s.profile(), 3);
        assert_eq!(s.macro_end(), 0xFF8);
    }

    #[test]
    fn events() {
        assert_eq!(parse_event(&[6, 3, 0]), Some(Event::ProfileChanged));
        assert_eq!(parse_event(&[6, 0xF2, 0x80]), Some(Event::MacroKey { key: 0x02, released: true }));
        assert_eq!(parse_event(&[5, 3, 0]), None);
    }
}
