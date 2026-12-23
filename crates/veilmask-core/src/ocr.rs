//! OCR abstraction and mapping of text findings back to pixel regions.
//!
//! The OCR engine itself lives in the `veilmask-ocr` crate so that this crate
//! stays light and easy to test.

use crate::class::Class;
use crate::geometry::Rect;
use crate::layout::{self, LineHit};
use crate::text::Scanner;
use image::RgbImage;
use std::sync::Arc;

/// One recognised line of text.
#[derive(Debug, Clone)]
pub struct OcrLine {
    pub text: String,
    /// Bounding box of the whole line.
    pub bbox: Rect,
    /// One box per `char` of `text`, when the engine provides them.
    pub char_boxes: Option<Vec<Rect>>,
    pub confidence: f32,
}

/// Anything that can find text lines in an image.
pub trait TextLocator: Send + Sync {
    fn locate(&self, image: &RgbImage) -> Result<Vec<OcrLine>, OcrError>;
    /// Short engine description for logs and the UI.
    fn name(&self) -> String;
}

#[derive(Debug, thiserror::Error)]
pub enum OcrError {
    #[error("OCR model not found: {0}")]
    ModelMissing(String),
    #[error("OCR failed: {0}")]
    Engine(String),
}

/// A region to be masked in an image or video frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Detection {
    pub rect: Rect,
    pub class: Class,
    pub rule_id: Arc<str>,
    pub rule_name: Arc<str>,
}

/// Options for turning text findings into pixel regions.
#[derive(Debug, Clone, Copy)]
pub struct MapOptions {
    /// Extra margin around each region, as a fraction of the line height.
    pub pad_ratio: f32,
    /// Minimum margin in pixels.
    pub min_pad: i32,
    /// Also scan pairs of adjacent lines joined together, to catch secrets
    /// that wrap onto the next line.
    pub join_adjacent_lines: bool,
    /// Run the layout heuristics (form labels, address blocks, columns, …).
    /// Off when checking an already masked output, where labels whose values
    /// are hidden would otherwise point at other text.
    pub layout: bool,
}

impl Default for MapOptions {
    fn default() -> Self {
        MapOptions {
            pad_ratio: 0.25,
            min_pad: 3,
            join_adjacent_lines: true,
            layout: true,
        }
    }
}

/// Scan OCR lines and return the pixel regions to mask.
///
/// Rules run on each line; layout heuristics (form labels, address blocks,
/// table columns, repeated names) then add what the rules alone miss.
pub fn detect_in_lines(scanner: &Scanner, lines: &[OcrLine], opt: MapOptions) -> Vec<Detection> {
    let mut hits = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        for f in scanner.scan(&line.text) {
            hits.push(LineHit {
                line: i,
                start: f.start,
                end: f.end,
                class: f.class,
                rule_id: f.rule_id,
                rule_name: f.rule_name,
            });
        }
    }
    let extra = layout::layout_hits(scanner, lines, &hits, opt.layout);
    let mut out: Vec<Detection> = hits
        .into_iter()
        .chain(extra)
        .filter(|x| x.end > x.start || lines[x.line].text.is_empty())
        .map(|x| {
            let line = &lines[x.line];
            let rect = if line.text.is_empty() {
                line.bbox
            } else {
                span_rect(line, x.start, x.end)
            };
            Detection {
                rect: pad(rect, line.bbox.h, opt),
                class: x.class,
                rule_id: x.rule_id,
                rule_name: x.rule_name,
            }
        })
        .collect();
    if opt.join_adjacent_lines {
        out.extend(detect_wrapped(scanner, lines, opt));
    }
    out
}

