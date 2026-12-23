//! Finding sensitive spans in text and replacing them.

use crate::class::Class;
use crate::profile::{Profile, TextStyle};
use crate::rules::Rule;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// A sensitive span in a text (byte offsets, always on char boundaries).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub start: usize,
    pub end: usize,
    pub class: Class,
    pub rule_id: Arc<str>,
    pub rule_name: Arc<str>,
    /// Found by a broad catch-all rule.
    pub fallback: bool,
}

/// Runs the active rules of a profile over text.
#[derive(Debug, Clone)]
pub struct Scanner {
    rules: Vec<Rule>,
    classes: BTreeSet<Class>,
    all_text: bool,
}

impl Scanner {
    /// Keep only the rules that `profile` activates.
    pub fn new(rules: &[Rule], profile: &Profile) -> Scanner {
        Scanner {
            rules: rules
                .iter()
                .filter(|r| profile.is_active(r))
                .cloned()
                .collect(),
            classes: profile.classes.clone(),
            all_text: profile.mask_all_text,
        }
    }

    /// Whether the profile masks `class`. Layout heuristics (address blocks,
    /// form fields, …) only add regions of classes the profile masks.
    pub fn masks_class(&self, class: Class) -> bool {
        self.classes.contains(&class)
    }

    /// The same scanner without catch-all rules. Used to check masked
    /// output: catch-all rules fire on the noise OCR reads at the edges of
    /// masks, and would make the check report leaks that are not there.
    pub fn without_fallback(&self) -> Scanner {
        Scanner {
            rules: self.rules.iter().filter(|r| !r.fallback).cloned().collect(),
            classes: self.classes.clone(),
            all_text: self.all_text,
        }
    }

    /// Whether every OCR line is to be masked.
    pub fn masks_all_text(&self) -> bool {
        self.all_text
    }

    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty() && !self.all_text
    }

    /// Find all sensitive spans. Overlapping spans are merged into one span
    /// that covers both (masking the union is always the safe choice) and
    /// takes the most severe class.
    pub fn scan(&self, text: &str) -> Vec<Finding> {
        let mut all: Vec<Finding> = Vec::new();
        for rule in &self.rules {
            for m in rule.find_all(text) {
                all.push(Finding {
                    start: m.start,
                    end: m.end,
                    class: rule.class,
                    rule_id: rule.id.clone(),
                    rule_name: rule.name.clone(),
                    fallback: rule.fallback,
                });
            }
        }
        merge_overlaps(all)
    }
}

fn merge_overlaps(mut all: Vec<Finding>) -> Vec<Finding> {
    all.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));
    let mut out: Vec<Finding> = Vec::with_capacity(all.len());
    for f in all {
        if let Some(last) = out.last_mut()
            && f.start < last.end
        {
            last.end = last.end.max(f.end);
            let more_severe = f.class.severity() < last.class.severity();
            let more_specific = f.class == last.class && last.fallback && !f.fallback;
            if more_severe || more_specific {
                last.class = f.class;
                last.rule_id = f.rule_id;
                last.rule_name = f.rule_name;
                last.fallback = f.fallback;
            }
            continue;
        }
        out.push(f);
    }
    out
}

/// Replaces findings in text according to a [`TextStyle`]. Keeps the
/// pseudonym table so that the same value gets the same pseudonym across
/// several calls (for example, every line of a log file).
#[derive(Debug, Default)]
pub struct TextMasker {
    style: TextStyle,
    pseudonyms: HashMap<(Class, Arc<str>, String), usize>,
    counters: HashMap<(Class, Arc<str>), usize>,
}

impl TextMasker {
    pub fn new(style: TextStyle) -> TextMasker {
        TextMasker {
            style,
            ..Default::default()
        }
    }

    pub fn mask(&mut self, text: &str, findings: &[Finding]) -> String {
        let mut out = String::with_capacity(text.len());
        let mut pos = 0;
        for f in findings {
            if f.start < pos {
                continue;
            }
            out.push_str(&text[pos..f.start]);
            let value = &text[f.start..f.end];
            out.push_str(&self.replacement(f, value));
            pos = f.end;
        }
        out.push_str(&text[pos..]);
        out
    }

