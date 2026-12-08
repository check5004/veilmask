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

/// Words the user always wants hidden (own name, address, company, …), one
/// per line in `<config dir>/veilmask/always_mask.txt`. Lines starting with
/// `#` are comments.
pub struct AlwaysMask;

impl AlwaysMask {
    pub const RULE_ID: &'static str = "always_mask";

    pub fn default_path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("veilmask").join("always_mask.txt"))
    }

    pub fn parse(text: &str) -> Vec<String> {
        text.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(str::to_owned)
            .collect()
    }

    pub fn load(path: &Path) -> Vec<String> {
        std::fs::read_to_string(path)
            .map(|t| AlwaysMask::parse(&t))
            .unwrap_or_default()
    }

    pub fn save(path: &Path, text: &str) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, text)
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
        let mut engine = match path {
            Some(p) => Engine::with_config(&UserConfig::load(&p)?)?,
            None => Engine::builtin(),
        };
        if let Some(w) = AlwaysMask::default_path() {
            engine.set_always_mask(&AlwaysMask::load(&w));
        }
        Ok(engine)
    }

    /// Add (or replace) the rule that hides the user's own word list. The
    /// rule is personal information and also active under profiles that do
    /// not mask that class, because the user asked for these words
    /// explicitly.
    pub fn set_always_mask(&mut self, words: &[String]) {
        self.rules.retain(|r| r.id.as_ref() != AlwaysMask::RULE_ID);
        self.specs.retain(|r| r.id != AlwaysMask::RULE_ID);
        // OCR often drops the space inside a name: match both spellings.
        let mut words: Vec<String> = words
            .iter()
            .map(|w| w.trim().to_string())
            .filter(|w| !w.is_empty())
            .collect();
        let joined: Vec<String> = words
            .iter()
            .filter(|w| w.contains([' ', '　']))
            .map(|w| w.replace([' ', '　'], ""))
            .collect();
        words.extend(joined);
        if words.is_empty() {
            return;
        }
        let spec = RuleSpec {
            id: AlwaysMask::RULE_ID.into(),
            name: "常に隠す語句".into(),
            class: crate::Class::Personal,
            description: None,
            pattern: None,
            keywords: words,
            group: None,
            validator: None,
            min_entropy: None,
            case_insensitive: true,
            default_enabled: true,
            fallback: false,
        };
        if let Ok(rule) = Rule::compile(&spec) {
            self.rules.insert(0, rule);
            self.specs.insert(0, spec);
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

    #[test]
    fn always_mask_words_apply_to_every_profile() {
        let mut e = Engine::builtin();
        e.set_always_mask(&AlwaysMask::parse("# comment\n架空\n\nミホン\n"));
        let p = e.profile("log_analysis").unwrap();
        let s = e.scanner(p);
        let text = "担当は架空 (ミホン) です";
        let out = TextMasker::new(p.text_style).mask(text, &s.scan(text));
        assert_eq!(
            out,
            "担当は[PERSONAL:always_mask] ([PERSONAL:always_mask]) です"
        );
    }
}
