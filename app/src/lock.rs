//! Cross-process lock around mouse access (named mutex `Local\T50ControlDevice`),
//! so the GUI and the CLI never talk to the mouse at the same time.

use std::io;
use std::time::Duration;

#[cfg(any(windows, feature = "check-win"))]
mod imp {
    use std::io;
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

    /// Owned by the thread that acquired it (mutex rule): drop on that thread.
    pub struct DeviceLock(HANDLE);

    impl DeviceLock {
        pub fn acquire(wait: Duration) -> io::Result<DeviceLock> {
            let name: Vec<u16> = "Local\\T50ControlDevice".encode_utf16().chain(Some(0)).collect();
            let h = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
            if h.is_null() {
                return Err(io::Error::last_os_error());
            }
            let ms = wait.as_millis().min(u32::MAX as u128 - 1) as u32;
            match unsafe { WaitForSingleObject(h, ms) } {
                // Abandoned = the previous owner exited mid-command; the mouse needs no cleanup.
                WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(DeviceLock(h)),
                WAIT_TIMEOUT => {
                    unsafe { CloseHandle(h) };
                    Err(io::Error::new(io::ErrorKind::WouldBlock, super::BUSY))
                }
                _ => {
                    let e = io::Error::last_os_error();
                    unsafe { CloseHandle(h) };
                    Err(e)
                }
            }
        }
    }

    impl Drop for DeviceLock {
        fn drop(&mut self) {
            unsafe {
                ReleaseMutex(self.0);
                CloseHandle(self.0);
            }
        }
    }
}

#[cfg(not(any(windows, feature = "check-win")))]
mod imp {
    use std::io;
    use std::time::Duration;

    pub struct DeviceLock;

    impl DeviceLock {
        pub fn acquire(_wait: Duration) -> io::Result<DeviceLock> {
            Ok(DeviceLock)
        }
    }
}

#[cfg_attr(not(any(windows, feature = "check-win")), allow(dead_code))]
const BUSY: &str = "another T-50 Control window or command is using the mouse";

pub struct DeviceLock {
    // Held for its Drop (releases the mutex).
    _held: imp::DeviceLock,
}

impl DeviceLock {
    /// Waits up to `wait` for other T-50 Control processes to finish with the mouse.
    pub fn acquire(wait: Duration) -> io::Result<DeviceLock> {
        imp::DeviceLock::acquire(wait).map(|l| DeviceLock { _held: l })
    }
}
