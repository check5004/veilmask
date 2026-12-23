use serde::{Deserialize, Serialize};
use std::fmt;

/// Sensitivity class of a piece of information.
///
/// The order of the variants is the order of severity: `Secret` is the most
/// severe. When two findings overlap, the more severe class wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    /// Must never be shown: API keys, passwords, private keys, tokens.
    Secret,
    /// Personal information: names, e-mail addresses, phone numbers, addresses.
    Personal,
    /// Identifiers specific to a system: member IDs, customer numbers, UUIDs.
    System,
    /// Infrastructure details: IP addresses, internal host names.
    Infra,
    /// Clues that are not sensitive on their own but help to identify
    /// someone or something: dates, times, amounts, bare numbers, and text
    /// the OCR could not read. Used by the strictest profiles.
    Context,
}

impl Class {
    pub const ALL: [Class; 5] = [
        Class::Secret,
        Class::Personal,
        Class::System,
        Class::Infra,
        Class::Context,
    ];

    /// Short identifier used in labels such as `[SECRET:github_token]`.
    pub fn tag(self) -> &'static str {
        match self {
            Class::Secret => "SECRET",
            Class::Personal => "PERSONAL",
            Class::System => "SYSTEM",
            Class::Infra => "INFRA",
            Class::Context => "CONTEXT",
        }
    }

    /// Japanese display name.
    pub fn label_ja(self) -> &'static str {
        match self {
            Class::Secret => "シークレット (最重要)",
            Class::Personal => "個人情報",
            Class::System => "システム固有ID",
            Class::Infra => "インフラ情報",
            Class::Context => "手がかり (日時・金額・番号など)",
        }
    }

    /// Colour used to outline masks of this class in editors (RGBA).
    pub fn outline_color(self) -> [u8; 4] {
        match self {
            Class::Secret => [230, 57, 70, 255],
            Class::Personal => [244, 162, 97, 255],
            Class::System => [42, 157, 143, 255],
            Class::Infra => [69, 123, 157, 255],
            Class::Context => [155, 93, 229, 255],
        }
    }

    /// Lower is more severe.
    pub fn severity(self) -> u8 {
        self as u8
    }
}

impl fmt::Display for Class {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.tag())
    }
}
