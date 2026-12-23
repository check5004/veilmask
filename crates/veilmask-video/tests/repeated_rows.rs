//! A list whose rows look the same (the same e-mail address on every row)
//! scrolled by whole rows: a detection carried over must stay on its own
//! text, which moved, and not only on the identical row that took its place.

use image::{Rgb, RgbImage};
use std::sync::Mutex;
use veilmask_core::ocr::OcrError;
use veilmask_core::{Engine, OcrLine, Rect, TextLocator};
use veilmask_video::{Analyzer, AnalyzerOptions};

const ROW: i32 = 24;
const TOKEN: Rgb<u8> = Rgb([200, 0, 0]);

/// "Reads" red blocks as an e-mail address, other dark blocks as words.
/// A block cut by the edge of the image is read only in part.
struct FakeOcr {
    calls: Mutex<u32>,
}

impl TextLocator for FakeOcr {
    fn locate(&self, img: &RgbImage) -> Result<Vec<OcrLine>, OcrError> {
        *self.calls.lock().unwrap() += 1;
        let (w, h) = img.dimensions();
        let mut out = Vec::new();
        for (color, text) in [
            (TOKEN, "yamada.taro@corp-mail.jp"),
            (Rgb([40, 40, 40]), "Member"),
        ] {
            let mut y = 0;
            while y < h {
                let xs: Vec<u32> = (0..w).filter(|&x| *img.get_pixel(x, y) == color).collect();
                if xs.is_empty() {
                    y += 1;
                    continue;
                }
                let y0 = y;
                while y < h && (0..w).any(|x| *img.get_pixel(x, y) == color) {
                    y += 1;
                }
                let (x0, x1) = (xs[0], *xs.last().unwrap() + 1);
                let cut = x0 == 0 || x1 == w || y0 == 0 || y == h;
                let t = if cut { &text[..4] } else { text };
                out.push(OcrLine {
                    text: t.into(),
                    bbox: Rect::new(x0 as i32, y0 as i32, x1 - x0, y - y0),
                    char_boxes: None,
                    confidence: 0.99,
                });
            }
        }
        Ok(out)
    }

    fn name(&self) -> String {
        "fake".into()
    }
}

/// Screen: a list of identical rows (label + address) starting at `top`,
/// scrolled up by `oy`. Rows above `top` are hidden behind nothing: the list
/// simply starts lower on the first frame (a page header scrolled away).
fn frame(oy: i32) -> RgbImage {
    let (w, h) = (640u32, 400u32);
    let mut img = RgbImage::from_pixel(w, h, Rgb([250, 250, 250]));
    for k in 0..40 {
        let y = 200 + k * ROW - oy;
        for yy in y..y + 12 {
            if yy < 0 || yy >= h as i32 {
                continue;
            }
            for x in 40..110 {
                img.put_pixel(x, yy as u32, Rgb([40, 40, 40]));
            }
            for x in 140..300 {
                img.put_pixel(x, yy as u32, TOKEN);
            }
        }
    }
    img
}

fn tokens_on_screen(oy: i32) -> Vec<Rect> {
    (0..40)
        .map(|k| Rect::new(140, 200 + k * ROW - oy, 160, 12))
        .filter(|r| r.y >= 0 && r.bottom() <= 400)
        .collect()
}

#[test]
fn identical_rows_scrolled_by_whole_rows_stay_masked() {
    let ocr = FakeOcr {
        calls: Mutex::new(0),
    };
    let e = Engine::builtin();
    let p = e.profile("strict").unwrap();
    let mut a = Analyzer::new(&ocr, e.scanner(p), AnalyzerOptions::default());
    // Mouse-wheel steps of three rows.
    for (i, oy) in (0..12).map(|i| i * 3 * ROW).enumerate() {
        let r = a.analyze(&frame(oy));
        for t in tokens_on_screen(oy) {
            let covered = r.detections.iter().any(|d| {
                d.rect.x <= t.x
                    && d.rect.y <= t.y
                    && d.rect.right() >= t.right()
                    && d.rect.bottom() >= t.bottom()
            });
            assert!(covered, "frame {i}: address at y={} is not masked", t.y);
        }
        // Carrying a box to every place that fits must not pile them up.
        assert!(
            r.detections.len() <= 2 * 400 / ROW as usize,
            "frame {i}: {} boxes",
            r.detections.len()
        );
    }
}
