//! Text that is only partly visible.
//!
//! While a page scrolls, the line at the edge of the view is cut off. A
//! person can read the upper half of a line quite well, but OCR often reads
//! it wrong, and unlike in a recording there is no next frame to learn from.
//! Such lines are painted over with their own background: on screen, a line
//! simply appears once it is there as a whole.

use image::{Rgb, RgbImage};
use veilmask_core::Rect;
use veilmask_video::motion::PIXEL_TOLERANCE;

/// Width of the pieces that are looked at on their own, so that columns with
/// different backgrounds do not disturb each other.
const BLOCK: u32 = 32;
/// Anything taller is a picture or a border, not a line of text.
const MAX_TEXT: i32 = 72;
/// Empty rows that end a line of text.
const GAP: i32 = 3;
/// Fraction of a line's width that is ink where it is cut. Descenders that
/// touch a border stay well below this.
const CUT_INK: f32 = 0.08;

pub fn differs(a: [u8; 3], b: [u8; 3]) -> bool {
    (0..3).map(|i| a[i].abs_diff(b[i]) as u32).sum::<u32>() > PIXEL_TOLERANCE
}

/// The most common colour in `r` (roughly): the background of a line.
pub fn main_colour(img: &RgbImage, r: Rect) -> [u8; 3] {
    let Some(r) = r.clip(img.width(), img.height()) else {
        return [0; 3];
    };
    let mut bins = vec![(0u32, [0u32; 3]); 4096];
    for y in r.y as u32..r.bottom() as u32 {
        for x in r.x as u32..r.right() as u32 {
            let p = img.get_pixel(x, y).0;
            let bin =
                ((p[0] as usize >> 4) << 8) | ((p[1] as usize >> 4) << 4) | (p[2] as usize >> 4);
            bins[bin].0 += 1;
            for i in 0..3 {
                bins[bin].1[i] += p[i] as u32;
            }
        }
    }
    let (n, sum) = bins.into_iter().max_by_key(|b| b.0).unwrap_or_default();
    sum.map(|v| (v / n.max(1)) as u8)
}

/// Pieces of cut-off text and the background colour to paint them with.
/// `lines` are the text lines found in `img`.
pub fn cut_text(img: &RgbImage, lines: impl Iterator<Item = Rect>) -> Vec<(Rect, [u8; 3])> {
    let h = img.height() as i32;
    let mut out = Vec::new();
    // At the edges of the picture.
    pieces(img, h, -1, &mut out);
    pieces(img, 0, 1, &mut out);
    // Inside it, where a line runs into a bar or a panel border.
    for l in lines {
        let Some(l) = l.clip(img.width(), img.height()) else {
            continue;
        };
        for dir in [1, -1] {
            if let Some(edge) = border(img, l, dir) {
                pieces(img, edge, -dir, &mut out);
            }
        }
    }
    out
}

/// The row where the background of `l` ends (looking down for `dir` 1, up
/// for -1), if text runs right into it.
fn border(img: &RgbImage, l: Rect, dir: i32) -> Option<i32> {
    let paper = main_colour(img, l);
    let ink = |y: i32| {
        let n = (l.x..l.right())
            .filter(|&x| differs(img.get_pixel(x as u32, y as u32).0, paper))
            .count();
        n as f32 / l.w.max(1) as f32
    };
    let mut y = l.y + l.h as i32 / 2;
    let end = if dir > 0 { l.bottom() + 3 } else { l.y - 4 };
    let mut before = 0.0;
    while y != end && y >= 0 && y < img.height() as i32 {
        let now = ink(y);
        if now > 0.9 {
            return (before >= CUT_INK).then_some(if dir > 0 { y } else { y + 1 });
        }
        before = now;
        y += dir;
    }
    None
}

