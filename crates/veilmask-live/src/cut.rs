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
            for (sum, v) in bins[bin].1.iter_mut().zip(p) {
                *sum += v as u32;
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

/// What a block shows next to an edge.
struct Block {
    x: i32,
    w: i32,
    paper: [u8; 3],
    /// Rows of ink, counted from the edge up to the first gap.
    depth: i32,
    /// Pixels of ink in the row at the edge.
    touching: i32,
    /// First row with ink, if any (counted from the edge).
    ink_from: Option<i32>,
}

/// Text that touches `edge`, going away from it in direction `dir`. `edge`
/// lies between two rows: the first row looked at is `edge` for `dir` 1 and
/// `edge - 1` for -1. Inside the picture, only the columns where the
/// background really changes at `edge` count.
fn pieces(img: &RgbImage, edge: i32, dir: i32, out: &mut Vec<(Rect, [u8; 3])>) {
    let w = img.width() as i32;
    let blocks: Vec<Option<Block>> = (0..w)
        .step_by(BLOCK as usize)
        .map(|x| block(img, x, (w - x).min(BLOCK as i32), edge, dir))
        .collect();
    // Neighbouring blocks with ink are one piece of text: it is hidden as a
    // whole or not at all.
    let mut used = vec![false; blocks.len()];
    for seed in 0..blocks.len() {
        if used[seed] || blocks[seed].as_ref().is_none_or(|b| b.touching == 0) {
            continue;
        }
        let (mut from, mut to) = (seed, seed);
        let mut depth = blocks[seed].as_ref().map_or(0, |b| b.depth);
        loop {
            let joins = |i: usize| {
                blocks
                    .get(i)
                    .and_then(|b| b.as_ref())
                    .filter(|b| b.ink_from.is_some_and(|y| y < depth))
                    .map(|b| b.depth)
            };
            if let Some(d) = from.checked_sub(1).and_then(&joins) {
                from -= 1;
                depth = depth.max(d);
            } else if let Some(d) = joins(to + 1) {
                to += 1;
                depth = depth.max(d);
            } else {
                break;
            }
        }
        used[from..=to].fill(true);
        let text = || blocks[from..=to].iter().flatten();
        let (ink, width) = text().fold((0, 0), |(i, w), b| (i + b.touching, w + b.w));
        if (ink as f32) < width as f32 * CUT_INK {
            continue; // only a descender
        }
        let top = if dir > 0 { edge } else { edge - depth };
        out.extend(text().map(|b| (Rect::new(b.x, top, b.w as u32, depth as u32), b.paper)));
    }
}

fn block(img: &RgbImage, x: i32, w: i32, edge: i32, dir: i32) -> Option<Block> {
    let h = img.height() as i32;
    // Row `i`, counted from the edge.
    let row = |i: i32| if dir > 0 { edge + i } else { edge - 1 - i };
    let near = if dir > 0 { edge } else { edge - MAX_TEXT };
    let paper = main_colour(img, Rect::new(x, near, w as u32, MAX_TEXT as u32));
    let ink = |i: i32| {
        let y = row(i);
        if y < 0 || y >= h {
            return 0;
        }
        (x..x + w)
            .filter(|&x| differs(img.get_pixel(x as u32, y as u32).0, paper))
            .count() as i32
    };
    let solid = |i: i32| ink(i) * 10 >= w * 9;
    if (0..h).contains(&row(-1)) && !solid(-1) {
        return None;
    }
    // A thin window frame is not part of the text.
    let start = (0..3).find(|&i| !solid(i)).unwrap_or(0);
    let (mut depth, mut blank, mut i) = (0, 0, start);
    let mut ink_from = None;
    while i <= MAX_TEXT {
        if ink(i) > 0 {
            ink_from = ink_from.or(Some(i));
            if blank < GAP {
                depth = i + 1;
            }
            blank = if blank < GAP { 0 } else { blank };
        } else {
            blank += 1;
        }
        if blank >= GAP && ink_from.is_some() {
            break;
        }
        i += 1;
    }
    let touching = ink(start);
    (depth <= MAX_TEXT).then_some(Block {
        x,
        w,
        paper,
        depth,
        touching,
        ink_from,
    })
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
    fn a_line_flush_with_the_edge_stays_whole() {
        let mut img = RgbImage::from_pixel(400, 200, Rgb([250; 3]));
        text(&mut img, 40, 185);
        // One descender down to a window frame of one pixel.
        for y in 197..199 {
            img.put_pixel(90, y, Rgb([20; 3]));
        }
        for x in 0..400 {
            img.put_pixel(x, 199, Rgb([90; 3]));
        }
        assert_eq!(painted(img.clone(), &[Rect::new(40, 185, 200, 12)]), img);
        // Cut by the same frame.
        let mut img = RgbImage::from_pixel(400, 200, Rgb([250; 3]));
        text(&mut img, 40, 190);
        for x in 0..400 {
            img.put_pixel(x, 199, Rgb([90; 3]));
        }
        let out = painted(img, &[]);
        assert!((0..199).all(|y| (0..400).all(|x| out.get_pixel(x, y).0 == [250; 3])));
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
