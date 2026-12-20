//! Runs t50-proto plans against the config collection.
//!
//! The mouse has one command buffer: two programs talking to it at once mix up
//! each other's reads (seen 2026-11-25: GUI start-up read + CLI dump gave blocks
//! whose bytes 0-2 were copies of bytes 5-7). So every `Mouse` holds a
//! cross-process lock, and the settings area is read until two reads agree.

use crate::hid::{self, DeviceInfo, HidDevice};
use crate::lock::DeviceLock;
use std::io;
use std::path::PathBuf;
use std::thread::sleep;
use std::time::Duration;
use t50_proto::image::{Image, Settings, EDIT_LEN};
use t50_proto::mem::{self, Status, Step, BLOCK};
use t50_proto::REPORT_ID;

/// How long to wait for another T-50 Control window / command to finish.
const LOCK_WAIT: Duration = Duration::from_secs(15);
/// Read attempts per block before giving up on getting two equal reads.
const STABLE_TRIES: usize = 4;

pub struct Mouse {
    pub info: DeviceInfo,
    dev: HidDevice,
    // Released when the Mouse is dropped (after the HID handle).
    _lock: DeviceLock,
    _timer: FastTimer,
}

/// The protocol waits 2-5 ms between reports (as the official driver does). With
/// Windows' default ~15.6 ms timer tick each of those waits can take a full tick,
/// so keep the timer at 1 ms while a `Mouse` is open (`timeBeginPeriod`, released
/// on drop; the usual practice for short device conversations).
pub struct FastTimer;

impl FastTimer {
    pub fn new() -> FastTimer {
        #[cfg(any(windows, feature = "check-win"))]
        unsafe {
            windows_sys::Win32::Media::timeBeginPeriod(1);
        }
        FastTimer
    }
}

impl Default for FastTimer {
    fn default() -> Self {
        FastTimer::new()
    }
}

impl Drop for FastTimer {
    fn drop(&mut self) {
        #[cfg(any(windows, feature = "check-win"))]
        unsafe {
            windows_sys::Win32::Media::timeEndPeriod(1);
        }
    }
}

/// Result of [`Mouse::write_settings`].
pub struct WriteOutcome {
    /// The image as now on the mouse (input image with the re-read and written blocks).
    pub image: Image,
    /// Blocks written and verified (0 = nothing to do).
    pub blocks: usize,
    pub backup: Option<PathBuf>,
}

/// Calls `read` until two consecutive results agree (at most `tries` reads).
pub fn stable<T: PartialEq>(tries: usize, mut read: impl FnMut() -> io::Result<T>) -> io::Result<Option<T>> {
    let mut last = read()?;
    for _ in 1..tries {
        let next = read()?;
        if next == last {
            return Ok(Some(next));
        }
        last = next;
    }
    Ok(None)
}

fn other(msg: String) -> io::Error {
    io::Error::other(msg)
}