    fn replacement(&mut self, f: &Finding, value: &str) -> String {
        match self.style {
            TextStyle::Label => format!("[{}:{}]", f.class.tag(), f.rule_id),
            TextStyle::Fill => {
                // Keep line breaks so that multi-line secrets (PEM blocks)
                // do not shift line numbers in logs.
                value
                    .chars()
                    .map(|c| if c == '\n' || c == '\r' { c } else { '*' })
                    .collect()
            }
            TextStyle::Pseudonym => {
                let key = (f.class, f.rule_id.clone(), value.to_string());
                let n = if let Some(&n) = self.pseudonyms.get(&key) {
                    n
                } else {
                    let c = self
                        .counters
                        .entry((f.class, f.rule_id.clone()))
                        .or_insert(0);
                    *c += 1;
                    let n = *c;
                    self.pseudonyms.insert(key, n);
                    n
                };
                format!("<{}:{}#{}>", f.class.tag(), f.rule_id, n)
            }
        }
    }
}

/// Summary counts per class, for reports.
pub fn count_by_class(findings: &[Finding]) -> HashMap<Class, usize> {
    let mut m = HashMap::new();
    for f in findings {
        *m.entry(f.class).or_insert(0) += 1;
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Engine;

    fn engine(profile_id: &str) -> (Scanner, Profile) {
        let e = Engine::builtin();
        let p = e.profile(profile_id).unwrap().clone();
        (e.scanner(&p), p)
    }

    #[test]
    fn log_profile_hides_only_secrets() {
        let (s, p) = engine("log_analysis");
        let text = "user=taro@example.com key=AKIAIOSFODNN7EXAMPLE ip=10.0.0.1";
        let f = s.scan(text);
        let out = TextMasker::new(p.text_style).mask(text, &f);
        assert_eq!(
            out,
            "user=taro@example.com key=[SECRET:aws_access_key_id] ip=10.0.0.1"
        );
    }

    #[test]
    fn customer_profile_hides_everything() {
        let (s, p) = engine("customer_delivery");
        let text = "user=taro@example.com key=AKIAIOSFODNN7EXAMPLE ip=10.0.0.1";
        let out = TextMasker::new(p.text_style).mask(text, &s.scan(text));
        assert_eq!(
            out,
            "user=[PERSONAL:email] key=[SECRET:aws_access_key_id] ip=[INFRA:ipv4]"
        );
    }

    #[test]
    fn pseudonyms_are_consistent() {
        let (s, _) = engine("ai_upload");
        let mut m = TextMasker::new(TextStyle::Pseudonym);
        let a = "from a@example.com to b@example.com";
        let b = "reply from b@example.com";
        let out_a = m.mask(a, &s.scan(a));
        let out_b = m.mask(b, &s.scan(b));
        assert_eq!(out_a, "from <PERSONAL:email#1> to <PERSONAL:email#2>");
        assert_eq!(out_b, "reply from <PERSONAL:email#2>");
    }

    #[test]
    fn overlap_takes_most_severe_and_union() {
        let (s, _) = engine("customer_delivery");
        // URL credentials (secret) inside a string that also has a host.
        let text = "mysql://root:pa55word@db.internal/app";
        let f = s.scan(text);
        assert!(f.iter().any(|x| x.class == Class::Secret));
        let masked = TextMasker::new(TextStyle::Fill).mask(text, &f);
        assert!(!masked.contains("pa55word"));
        assert!(!masked.contains("db.internal"));
    }

    #[test]
    fn pem_block_fill_keeps_lines() {
        let (s, _) = engine("log_analysis");
        let text = "a\n-----BEGIN RSA PRIVATE KEY-----\nMIIEow\n-----END RSA PRIVATE KEY-----\nb";
        let out = TextMasker::new(TextStyle::Fill).mask(text, &s.scan(text));
        assert_eq!(out.lines().count(), text.lines().count());
        assert!(!out.contains("MIIEow"));
    }
}
