//! App settings (theme, font, renderer): %LOCALAPPDATA%\T50Control\settings.json.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::theme::{ThemeId, UiFont};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Renderer {
    /// CPU drawing (soft.rs), no OpenGL driver loaded.
    #[default]
    Software,
    Gpu,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Store {
    pub theme: ThemeId,
    /// `None` = the theme's font.
    pub font: Option<UiFont>,
    pub renderer: Renderer,
}

impl Store {
    pub fn path() -> PathBuf {
        t50_control::backup::data_dir().join("settings.json")
    }

    /// Missing or unreadable file = defaults.
    pub fn load() -> Store {
        std::fs::read_to_string(Self::path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match serde_json::to_string_pretty(self) {
            Ok(s) => {
                if let Err(e) = std::fs::write(&path, s) {
                    crate::log::line(format!("settings not saved: {e}"));
                }
            }
            Err(e) => crate::log::line(format!("settings not saved: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_defaults() {
        let s = Store { theme: ThemeId::BlackPlumb, font: Some(UiFont::Inter), renderer: Renderer::Gpu };
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Store>(&json).unwrap(), s);
        // Older / partial files fill in defaults.
        assert_eq!(serde_json::from_str::<Store>("{}").unwrap(), Store::default());
    }
}
