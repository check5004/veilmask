//! A toy font and its reader, so that tests can check pixels without OCR
//! models: each character is 16 columns, black or white by the bits of its
//! UTF-16 code, between a red and a blue column.

use image::{Rgb, RgbImage};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use veilmask_core::Rect;
use veilmask_core::ocr::{OcrError, OcrLine, TextLocator};

pub const H: u32 = 14;
const RED: Rgb<u8> = Rgb([255, 0, 0]);
const BLUE: Rgb<u8> = Rgb([0, 0, 255]);

pub fn page(w: u32, h: u32) -> RgbImage {
    RgbImage::from_pixel(w, h, Rgb([255; 3]))
}

pub fn write(img: &mut RgbImage, x: i32, y: i32, text: &str) {
    let mut cols = vec![RED];
    for u in text.encode_utf16() {
        cols.extend((0..16).map(|b| {
            if u >> b & 1 == 1 {
                Rgb([0; 3])
            } else {
                Rgb([255; 3])
            }
        }));
    }
    cols.push(BLUE);
    for (i, c) in cols.iter().enumerate() {
        for dy in 0..H as i32 {
            let (px, py) = (x + i as i32, y + dy);
            if px >= 0 && py >= 0 && (px as u32) < img.width() && (py as u32) < img.height() {
                img.put_pixel(px as u32, py as u32, *c);
            }
        }
    }
}

#[derive(Default)]
pub struct ToyOcr {
    pub calls: AtomicUsize,
    pub fail: AtomicBool,
    /// Read lines of which only a part of the height shows in parts, with a
    /// gap between them.
    pub half_blind: AtomicBool,
}

impl TextLocator for ToyOcr {
    /// Reads a line if any of its pixel rows is intact.
    fn locate(&self, img: &RgbImage) -> Result<Vec<OcrLine>, OcrError> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        if self.fail.load(Ordering::Relaxed) {
            return Err(OcrError::Engine("test".into()));
        }
        let mut out: Vec<OcrLine> = Vec::new();
        for y in 0..img.height() {
            for x in 0..img.width() {
                if *img.get_pixel(x, y) != RED {
                    continue;
                }
                let mut units = Vec::new();
                let mut cx = x + 1;
                let end = loop {
                    if cx >= img.width() {
                        break None;
                    }
                    if *img.get_pixel(cx, y) == BLUE {
                        break Some(cx);
                    }
                    if cx + 16 > img.width() {
                        break None;
                    }
                    units.push((0..16).fold(0u16, |u, b| {
                        u | ((img.get_pixel(cx + b, y)[0] < 128) as u16) << b
                    }));
                    cx += 16;
                };
                let Some(end) = end else { continue };
                let text = String::from_utf16_lossy(&units);
                let known = out.iter_mut().find(|l| {
                    l.bbox.x == x as i32 && l.bbox.bottom() == y as i32 && l.text == text
                });
                if let Some(l) = known {
                    l.bbox.h += 1;
                    continue;
                }
                out.push(OcrLine {
                    text,
                    bbox: Rect::new(x as i32, y as i32, end - x + 1, 1),
                    char_boxes: None,
                    confidence: 1.0,
                });
            }
        }
        if self.half_blind.load(Ordering::Relaxed) {
            out = out.into_iter().flat_map(in_parts).collect();
        }
        Ok(out)
    }

    fn name(&self) -> String {
        "toy".into()
    }
}

fn in_parts(l: OcrLine) -> Vec<OcrLine> {
    let n = l.text.chars().count();
    if l.bbox.h >= H || n < 12 {
        return vec![l];
    }
    let part = |from: usize, to: usize| OcrLine {
        text: l.text.chars().skip(from).take(to - from).collect(),
        bbox: Rect::new(
            l.bbox.x + 1 + 16 * from as i32,
            l.bbox.y,
            16 * (to - from) as u32,
            l.bbox.h,
        ),
        ..l.clone()
    };
    vec![part(0, 4), part(n - 6, n)]
}

/// Everything readable in `img`.
pub fn read(img: &RgbImage) -> Vec<String> {
    ToyOcr::default()
        .locate(img)
        .unwrap()
        .into_iter()
        .map(|l| l.text)
        .collect()
}
