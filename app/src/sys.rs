//! Small Windows helpers: single instance, open a folder or a link, restart self.

use std::path::Path;

pub const UI_TITLE: &str = "T-50 Control";

/// True if this process is the only one holding the named mutex (kept for the
/// process lifetime). Always true off Windows.
#[cfg(any(windows, feature = "check-win"))]
pub fn claim_instance(name: &str) -> bool {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    let h = unsafe { CreateMutexW(std::ptr::null(), 0, wide.as_ptr()) };
    !h.is_null() && unsafe { GetLastError() } != ERROR_ALREADY_EXISTS
}

#[cfg(not(any(windows, feature = "check-win")))]
pub fn claim_instance(_name: &str) -> bool {
    true
}

pub fn open_folder(path: &Path) {
    let _ = std::fs::create_dir_all(path);
    let program = if cfg!(windows) { "explorer" } else { "xdg-open" };
    if let Err(e) = std::process::Command::new(program).arg(path).spawn() {
        crate::log::line(format!("open folder: {e}"));
    }
}

/// Opens `url` (https only) in the default browser.
#[cfg(any(windows, feature = "check-win"))]
pub fn open_url(url: &str) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    if !url.starts_with("https://") {
        return;
    }
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (verb, target) = (wide("open"), wide(url));
    // > 32 = success (ShellExecute's historic return convention).
    let r = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), target.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
    if r as isize <= 32 {
        crate::log::line(format!("open url failed ({}): {url}", r as isize));
    }
}

#[cfg(not(any(windows, feature = "check-win")))]
pub fn open_url(url: &str) {
    if url.starts_with("https://") {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

pub fn spawn_self(args: &[&str]) -> std::io::Result<()> {
    std::process::Command::new(std::env::current_exe()?).args(args).spawn().map(|_| ())
}

/// Windows pointer settings (what the official software calls Sensitivity and
/// Scroll speed: `SystemParametersInfoW` at the end of its save, `FUN_0042ddc0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pointer {
    /// 1..=20 (Windows default 10).
    pub speed: u32,
    /// Lines per wheel notch (`u32::MAX` = one screen).
    pub scroll_lines: u32,
    /// `SPI_GETMOUSE`: threshold 1, threshold 2, acceleration ("Enhance pointer precision" = acceleration != 0).
    pub accel: [i32; 3],
}

impl Pointer {
    pub fn precision(&self) -> bool {
        self.accel[2] != 0
    }
}

#[cfg(any(windows, feature = "check-win"))]
mod pointer_imp {
    use super::Pointer;
    use std::ffi::c_void;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_GETMOUSE, SPI_GETMOUSESPEED, SPI_GETWHEELSCROLLLINES,
        SPI_SETMOUSE, SPI_SETMOUSESPEED, SPI_SETWHEELSCROLLLINES,
    };

    const SAVE: u32 = SPIF_UPDATEINIFILE | SPIF_SENDCHANGE;

    pub fn get() -> Option<Pointer> {
        let mut speed: u32 = 0;
        let mut lines: u32 = 0;
        let mut accel = [0i32; 3];
        unsafe {
            if SystemParametersInfoW(SPI_GETMOUSESPEED, 0, &mut speed as *mut u32 as *mut c_void, 0) == 0
                || SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, &mut lines as *mut u32 as *mut c_void, 0) == 0
                || SystemParametersInfoW(SPI_GETMOUSE, 0, accel.as_mut_ptr() as *mut c_void, 0) == 0
            {
                return None;
            }
        }
        Some(Pointer { speed, scroll_lines: lines, accel })
    }

    pub fn set_speed(v: u32) -> bool {
        // SPI_SETMOUSESPEED takes the value itself in pvParam.
        unsafe { SystemParametersInfoW(SPI_SETMOUSESPEED, 0, v.clamp(1, 20) as usize as *mut c_void, SAVE) != 0 }
    }

    pub fn set_scroll_lines(v: u32) -> bool {
        unsafe { SystemParametersInfoW(SPI_SETWHEELSCROLLLINES, v, std::ptr::null_mut(), SAVE) != 0 }
    }

    pub fn set_accel(mut accel: [i32; 3]) -> bool {
        unsafe { SystemParametersInfoW(SPI_SETMOUSE, 0, accel.as_mut_ptr() as *mut c_void, SAVE) != 0 }
    }
}

#[cfg(not(any(windows, feature = "check-win")))]
mod pointer_imp {
    use super::Pointer;
    pub fn get() -> Option<Pointer> {
        None
    }
    pub fn set_speed(_: u32) -> bool {
        false
    }
    pub fn set_scroll_lines(_: u32) -> bool {
        false
    }
    pub fn set_accel(_: [i32; 3]) -> bool {
        false
    }
}

pub use pointer_imp::{get as pointer, set_accel as set_pointer_accel, set_scroll_lines, set_speed as set_pointer_speed};

/// "Enhance pointer precision" on keeps the current thresholds (Windows default 6, 10).
pub fn precision_accel(current: [i32; 3], on: bool) -> [i32; 3] {
    match (on, current) {
        (false, [a, b, _]) => [a, b, 0],
        (true, [0, 0, _]) => [6, 10, 1],
        (true, [a, b, _]) => [a, b, 1],
    }
}
