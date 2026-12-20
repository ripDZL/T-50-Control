//! ZELOTES T-50 wire protocol. Pure: no I/O.
//!
//! All facts come from the official "Gaming Mouse 3.0.exe" (see docs/protocol-t50.md).

pub mod button;
pub mod dpi;
pub mod effects;
pub mod image;
pub mod keytable;
pub mod live;
pub mod mem;

/// USB vendor ID.
pub const VID: u16 = 0x30FA;
/// Product IDs the official driver accepts.
pub const PIDS: [u16; 2] = [0x1440, 0x1E01];
/// Vendor collection that delivers input report 6 (events).
pub const USAGE_PAGE_EVENTS: u16 = 0xFF00;
/// Vendor collection that takes feature report 7 (commands, config memory).
pub const USAGE_PAGE_CONFIG: u16 = 0xFF01;
/// Feature report ID for every command.
pub const REPORT_ID: u8 = 7;
/// Feature report length including the ID byte.
pub const FEATURE_LEN: usize = 8;
/// Input report ID on the events collection.
pub const EVENT_REPORT_ID: u8 = 6;

pub fn is_t50(vid: u16, pid: u16) -> bool {
    vid == VID && PIDS.contains(&pid)
}
