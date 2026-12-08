//! Checksums and heuristics that reduce false positives of regex rules.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Validator {
    /// Luhn checksum (credit card numbers).
    Luhn,
    /// Check digit of the Japanese individual number (マイナンバー).
    MyNumber,
    /// Shannon entropy per character must reach `min_entropy`, and the string
    /// must mix letters and digits.
    Entropy,
}

fn digits(s: &str) -> Vec<u32> {
    s.chars().filter_map(|c| c.to_digit(10)).collect()
}

/// Luhn checksum over the digits of `s` (separators are ignored).
pub fn luhn(s: &str) -> bool {
    let d = digits(s);
    if !(13..=19).contains(&d.len()) {
        return false;
    }
    // All identical digits (0000 0000 ...) pass Luhn but are never real cards.
    if d.iter().all(|&x| x == d[0]) {
        return false;
    }
    let sum: u32 = d
        .iter()
        .rev()
        .enumerate()
        .map(|(i, &x)| {
            if i % 2 == 1 {
                let y = x * 2;
                if y > 9 { y - 9 } else { y }
            } else {
                x
            }
        })
        .sum();
    sum.is_multiple_of(10)
}

/// Check digit of the 12-digit Japanese individual number.
pub fn my_number(s: &str) -> bool {
    let d = digits(s);
    if d.len() != 12 {
        return false;
    }
    if d.iter().all(|&x| x == d[0]) {
        return false;
    }
    // P_n: digits 1..=11 counted from the right, excluding the check digit.
    let body = &d[..11];
    let sum: u32 = body
        .iter()
        .rev()
        .enumerate()
        .map(|(i, &p)| {
            let n = (i + 1) as u32;
            let q = if n <= 6 { n + 1 } else { n - 5 };
            p * q
        })
        .sum();
    let r = sum % 11;
    let check = if r <= 1 { 0 } else { 11 - r };
    check == d[11]
}

/// Shannon entropy in bits per character.
pub fn shannon_entropy(s: &str) -> f64 {
    let mut counts = std::collections::HashMap::new();
    let mut n = 0usize;
    for c in s.chars() {
        *counts.entry(c).or_insert(0usize) += 1;
        n += 1;
    }
    if n == 0 {
        return 0.0;
    }
    counts
        .values()
        .map(|&c| {
            let p = c as f64 / n as f64;
            -p * p.log2()
        })
        .sum()
}

/// Random-looking token: high entropy and a mix of character classes.
pub fn looks_random(s: &str, min_entropy: f64) -> bool {
    let has_lower = s.chars().any(|c| c.is_ascii_lowercase());
    let has_upper = s.chars().any(|c| c.is_ascii_uppercase());
    let has_digit = s.chars().any(|c| c.is_ascii_digit());
    let classes = has_lower as u8 + has_upper as u8 + has_digit as u8;
    classes >= 2 && has_digit && shannon_entropy(s) >= min_entropy
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn luhn_valid_and_invalid() {
        assert!(luhn("4111 1111 1111 1111"));
        assert!(luhn("5500-0000-0000-0004"));
        assert!(!luhn("4111 1111 1111 1112"));
        assert!(!luhn("0000 0000 0000 0000"));
    }

    #[test]
    fn my_number_check_digit() {
        // Example number published for testing the algorithm.
        assert!(my_number("1234 5678 9018"));
        assert!(!my_number("1234 5678 9012"));
    }

    #[test]
    fn entropy() {
        assert!(looks_random("Zx9Qm2LpT7vWc4Rk8NbY3HdJ6FgS1aE0", 4.2));
        assert!(!looks_random("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", 4.2));
        assert!(!looks_random("this_is_a_very_long_identifier_name", 4.2));
    }
}
