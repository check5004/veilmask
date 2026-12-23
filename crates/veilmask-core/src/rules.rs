//! Detection rules: definitions (serialisable) and compiled form.

use crate::class::Class;
use crate::validators::{self, Validator};
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

const BUILTIN_RULES: &str = include_str!("../rules/builtin.toml");

fn default_true() -> bool {
    true
}

fn is_true(v: &bool) -> bool {
    *v
}

/// A rule as written in a TOML config file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RuleSpec {
    pub id: String,
    pub name: String,
    pub class: Class,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Regular expression (Rust `regex` syntax).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    /// Literal words to find, for example a list of customer names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
    /// Capture group to mask. 0 (default) masks the whole match.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub validator: Option<Validator>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_entropy: Option<f64>,
    #[serde(default)]
    pub case_insensitive: bool,
    /// When false the rule is only active if a profile enables it explicitly.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub default_enabled: bool,
    /// A broad catch-all rule (long numbers, mixed IDs, …). When it overlaps
    /// a more specific rule of the same class, the specific rule names the
    /// finding.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fallback: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum RuleError {
    #[error("rule `{id}`: invalid pattern: {source}")]
    Pattern {
        id: String,
        #[source]
        source: Box<regex::Error>,
    },
    #[error("rule `{0}` has neither `pattern` nor `keywords`")]
    Empty(String),
    #[error("could not parse rules: {0}")]
    Parse(#[from] toml::de::Error),
}

/// A compiled, ready-to-run rule.
#[derive(Debug, Clone)]
pub struct Rule {
    pub id: Arc<str>,
    pub name: Arc<str>,
    pub class: Class,
    pub default_enabled: bool,
    pub fallback: bool,
    regex: Regex,
    group: usize,
    validator: Option<Validator>,
    min_entropy: f64,
    pub spec: RuleSpec,
}

/// A byte range in a text that matched a rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawMatch {
    pub start: usize,
    pub end: usize,
}

impl Rule {
    pub fn compile(spec: &RuleSpec) -> Result<Rule, RuleError> {
        let pattern = match (&spec.pattern, spec.keywords.is_empty()) {
            (Some(p), true) => p.clone(),
            (Some(p), false) => format!("(?:{p})|{}", keywords_pattern(&spec.keywords)),
            (None, false) => keywords_pattern(&spec.keywords),
            (None, true) => return Err(RuleError::Empty(spec.id.clone())),
        };
        let pattern = ascii_word_boundaries(&pattern);
        let regex = RegexBuilder::new(&pattern)
            .case_insensitive(spec.case_insensitive)
            .size_limit(64 * 1024 * 1024)
            .build()
            .map_err(|e| RuleError::Pattern {
                id: spec.id.clone(),
                source: Box::new(e),
            })?;
        Ok(Rule {
            id: spec.id.as_str().into(),
            name: spec.name.as_str().into(),
            class: spec.class,
            default_enabled: spec.default_enabled,
            fallback: spec.fallback,
            regex,
            group: spec.group.unwrap_or(0),
            validator: spec.validator,
            min_entropy: spec.min_entropy.unwrap_or(4.0),
            spec: spec.clone(),
        })
    }

    /// All matches of this rule in `text`, after validation.
    pub fn find_all(&self, text: &str) -> Vec<RawMatch> {
        let mut out = Vec::new();
        for caps in self.regex.captures_iter(text) {
            let m = caps.get(self.group).or_else(|| caps.get(0));
            let Some(m) = m else { continue };
            if m.start() == m.end() {
                continue;
            }
            if !self.validate(m.as_str()) {
                continue;
            }
            out.push(RawMatch {
                start: m.start(),
                end: m.end(),
            });
        }
        out
    }

    fn validate(&self, s: &str) -> bool {
        match self.validator {
            None => true,
            Some(Validator::Luhn) => validators::luhn(s),
            Some(Validator::MyNumber) => validators::my_number(s),
            Some(Validator::Entropy) => validators::looks_random(s, self.min_entropy),
            Some(Validator::MixedAlnum) => validators::mixed_alnum(s),
            Some(Validator::HonorificName) => validators::honorific_name(s),
        }
    }
}