impl Mouse {
    pub fn open() -> io::Result<Mouse> {
        let info = hid::config_interface().ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "no T-50 config interface (VID 30FA, usage page FF01) found")
        })?;
        let lock = DeviceLock::acquire(LOCK_WAIT)?;
        let dev = HidDevice::open(&info)?;
        Ok(Mouse { info, dev, _lock: lock, _timer: FastTimer::new() })
    }

    /// Executes `plan`; returns the bytes collected by its `Get` steps.
    pub fn run(&self, plan: &[Step]) -> io::Result<Vec<u8>> {
        let slots = plan.iter().filter(|s| matches!(s, Step::Get { .. })).count();
        let mut out = vec![0u8; slots];
        for step in plan {
            match step {
                Step::Set(f) => self.dev.set_feature(f)?,
                Step::Sleep(ms) => sleep(Duration::from_millis(*ms as u64)),
                Step::Get { slot } => {
                    let r = self.dev.get_feature(REPORT_ID)?;
                    out[*slot] = *r.get(1).ok_or_else(|| other("short feature reply".into()))?;
                }
            }
        }
        Ok(out)
    }

    pub fn status(&self) -> io::Result<Status> {
        let r = self.dev.get_feature(REPORT_ID)?;
        let mut f = [0u8; t50_proto::FEATURE_LEN];
        let n = r.len().min(f.len());
        f[..n].copy_from_slice(&r[..n]);
        Ok(Status(f))
    }

    pub fn read(&self, addr: u16, len: usize) -> io::Result<Vec<u8>> {
        self.run(&mem::read_plan(addr, len))
    }

    /// Reads one block until two reads agree. Fails if they never do (another
    /// program, e.g. the official Gaming Mouse software, is talking to the mouse).
    pub fn read_stable(&self, addr: u16, len: usize) -> io::Result<Vec<u8>> {
        stable(STABLE_TRIES, || self.read(addr, len))?.ok_or_else(|| {
            other(format!(
                "reads of {addr:#05x} keep changing: another program (official Gaming Mouse software?) is using the mouse. Close it and try again"
            ))
        })
    }

    /// Reads memory 0..`len` (`IMAGE_LEN`, `EDIT_LEN` or `FULL_LEN`) once per block:
    /// for display. Writes never trust it: [`Mouse::write_settings`] re-reads what it writes.
    pub fn read_image(&self, len: usize) -> io::Result<Image> {
        self.read_image_with(len, false)
    }

    /// As [`Mouse::read_image`], but everything below `EDIT_LEN` is read until two
    /// reads agree: for backups and dumps.
    pub fn read_image_checked(&self, len: usize) -> io::Result<Image> {
        self.read_image_with(len, true)
    }

    fn read_image_with(&self, len: usize, checked: bool) -> io::Result<Image> {
        let mut bytes = Vec::with_capacity(len);
        for addr in (0..len).step_by(BLOCK) {
            let block =
                if checked && addr < EDIT_LEN { self.read_stable(addr as u16, BLOCK)? } else { self.read(addr as u16, BLOCK)? };
            bytes.extend(block);
        }
        Image::new(bytes).map_err(|e| other(e.to_string()))
    }

    /// Writes the fields changed from `base` to `edit`. `image` is what `base` was
    /// decoded from. Only the header and the blocks holding edited fields are
    /// re-read (stable), the edits are replayed onto those fresh bytes, a backup is
    /// saved, then the changed blocks are written, verified and applied.
    pub fn write_settings(
        &self,
        image: &Image,
        base: &Settings,
        edit: &Settings,
        log: &mut dyn FnMut(String),
    ) -> io::Result<WriteOutcome> {
        let touched = image.touched_blocks(base, edit).map_err(|e| other(e.to_string()))?;
        if touched.is_empty() {
            return Ok(WriteOutcome { image: image.clone(), blocks: 0, backup: None });
        }
        let mut fresh = image.clone();
        for addr in std::iter::once(0u16).chain(touched.iter().copied()) {
            let b = self.read_stable(addr, BLOCK)?;
            fresh.0[addr as usize..addr as usize + BLOCK].copy_from_slice(&b);
        }
        let after = fresh.with_settings(&edit.rebase(base, &fresh.settings()));
        let changes = fresh.changed_blocks(&after).map_err(|e| other(e.to_string()))?;
        if let Some((a, _)) = changes.iter().find(|(a, _)| !touched.contains(a)) {
            return Err(other(format!("internal: block {a:#05x} would change but was not re-read; nothing written")));
        }
        if changes.is_empty() {
            return Ok(WriteOutcome { image: fresh, blocks: 0, backup: None });
        }
        let backup = crate::backup::save(&fresh, None)?;
        log(format!("backup {}", backup.display()));
        let blocks = self.write_changes(&fresh, &after, log)?;
        Ok(WriteOutcome { image: after, blocks, backup: Some(backup) })
    }

    /// Writes every block that differs between `before` (as read from the mouse)
    /// and `after`, reads each back, then sends apply. Refuses implausible images.
    pub fn write_changes(&self, before: &Image, after: &Image, log: &mut dyn FnMut(String)) -> io::Result<usize> {
        if !before.plausible() {
            return Err(other("image header does not name a T-50: read path unverified, refusing to write".into()));
        }
        let blocks = before.changed_blocks(after).map_err(|e| other(e.to_string()))?;
        for (addr, data) in &blocks {
            let plan = mem::write_plan(*addr, data).map_err(|e| other(e.to_string()))?;
            self.run(&plan)?;
            let back = self.read(*addr, BLOCK)?;
            if back != data {
                return Err(other(format!("verify failed at {addr:#04x}: wrote {data:02X?}, read {back:02X?}")));
            }
            log(format!("wrote {addr:#04x}: {}", hex(data)));
        }
        if !blocks.is_empty() {
            self.run(&mem::apply_plan())?;
        }
        Ok(blocks.len())
    }
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seq(values: Vec<u8>) -> impl FnMut() -> io::Result<u8> {
        let mut it = values.into_iter();
        move || Ok(it.next().expect("too many reads"))
    }

    #[test]
    fn stable_reads() {
        assert_eq!(stable(4, seq(vec![5, 5])).unwrap(), Some(5));
        assert_eq!(stable(4, seq(vec![1, 2, 2])).unwrap(), Some(2));
        assert_eq!(stable(4, seq(vec![1, 2, 3, 4])).unwrap(), None);
        assert_eq!(stable(2, seq(vec![1, 2])).unwrap(), None);
        let mut fail = || -> io::Result<u8> { Err(io::Error::other("x")) };
        assert!(stable(4, &mut fail).is_err());
    }
}
