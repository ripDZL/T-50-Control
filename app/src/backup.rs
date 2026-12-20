//! Backup files: raw memory images (`.bin`) in one folder that outlives build folders.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use t50_proto::image::Image;

/// Settings, log and backups. Portable copy (a file named `portable` next to the
/// exe, as in the packaged zip): `data` next to the exe. Otherwise
/// %LOCALAPPDATA%\T50Control, falling back to the current folder.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) {
        if dir.join("portable").is_file() {
            return dir.join("data");
        }
    }
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("T50Control")).unwrap_or_else(|| PathBuf::from("."))
}

pub fn dir() -> PathBuf {
    data_dir().join("backups")
}

pub fn stamp() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Writes `img` to `path`, or to a new timestamped file in [`dir`]. Images whose
/// header is not a T-50 (bad read) are named `t50-unverified-*` so they are never
/// mistaken for backups (Load / restore refuse them anyway).
pub fn save(img: &Image, path: Option<PathBuf>) -> io::Result<PathBuf> {
    let path = match path {
        Some(p) => p,
        None => {
            let d = dir();
            std::fs::create_dir_all(&d)?;
            let kind = if img.plausible() { "backup" } else { "unverified" };
            d.join(format!("t50-{kind}-{}.bin", stamp()))
        }
    };
    std::fs::write(&path, img.bytes())?;
    Ok(path)
}

pub fn load(path: &Path) -> io::Result<Image> {
    Image::new(std::fs::read(path)?).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))
}

/// Backup files in [`dir`], newest first: (path, unix seconds, bytes).
pub fn list() -> Vec<(PathBuf, u64, u64)> {
    let mut out: Vec<(PathBuf, u64, u64)> = std::fs::read_dir(dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension()? != "bin" {
                return None;
            }
            let m = e.metadata().ok()?;
            let t = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
            Some((p, t, m.len()))
        })
        .collect();
    out.sort_by_key(|e| std::cmp::Reverse(e.1));
    out
}
