//! Plain text log: %LOCALAPPDATA%\T50Control\t50-control.log (cut back when large).

use std::fs::OpenOptions;
use std::io::Write;
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());
const MAX: u64 = 256 * 1024;

pub fn line(text: impl Into<String>) {
    let text = text.into();
    let _g = LOCK.lock();
    let dir = t50_control::backup::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("t50-control.log");
    if std::fs::metadata(&path).map(|m| m.len() > MAX).unwrap_or(false) {
        let _ = std::fs::rename(&path, dir.join("t50-control.old.log"));
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{} {text}", t50_control::backup::stamp());
    }
}
