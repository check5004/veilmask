//! Rules + profiles loaded from the built-in set and the user's config file.

use crate::profile::{self, Profile};
use crate::rules::{self, Rule, RuleError, RuleSpec};
use crate::text::Scanner;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Contents of a user config file (`config.toml`).
///
/// ```toml
/// [[rules]]
/// id = "member_id"
/// name = "会員ID"
/// class = "system"
/// pattern = '\bM\d{8}\b'
///
/// [[profiles]]
/// id = "my_profile"
/// name = "自分用"
/// classes = ["secret", "system"]
/// ```
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UserConfig {
    #[serde(default)]
    pub rules: Vec<RuleSpec>,
    #[serde(default)]
    pub profiles: Vec<Profile>,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("cannot read {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid config {path}: {source}")]
    Toml {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },
    #[error(transparent)]
    Rule(#[from] RuleError),
}

impl UserConfig {
    pub fn load(path: &Path) -> Result<UserConfig, ConfigError> {
        let text = std::fs::read_to_string(path).map_err(|source| ConfigError::Io {
            path: path.to_owned(),
            source,
        })?;
        toml::from_str(&text).map_err(|source| ConfigError::Toml {
            path: path.to_owned(),
            source,
        })
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(path, text)
    }

    /// `<config dir>/veilmask/config.toml`
    pub fn default_path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("veilmask").join("config.toml"))
    }
}

#[derive(Debug, Clone)]
pub struct Engine {
    pub specs: Vec<RuleSpec>,
    pub rules: Vec<Rule>,
    pub profiles: Vec<Profile>,
}

impl Engine {
    /// Built-in rules and profiles only.
    pub fn builtin() -> Engine {
        Engine::with_config(&UserConfig::default()).expect("built-in rules compile")
    }

    /// Built-in set merged with a user config (same id = override).
    pub fn with_config(cfg: &UserConfig) -> Result<Engine, ConfigError> {
        let mut specs = rules::builtin_specs();
        rules::merge_specs(&mut specs, &cfg.rules);
        let rules = specs
            .iter()
            .map(Rule::compile)
            .collect::<Result<Vec<_>, _>>()?;
        let mut profiles = profile::builtin_profiles();
        for p in &cfg.profiles {
            if let Some(existing) = profiles.iter_mut().find(|x| x.id == p.id) {
                *existing = p.clone();
            } else {
                profiles.push(p.clone());
            }
        }
        Ok(Engine {
            specs,
            rules,
            profiles,
        })
    }

    /// Load the user config from `path`, or the default location when it exists.
    pub fn load(path: Option<&Path>) -> Result<Engine, ConfigError> {
        let path = match path {
            Some(p) => Some(p.to_owned()),
            None => UserConfig::default_path().filter(|p| p.exists()),
        };
        match path {
            Some(p) => Engine::with_config(&UserConfig::load(&p)?),
            None => Ok(Engine::builtin()),
        }
    }

    pub fn profile(&self, id: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == id)
    }

    pub fn scanner(&self, profile: &Profile) -> Scanner {
        Scanner::new(&self.rules, profile)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::TextMasker;

    #[test]
    fn user_rule_and_profile() {
        let cfg: UserConfig = toml::from_str(
            r#"
            [[rules]]
            id = "member_id"
            name = "会員ID"
            class = "system"
            pattern = '\bM\d{8}\b'

            [[profiles]]
            id = "sys_only"
            name = "システムIDのみ"
            classes = ["system"]
            "#,
        )
        .unwrap();
        let e = Engine::with_config(&cfg).unwrap();
        let p = e.profile("sys_only").unwrap();
        let s = e.scanner(p);
        let text = "会員 M12345678 / taro@example.com";
        let out = TextMasker::new(p.text_style).mask(text, &s.scan(text));
        assert_eq!(out, "会員 [SYSTEM:member_id] / taro@example.com");
    }
}
