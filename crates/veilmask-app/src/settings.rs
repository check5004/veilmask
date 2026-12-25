//! Values the app remembers between runs, in `settings.toml` next to the
//! user's `config.toml`. Unlike the config file, the app writes this one
//! itself.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use veilmask_core::UserConfig;
use veilmask_core::ocr::{DEFAULT_PADDING_PERCENT, MAX_PADDING_PERCENT};

/// 1: the margin starts at 0% instead of 25%.
const DEFAULTS: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Version of the defaults the file was written with. Files from before
    /// this field existed count as 0.
    #[serde(default)]
    defaults: u32,
    /// Margin around automatic masks, in percent of the line height.
    pub mask_padding_percent: u32,
    /// Outline places that only other modes would hide.
    pub show_hints: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            defaults: DEFAULTS,
            mask_padding_percent: DEFAULT_PADDING_PERCENT,
            show_hints: true,
        }
    }
}

impl Settings {
    /// `<config dir>/veilmask/settings.toml`
    pub fn default_path() -> Option<PathBuf> {
        UserConfig::default_path().map(|p| p.with_file_name("settings.toml"))
    }

    /// Defaults when the file is missing or cannot be read.
    pub fn load(path: &Path) -> Settings {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Settings::default();
        };
        let mut s: Settings = toml::from_str(&text).unwrap_or_else(|e| {
            log::warn!("ignoring {}: {e}", path.display());
            Settings::default()
        });
        // The file holds every value, also those never touched: an old 25%
        // is the old default, not a choice.
        if s.defaults < 1 && s.mask_padding_percent == 25 {
            s.mask_padding_percent = DEFAULT_PADDING_PERCENT;
        }
        s.defaults = DEFAULTS;
        s.mask_padding_percent = s.mask_padding_percent.min(MAX_PADDING_PERCENT);
        s
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(path, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_bad_files() {
        let dir = std::env::temp_dir().join(format!("veilmask-settings-{}", std::process::id()));
        let path = dir.join("sub").join("settings.toml");
        assert_eq!(Settings::load(&path), Settings::default());
        let s = Settings {
            mask_padding_percent: 70,
            show_hints: false,
            ..Default::default()
        };
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        std::fs::write(&path, "mask_padding_percent = 99999").unwrap();
        assert_eq!(
            Settings::load(&path).mask_padding_percent,
            MAX_PADDING_PERCENT
        );
        std::fs::write(&path, "not toml at all [").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        std::fs::remove_dir_all(&dir).ok();
    }
    #[test]
    fn old_default_margin_is_replaced_but_choices_are_kept() {
        let dir = std::env::temp_dir().join(format!("veilmask-margin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.toml");
        let old = |p: u32| {
            std::fs::write(
                &path,
                format!("mask_padding_percent = {p}\nshow_hints = false\n"),
            )
            .unwrap();
            Settings::load(&path)
        };
        assert_eq!(old(25).mask_padding_percent, DEFAULT_PADDING_PERCENT);
        assert!(!old(25).show_hints);
        assert_eq!(old(40).mask_padding_percent, 40);
        // 25% chosen in this version stays.
        let s = Settings {
            mask_padding_percent: 25,
            ..Default::default()
        };
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        std::fs::remove_dir_all(&dir).ok();
    }
}
