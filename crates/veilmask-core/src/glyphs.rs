//! Fitting the boxes of single characters to the pixels.
//!
//! An OCR engine knows only roughly where one character ends and the next
//! begins. A mask that ends in the middle of a line would leave a sliver of
//! its last character visible, or cover part of the next one. The gaps
//! between the characters are in the picture, so the ends are moved there.

use crate::geometry::Rect;
use crate::ocr::OcrLine;
use image::RgbImage;

/// Summed difference of the colour channels from which a pixel is ink and
/// not paper. Low, so that the soft edges of a glyph count as well.
const INK: u32 = 48;
/// A row with more ink than this is a rule or an underline, not text.
const RULE: f32 = 0.9;
/// How far from the engine's place to look, as a fraction of the line height.
const REACH: f32 = 0.25;
/// Cost of moving one line height away from the engine's place. Ink costs 1
/// in a column with as much of it as usual.
const DISTANCE_COST: f32 = 3.0;
/// Places that cost up to this much more than the best one may be the true
/// end as well.
const DOUBT: f32 = 0.5;

/// Move the character boxes of `line` to the gaps between the glyphs.
///
/// Where the end of a character is in doubt, its box and the next one both
/// cover all likely places, so that no part of it shows when only one of the
/// two is masked. The first and the last box reach the ends of the line.
pub fn fit_char_boxes(image: &RgbImage, line: &mut OcrLine) {
    let n = line.text.chars().count();
    let Some(boxes) = line.char_boxes.as_mut().filter(|b| n > 0 && b.len() == n) else {
        return;
    };
    let Some(area) = line.bbox.clip(image.width(), image.height()) else {
        return;
    };
    // Boxes side by side make no sense for vertical text.
    if n > 1 && area.h > 2 * area.w {
        return;
    }
    let ink = ink_columns(image, area);
    let (left, right) = (line.bbox.x, line.bbox.right());
    let mut spans = vec![(left, right); n];
    for (i, b) in boxes.windows(2).enumerate() {
        let at = (b[0].right() + b[1].x) as f32 / 2.0;
        let (from, to) = character_end(&ink, at - area.x as f32, line.bbox.h as f32);
        spans[i].1 = area.x + to;
        spans[i + 1].0 = area.x + from;
    }
    for (b, (x0, x1)) in boxes.iter_mut().zip(spans) {
        let x0 = x0.clamp(left, right);
        let x1 = x1.clamp(x0, right);
        *b = Rect::new(x0, line.bbox.y, (x1 - x0) as u32, line.bbox.h);
    }
}

/// The columns between which a character ends that the engine lets end at
/// `at`, for a line of height `h`.
fn character_end(ink: &[f32], at: f32, h: f32) -> (i32, i32) {
    let last = ink.len() as i32 - 1;
    let from = ((at - REACH * h) as i32).clamp(0, last);
    let to = ((at + REACH * h) as i32).clamp(from, last);
    let cost = |x: i32| {
        ink[x as usize].min(1.5) + DISTANCE_COST * (x as f32 + 0.5 - at).abs() / h.max(1.0)
    };
    let best = (from..=to).map(cost).fold(f32::INFINITY, f32::min);
    let likely = |x: &i32| cost(*x) <= best + DOUBT;
    let first = (from..=to).find(likely).unwrap_or(from);
    let end = (from..=to).rfind(likely).unwrap_or(to);
    (first, end + 1)
}

/// How much ink each column of `area` holds. 1 is the median of the columns
/// that have any.
fn ink_columns(image: &RgbImage, area: Rect) -> Vec<f32> {
    let paper = paper_colour(image, area);
    let mut columns = vec![0u32; area.w as usize];
    for y in 0..area.h {
        let row: Vec<u32> = (0..area.w)
            .map(|x| {
                let p = image.get_pixel(area.x as u32 + x, area.y as u32 + y).0;
                let d: u32 = (0..3).map(|c| p[c].abs_diff(paper[c]) as u32).sum();
                if d > INK { d } else { 0 }
            })
            .collect();
        let count = row.iter().filter(|&&d| d > 0).count();
        if count as f32 > area.w as f32 * RULE {
            continue;
        }
        for (c, d) in columns.iter_mut().zip(row) {
            *c += d;
        }
    }
    let mut inked: Vec<u32> = columns.iter().copied().filter(|&c| c > 0).collect();
    inked.sort_unstable();
    let usual = inked.get(inked.len() / 2).copied().unwrap_or(1) as f32;
    columns.iter().map(|&c| c as f32 / usual).collect()
}