/// Secrets that wrap: join each line with the line just below it (same left
/// edge, close vertically) and mask both parts of any finding that crosses
/// the join.
fn detect_wrapped(scanner: &Scanner, lines: &[OcrLine], opt: MapOptions) -> Vec<Detection> {
    let mut out = Vec::new();
    for (i, a) in lines.iter().enumerate() {
        let Some(b) = lines.iter().enumerate().find_map(|(j, b)| {
            let below = b.bbox.y >= a.bbox.y + (a.bbox.h as i32) / 2
                && b.bbox.y <= a.bottom_plus(a.bbox.h as i32);
            let aligned = (b.bbox.x - a.bbox.x).abs() <= a.bbox.h as i32;
            (j != i && below && aligned).then_some(b)
        }) else {
            continue;
        };
        let joined = format!("{}{}", a.text, b.text);
        let cut = a.text.len();
        for f in scanner.scan(&joined) {
            // Catch-all rules would match words glued across the join
            // ("70ms" + "log" = "70mslog"): only specific rules count here.
            if f.start < cut && f.end > cut && !f.fallback {
                let ra = span_rect(a, f.start, cut);
                let rb = span_rect(b, 0, f.end - cut);
                for (r, h) in [(ra, a.bbox.h), (rb, b.bbox.h)] {
                    out.push(Detection {
                        rect: pad(r, h, opt),
                        class: f.class,
                        rule_id: f.rule_id.clone(),
                        rule_name: f.rule_name.clone(),
                    });
                }
            }
        }
    }
    out
}

trait BottomPlus {
    fn bottom_plus(&self, extra: i32) -> i32;
}

impl BottomPlus for OcrLine {
    fn bottom_plus(&self, extra: i32) -> i32 {
        self.bbox.bottom() + extra
    }
}

fn pad(r: Rect, line_h: u32, opt: MapOptions) -> Rect {
    let p = ((line_h as f32 * opt.pad_ratio).ceil() as i32).max(opt.min_pad);
    r.pad(p)
}

/// Pixel rectangle of the byte range `start..end` of a line's text.
pub fn span_rect(line: &OcrLine, start: usize, end: usize) -> Rect {
    let c0 = line.text[..start].chars().count();
    let c1 = line.text[..end].chars().count();
    let n = line.text.chars().count().max(1);
    if let Some(boxes) = &line.char_boxes
        && boxes.len() == n
        && c1 > c0
    {
        return boxes[c0..c1]
            .iter()
            .fold(Rect::default(), |acc, b| acc.union(b))
            // Character boxes can be tighter than the glyphs: keep the full
            // line height.
            .union(&Rect::new(boxes[c0].x, line.bbox.y, 1, line.bbox.h));
    }
    // Proportional estimate, rounded outward. Wide (CJK) characters count
    // double so that mixed lines are estimated better.
    let weight = |s: &str| -> f32 {
        s.chars()
            .map(|c| if c.is_ascii() { 1.0 } else { 2.0 })
            .sum()
    };
    let total = weight(&line.text).max(1.0);
    let w0 = weight(&line.text[..start]);
    let w1 = weight(&line.text[..end]);
    let bx = line.bbox.x as f32;
    let bw = line.bbox.w as f32;
    Rect::from_corners(
        bx + bw * w0 / total,
        line.bbox.y as f32,
        bx + bw * w1 / total,
        line.bbox.bottom() as f32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Engine;

    #[test]
    fn proportional_span() {
        let line = OcrLine {
            text: "key=AKIAIOSFODNN7EXAMPLE".into(),
            bbox: Rect::new(0, 0, 240, 20),
            char_boxes: None,
            confidence: 1.0,
        };
        let r = span_rect(&line, 4, line.text.len());
        assert_eq!(r, Rect::new(40, 0, 200, 20));
    }

    #[test]
    fn wrapped_secret_is_caught() {
        let e = Engine::builtin();
        let p = e.profile("log_analysis").unwrap();
        let s = e.scanner(p);
        let lines = vec![
            OcrLine {
                text: "export KEY=AKIAIOSFOD".into(),
                bbox: Rect::new(10, 10, 210, 20),
                char_boxes: None,
                confidence: 1.0,
            },
            OcrLine {
                text: "NN7EXAMPLE".into(),
                bbox: Rect::new(10, 32, 100, 20),
                char_boxes: None,
                confidence: 1.0,
            },
        ];
        let d = detect_in_lines(&s, &lines, MapOptions::default());
        assert_eq!(d.len(), 2, "{d:?}");
        assert!(d.iter().all(|x| x.class == Class::Secret));
    }
}
