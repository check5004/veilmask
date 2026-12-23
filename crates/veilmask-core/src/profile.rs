//! Masking profiles: which classes and rules are active, and how masks look.

use crate::class::Class;
use crate::rules::Rule;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const BUILTIN_PROFILES: &str = include_str!("../rules/profiles.toml");

/// How a finding is replaced in text output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextStyle {
    /// `[SECRET:github_token]`
    #[default]
    Label,
    /// `**********` (same number of characters)
    Fill,
    /// `<PERSONAL:email#1>`: the same value always maps to the same pseudonym,
    /// so an AI can still follow references without seeing the value.
    Pseudonym,
}

/// How a region is masked in images and video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageStyle {
    /// Opaque fill. Irreversible; always used for `Class::Secret`.
    #[default]
    Solid,
    /// Coarse pixelation. Only for non-secret classes: short strings can be
    /// guessed back from fine mosaics, so blocks are kept large.
    Mosaic,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub classes: BTreeSet<Class>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub enable_rules: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub disable_rules: BTreeSet<String>,
    #[serde(default)]
    pub text_style: TextStyle,
    #[serde(default)]
    pub image_style: ImageStyle,
    /// Mask every piece of text the OCR finds, whatever it says. The safest
    /// choice for screens full of names and messages that no rule can tell
    /// apart from ordinary words.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mask_all_text: bool,
}

impl Profile {
    /// Whether `rule` is active under this profile.
    pub fn is_active(&self, rule: &Rule) -> bool {
        if self.disable_rules.contains(rule.id.as_ref()) {
            return false;
        }
        if self.enable_rules.contains(rule.id.as_ref())
            || rule.id.as_ref() == crate::engine::AlwaysMask::RULE_ID
        {
            return true;
        }
        rule.default_enabled && self.classes.contains(&rule.class)
    }

    /// Effective image style for a class: secrets are always solid.
    pub fn image_style_for(&self, class: Class) -> ImageStyle {
        if class == Class::Secret {
            ImageStyle::Solid
        } else {
            self.image_style
        }
    }

    /// A profile that masks every class.
    pub fn all_classes() -> Profile {
        Profile {
            id: "all".into(),
            name: "すべて".into(),
            description: String::new(),
            classes: Class::ALL.into_iter().collect(),
            enable_rules: BTreeSet::new(),
            disable_rules: BTreeSet::new(),
            text_style: TextStyle::Label,
            image_style: ImageStyle::Solid,
            mask_all_text: false,
        }
    }
}

#[derive(Debug, Deserialize)]
struct ProfilesFile {
    #[serde(default)]
    profiles: Vec<Profile>,
}

pub fn builtin_profiles() -> Vec<Profile> {
    let f: ProfilesFile = toml::from_str(BUILTIN_PROFILES).expect("built-in profiles must parse");
    f.profiles
}

pub fn parse_profiles(text: &str) -> Result<Vec<Profile>, toml::de::Error> {
    let f: ProfilesFile = toml::from_str(text)?;
    Ok(f.profiles)
}
