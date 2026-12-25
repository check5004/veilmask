//! Core of veilmask: sensitivity classes, detection rules, profiles, text
//! masking, OCR result mapping and pixel masking.
//!
//! Everything here runs locally. Nothing in this crate opens a network
//! connection.

pub mod class;
pub mod engine;
pub mod geometry;
pub mod glyphs;
pub mod glyphs;
pub mod hints;
pub mod imaging;
pub mod layout;
pub mod ocr;
pub mod profile;
pub mod rules;
pub mod spec;
pub mod text;
pub mod validators;

pub use class::Class;
pub use engine::{AlwaysMask, Engine, UserConfig};
pub use geometry::Rect;
pub use ocr::{Detection, OcrLine, TextLocator};
pub use profile::{ImageStyle, Profile, TextStyle};
pub use text::{Finding, Scanner, TextMasker};

/// Mask a whole text with a profile. Convenience wrapper.
pub fn mask_text(engine: &Engine, profile: &Profile, text: &str) -> (String, Vec<Finding>) {
    let scanner = engine.scanner(profile);
    let findings = scanner.scan(text);
    let out = TextMasker::new(profile.text_style).mask(text, &findings);
    (out, findings)
}
