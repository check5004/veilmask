//! Tracking of manual masks across frames.
//!
//! A manual mask follows its content when the content scrolls or is dragged.
//! When the tracker loses the content it does not let go: the mask stays
//! where it was and is enlarged to cover every candidate position, and the
//! frame is reported so the user can check it.

use crate::motion::{self, Shift};
use image::RgbImage;
use serde::{Deserialize, Serialize};
use veilmask_core::{Class, Rect};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ManualMask {
    /// Rectangle at `start` frame.
    pub rect: Rect,
    pub class: Class,
    /// First frame (inclusive).
    pub start: u64,
    /// Last frame (inclusive). `u64::MAX` = until the end.
    pub end: u64,
    /// Follow the content when it moves.
    pub track: bool,
}

#[derive(Debug, Clone)]
pub struct TrackState {
    pub rect: Rect,
    pub lost: bool,
}

/// Move `rect` from `prev` to `cur`. Tries the known frame shifts first,
/// then a local template search.
pub fn step(prev: &RgbImage, cur: &RgbImage, rect: Rect, shifts: &[Shift]) -> TrackState {
    for s in std::iter::once((0, 0)).chain(shifts.iter().copied()) {
        let moved = rect.translate(s.0, s.1);
        if motion::region_matches(prev, cur, moved, s, 0.1) {
            return TrackState {
                rect: moved,
                lost: false,
            };
        }
    }
    if let Some((s, score)) = template_search(prev, cur, rect, 48)
        && score >= 0.8
    {
        return TrackState {
            rect: rect.translate(s.0, s.1),
            lost: false,
        };
    }
    // Lost: cover the old place and every candidate place.
    let mut r = rect;
    for s in shifts {
        r = r.union(&rect.translate(s.0, s.1));
    }
    TrackState {
        rect: r.pad(8),
        lost: true,
    }
}

/// Search for the content of `rect` (in `prev`) inside `cur`, within
/// `radius` pixels, on a 2x-subsampled grey image. Returns the best shift
/// and its normalised cross-correlation.
fn template_search(
    prev: &RgbImage,
    cur: &RgbImage,
    rect: Rect,
    radius: i32,
) -> Option<(Shift, f32)> {
    let (w, h) = (cur.width() as i32, cur.height() as i32);
    let r = rect.clip(cur.width(), cur.height())?;
    let step = 2;
    let gray = |img: &RgbImage, x: i32, y: i32| -> f32 {
        let p = img.get_pixel(x as u32, y as u32);
        (p[0] as f32 * 3.0 + p[1] as f32 * 6.0 + p[2] as f32) / 10.0
    };
    let mut tpl = Vec::new();
    let mut y = r.y;
    while y < r.bottom() {
        let mut x = r.x;
        while x < r.right() {
            tpl.push(gray(prev, x, y));
            x += step;
        }
        y += step;
    }
    let n = tpl.len() as f32;
    if n < 16.0 {
        return None;
    }
    let tm = tpl.iter().sum::<f32>() / n;
    let tv: f32 = tpl.iter().map(|v| (v - tm) * (v - tm)).sum::<f32>();
    if tv < 1.0 {
        return None; // flat region: nothing to track
    }
    let mut best: Option<(Shift, f32)> = None;
    let mut dy = -radius;
    while dy <= radius {
        let mut dx = -radius;
        while dx <= radius {
            if r.x + dx < 0 || r.y + dy < 0 || r.right() + dx > w || r.bottom() + dy > h {
                dx += step;
                continue;
            }
            let mut vals = Vec::with_capacity(tpl.len());
            let mut y = r.y;
            while y < r.bottom() {
                let mut x = r.x;
                while x < r.right() {
                    vals.push(gray(cur, x + dx, y + dy));
                    x += step;
                }
                y += step;
            }
            let m = vals.iter().sum::<f32>() / n;
            let mut num = 0.0;
            let mut var = 0.0;
            for (a, b) in tpl.iter().zip(&vals) {
                num += (a - tm) * (b - m);
                var += (b - m) * (b - m);
            }
            let score = if var > 0.0 {
                num / (tv.sqrt() * var.sqrt())
            } else {
                0.0
            };
            if best.is_none_or(|(_, s)| score > s) {
                best = Some(((dx, dy), score));
            }
            dx += step;
        }
        dy += step;
    }
    best
}