/// The most common colour, which is the paper: glyphs cover less than half of
/// the box of a line.
fn paper_colour(image: &RgbImage, area: Rect) -> [u8; 3] {
    let mut bins = vec![(0u32, [0u32; 3]); 4096];
    for y in area.y as u32..area.bottom() as u32 {
        for x in area.x as u32..area.right() as u32 {
            let p = image.get_pixel(x, y).0;
            let key = p.iter().fold(0, |k, &c| k << 4 | (c >> 4) as usize);
            let (n, sum) = &mut bins[key];
            *n += 1;
            for c in 0..3 {
                sum[c] += p[c] as u32;
            }
        }
    }
    let (n, sum) = bins.iter().max_by_key(|b| b.0).expect("bins");
    sum.map(|s| (s / (*n).max(1)) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ocr::span_rect;
    use image::Rgb;

    /// Glyphs as solid blocks at `glyphs` (from, to), on white, and a line
    /// over them whose characters the engine lets end at `ends`.
    fn line(glyphs: &[(i32, i32)], ends: &[i32], text: &str) -> (RgbImage, OcrLine) {
        let mut img = RgbImage::from_pixel(300, 40, Rgb([255, 255, 255]));
        for &(from, to) in glyphs {
            for (x, y) in (from..to).flat_map(|x| (12..28).map(move |y| (x, y))) {
                img.put_pixel(x as u32, y, Rgb([90, 90, 90]));
            }
        }
        let bounds: Vec<i32> = [&[10], ends, &[210]].concat();
        let line = OcrLine {
            text: text.into(),
            bbox: Rect::new(10, 8, 200, 24),
            char_boxes: Some(
                bounds
                    .windows(2)
                    .map(|b| Rect::new(b[0], 8, (b[1] - b[0]) as u32, 24))
                    .collect(),
            ),
            confidence: 1.0,
        };
        (img, line)
    }

    fn fitted(glyphs: &[(i32, i32)], ends: &[i32], text: &str) -> Vec<(i32, i32)> {
        let (img, mut l) = line(glyphs, ends, text);
        fit_char_boxes(&img, &mut l);
        let boxes = l.char_boxes.unwrap();
        boxes.iter().map(|b| (b.x, b.right())).collect()
    }

    #[test]
    fn ends_move_to_the_gaps() {
        // The engine cuts 3 px off the first glyph and 2 px off the third.
        let glyphs = [(14, 30), (33, 49), (52, 68)];
        let b = fitted(&glyphs, &[27, 54], "abc");
        for (b, g) in b.iter().zip(glyphs) {
            assert!(b.0 <= g.0 && b.1 >= g.1, "{b:?} does not cover {g:?}");
        }
        // Without reaching into the next glyph.
        assert!(b[0].1 <= 33 && b[1].0 >= 30, "{b:?}");
        assert!(b[1].1 <= 52 && b[2].0 >= 49, "{b:?}");
        assert_eq!((b[0].0, b[2].1), (10, 210));
    }

    #[test]
    fn a_wide_gap_is_not_masked_as_a_whole() {
        let b = fitted(&[(14, 30), (100, 116)], &[60], "ab");
        assert!(b[0].1 >= 60 && b[0].1 < 70, "{b:?}");
        assert!(b[1].0 <= 60 && b[1].0 > 50, "{b:?}");
    }

    #[test]
    fn touching_glyphs_overlap() {
        let b = fitted(&[(14, 74)], &[44], "ab");
        assert!(b[0].1 > 45 && b[1].0 < 43, "{b:?}");
    }

    #[test]
    fn a_rule_under_the_text_is_not_ink() {
        let (mut img, mut l) = line(&[(14, 30), (33, 49)], &[28], "ab");
        for x in 0..300 {
            img.put_pixel(x, 30, Rgb([0, 0, 0]));
        }
        fit_char_boxes(&img, &mut l);
        assert!(span_rect(&l, 0, 1).right() >= 30);
        assert!(span_rect(&l, 0, 1).right() <= 33);
    }

    #[test]
    fn odd_lines_do_no_harm() {
        // Boxes that do not match the text are left alone.
        let (img, mut l) = line(&[(14, 30)], &[], "ab");
        let before = l.char_boxes.clone();
        fit_char_boxes(&img, &mut l);
        assert_eq!(l.char_boxes, before);
        // A line that reaches out of the picture.
        let (img, mut l) = line(&[(14, 30)], &[40], "ab");
        l.bbox.x = -20;
        l.bbox.w = 2000;
        fit_char_boxes(&img, &mut l);
        assert_eq!(l.char_boxes.unwrap()[1].right(), 1980);
    }
}