/// Rewrite `\b` as an ASCII word boundary. In Unicode mode Japanese letters
/// count as word characters, so `\b` would not match between "電話" and
/// "03-1234-5678". Escaped backslashes (`\\b`) are left alone.
fn ascii_word_boundaries(p: &str) -> String {
    let mut out = String::with_capacity(p.len() + 16);
    let mut chars = p.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('b') => out.push_str("(?-u:\\b)"),
                Some(n) => {
                    out.push('\\');
                    out.push(n);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn keywords_pattern(words: &[String]) -> String {
    let mut words: Vec<&String> = words.iter().filter(|w| !w.trim().is_empty()).collect();
    // Longest first so that "山田太郎" wins over "山田".
    words.sort_by_key(|w| std::cmp::Reverse(w.chars().count()));
    let alts: Vec<String> = words.iter().map(|w| regex::escape(w.trim())).collect();
    format!("(?:{})", alts.join("|"))
}

#[derive(Debug, Deserialize)]
struct RulesFile {
    #[serde(default)]
    rules: Vec<RuleSpec>,
}

/// Built-in rule definitions.
pub fn builtin_specs() -> Vec<RuleSpec> {
    let file: RulesFile = toml::from_str(BUILTIN_RULES).expect("built-in rules must parse");
    file.rules
}

/// Parse `[[rules]]` entries from a TOML string.
pub fn parse_specs(toml_text: &str) -> Result<Vec<RuleSpec>, RuleError> {
    let file: RulesFile = toml::from_str(toml_text)?;
    Ok(file.rules)
}

/// Merge `overrides` into `base`: a rule with the same id replaces the base
/// rule, others are appended.
pub fn merge_specs(base: &mut Vec<RuleSpec>, overrides: &[RuleSpec]) {
    for o in overrides {
        if let Some(existing) = base.iter_mut().find(|r| r.id == o.id) {
            *existing = o.clone();
        } else {
            base.push(o.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(id: &str) -> Rule {
        let spec = builtin_specs().into_iter().find(|r| r.id == id).unwrap();
        Rule::compile(&spec).unwrap()
    }

    fn hits(id: &str, text: &str) -> Vec<String> {
        rule(id)
            .find_all(text)
            .into_iter()
            .map(|m| text[m.start..m.end].to_string())
            .collect()
    }

    #[test]
    fn all_builtin_rules_compile() {
        for spec in builtin_specs() {
            Rule::compile(&spec).unwrap_or_else(|e| panic!("{e}"));
        }
    }

    #[test]
    fn secrets() {
        assert_eq!(
            hits("aws_access_key_id", "key=AKIAIOSFODNN7EXAMPLE end"),
            ["AKIAIOSFODNN7EXAMPLE"]
        );
        assert_eq!(
            hits(
                "aws_secret_access_key",
                "aws_secret_access_key = wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY"
            ),
            ["wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY"]
        );
        let gh = format!("token: ghp_{}", "a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6q7R8");
        assert_eq!(hits("github_token", &gh).len(), 1);
        assert_eq!(
            hits("password_assignment", r#"DB_PASSWORD="hunter2!x" next"#),
            ["hunter2!x"]
        );
        assert_eq!(
            hits("password_assignment", "パスワード：Abcd1234"),
            ["Abcd1234"]
        );
        assert_eq!(
            hits(
                "url_credentials",
                "postgres://admin:s3cr3t@db.example.com/app"
            ),
            ["admin:s3cr3t"]
        );
        assert_eq!(
            hits(
                "anthropic_key",
                "ANTHROPIC_API_KEY=sk-ant-api03-abcdefghijklmnopqrstuv"
            ),
            ["sk-ant-api03-abcdefghijklmnopqrstuv"]
        );
    }

    #[test]
    fn personal() {
        assert_eq!(
            hits("email", "連絡先: taro.yamada@example.co.jp まで"),
            ["taro.yamada@example.co.jp"]
        );
        assert_eq!(hits("phone_jp", "TEL 03-1234-5678"), ["03-1234-5678"]);
        assert_eq!(hits("phone_jp", "携帯 09012345678"), ["09012345678"]);
        assert_eq!(
            hits("credit_card", "card 4111 1111 1111 1111"),
            ["4111 1111 1111 1111"]
        );
        assert!(hits("credit_card", "order 1234 5678 9012 3456").is_empty());
        assert_eq!(
            hits("my_number", "個人番号 1234 5678 9018"),
            ["1234 5678 9018"]
        );
        assert_eq!(
            hits("name_with_honorific", "山田 太郎様へ"),
            ["山田 太郎様"]
        );
        assert_eq!(hits("name_with_honorific", "架さん、皆さん"), ["架さん"]);
        assert!(hits("name_with_honorific", "お客様番号").is_empty());
        assert_eq!(hits("name_with_honorific", "架空さん"), ["架空さん"]);
        assert_eq!(
            hits("address_jp", "東京都千代田区丸の内1-1-1 に送付"),
            ["東京都千代田区丸の内1-1-1"]
        );
    }

    #[test]
    fn japanese_adjacent_text() {
        assert_eq!(hits("phone_jp", "電話03-1234-5678です"), ["03-1234-5678"]);
        assert_eq!(
            hits("aws_access_key_id", "キーはAKIAIOSFODNN7EXAMPLEです"),
            ["AKIAIOSFODNN7EXAMPLE"]
        );
        assert_eq!(ascii_word_boundaries(r"a\\b\bc"), r"a\\b(?-u:\b)c");
    }

    #[test]
    fn broad_rules() {
        // All values below are made up.
        assert_eq!(
            hits("long_number", "No. 123456789 / 111-2222222-3333333"),
            ["123456789", "111-2222222-3333333"]
        );
        assert_eq!(hits("number_only_line", "  4821 "), ["4821"]);
        assert!(hits("number_only_line", "残り 4821 件").is_empty());
        assert_eq!(hits("mixed_id", "user taro2024 and abc"), ["taro2024"]);
        assert_eq!(hits("token_only_line", "  ••••Xy7Qz "), ["Xy7Qz"]);
        assert!(hits("token_only_line", "status 200ms").is_empty());
        assert_eq!(
            hits("key_fragment", "Prod key (a1f) / 本番（9cd）"),
            ["a1f", "9cd"]
        );
        assert_eq!(
            hits("masked_value_tail", "••••••••••••Ab3xZ9 / Card •••• 1234"),
            ["Ab3xZ9", "1234"]
        );
        assert_eq!(hits("card_last4", "Example Mastercard …· 4321"), ["4321"]);
        assert_eq!(
            hits("url", "see example.com/u/someone now"),
            ["example.com/u/someone"]
        );
        assert_eq!(hits("handle", "by @some_user, not a@b.c"), ["@some_user"]);
        assert_eq!(hits("name_common_surname", "佐藤太郎"), ["佐藤太郎"]);
        assert_eq!(
            hits("name_common_surname", "担当: 高橋 花子"),
            ["高橋 花子"]
        );
        assert!(hits("name_common_surname", "関連商品").is_empty());
        assert_eq!(hits("name_spaced_line", "架空 太郎"), ["架空 太郎"]);
        assert_eq!(hits("city_town", "架空市見本町 1-2"), ["架空市見本町"]);
        assert_eq!(hits("prefecture", "神奈川県"), ["神奈川県"]);
        assert_eq!(
            hits(
                "date",
                "2025/01/02 2025年1月2日 03/04/2025 Jan 5, 2025 金曜日"
            ),
            [
                "2025/01/02",
                "2025年1月2日",
                "03/04/2025",
                "Jan 5, 2025",
                "金曜日"
            ]
        );
        assert_eq!(
            hits("time", "12:34:56 3:07 PM GMT+9 7 days ago"),
            ["12:34:56", "3:07 PM", "GMT+9", "7 days ago"]
        );
        assert_eq!(
            hits("money", "¥1,234 $0.50 < $0.001 -￥99 300円 1,000,000"),
            ["¥1,234", "$0.50", "< $0.001", "-￥99", "300円", "1,000,000"]
        );
    }

    #[test]
    fn keywords_rule() {
        let spec = RuleSpec {
            id: "customers".into(),
            name: "顧客名".into(),
            class: Class::Personal,
            description: None,
            pattern: None,
            keywords: vec!["山田".into(), "山田太郎".into()],
            group: None,
            validator: None,
            min_entropy: None,
            case_insensitive: false,
            default_enabled: true,
            fallback: false,
        };
        let r = Rule::compile(&spec).unwrap();
        let m = r.find_all("担当: 山田太郎");
        assert_eq!(m.len(), 1);
        assert_eq!(&"担当: 山田太郎"[m[0].start..m[0].end], "山田太郎");
    }
}