/// Text that touches `edge`, going away from it in direction `dir`. `edge`
/// lies between two rows: the first row looked at is `edge` for `dir` 1 and
/// `edge - 1` for -1. Inside the picture, only the columns where the
/// background really changes at `edge` count.
fn pieces(img: &RgbImage, edge: i32, dir: i32, out: &mut Vec<(Rect, [u8; 3])>) {
    let (w, h) = (img.width() as i32, img.height() as i32);
    let (first, beyond) = if dir > 0 {
        (edge, edge - 1)
    } else {
        (edge - 1, edge)
    };
    let mut x = 0;
    while x < w {
        let bw = (w - x).min(BLOCK as i32);
        let near = if dir > 0 { edge } else { edge - MAX_TEXT };
        let paper = main_colour(img, Rect::new(x, near, bw as u32, MAX_TEXT as u32));
        let other = |y: i32| {
            (x..x + bw)
                .filter(|&x| differs(img.get_pixel(x as u32, y as u32).0, paper))
                .count() as i32
        };
        if beyond >= 0 && beyond < h && other(beyond) * 10 < bw * 9 {
            x += bw;
            continue;
        }
        // Rows of ink from the edge on, up to the first gap.
        let (mut last, mut blank, mut y) = (None, 0, first);
        while y >= 0 && y < h && blank < GAP && (y - first).abs() <= MAX_TEXT {
            if other(y) > 0 {
                last = Some(y);
                blank = 0;
            } else {
                blank += 1;
            }
            y += dir;
        }
        if let Some(last) = last
            && (last - first).abs() < MAX_TEXT
        {
            let (top, bottom) = (first.min(last), first.max(last) + 1);
            out.push((Rect::new(x, top, bw as u32, (bottom - top) as u32), paper));
        }
        x += bw;
    }
}

pub fn paint(img: &mut RgbImage, pieces: &[(Rect, [u8; 3])]) {
    for (r, colour) in pieces {
        let Some(r) = r.clip(img.width(), img.height()) else {
            continue;
        };
        for y in r.y as u32..r.bottom() as u32 {
            for x in r.x as u32..r.right() as u32 {
                img.put_pixel(x, y, Rgb(*colour));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Something like text: 12 rows of strokes.
    fn text(img: &mut RgbImage, x0: i32, y0: i32) {
        for y in 0..12 {
            for x in 0..200 {
                let (px, py) = (x0 + x, y0 + y);
                if x % 5 == 0 && py >= 0 && (py as u32) < img.height() {
                    img.put_pixel(px as u32, py as u32, Rgb([20; 3]));
                }
            }
        }
    }

    fn painted(mut img: RgbImage, lines: &[Rect]) -> RgbImage {
        let p = cut_text(&img, lines.iter().copied());
        paint(&mut img, &p);
        img
    }

    #[test]
    fn half_lines_at_the_edges_vanish_and_whole_lines_stay() {
        let blank = RgbImage::from_pixel(400, 200, Rgb([250; 3]));
        let mut img = blank.clone();
        text(&mut img, 40, 194);
        text(&mut img, 40, -5);
        assert_eq!(painted(img.clone(), &[]), blank);
        text(&mut img, 40, 100);
        let mut want = blank;
        text(&mut want, 40, 100);
        assert_eq!(painted(img, &[Rect::new(40, 100, 200, 12)]), want);
    }

    #[test]
    fn lines_running_into_a_bar_vanish() {
        let bar = |img: &mut RgbImage| {
            for y in 150..200 {
                for x in 0..400 {
                    img.put_pixel(x, y, Rgb([40, 40, 60]));
                }
            }
        };
        let mut want = RgbImage::from_pixel(400, 200, Rgb([250; 3]));
        let mut img = want.clone();
        text(&mut img, 40, 144);
        bar(&mut img);
        bar(&mut want);
        // OCR may find only a part of the line.
        let line = Rect::new(60, 143, 90, 8);
        assert_eq!(painted(img, &[line]), want);

        // An underlined line with a gap is not cut.
        let mut img = RgbImage::from_pixel(400, 200, Rgb([250; 3]));
        text(&mut img, 40, 100);
        for x in 40..240 {
            img.put_pixel(x, 114, Rgb([20; 3]));
        }
        assert_eq!(painted(img.clone(), &[Rect::new(40, 100, 200, 16)]), img);
    }
}
