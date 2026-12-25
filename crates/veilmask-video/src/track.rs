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
    /// Where to mask in this frame.
    pub rect: Rect,
    /// The content could not be confirmed in this frame: the mask also
    /// covers the other places it could be.
    pub lost: bool,
}

/// Follows the content under one manual mask from frame to frame.
///
/// Each frame, every candidate motion (none, the frame's motions, the
/// motion found around the mask, the last motion, each give or take a
/// pixel) is scored on the mask's own pixels, and the one that explains them
/// best is taken, so the mask does not drift by a pixel at a time. When
/// none explains them (the content is covered, has scrolled under a fixed
/// header or out of the frame, or changed), the mask moves with the main
/// motion of the frame, so it is still on the content when that comes back,
/// and in that frame it also covers where the content was. The tracked box
/// itself never grows.
pub struct Tracker {
    /// Box of the content; may lie partly or wholly outside the frame.
    pos: Rect,
    last_motion: Shift,
    /// What the content looked like when last seen whole. A place only
    /// counts as found if it still looks like this, so a mask whose content
    /// scrolled away does not settle on whatever static picture took its
    /// place (a fixed header, say).
    template: Option<RgbImage>,
}

impl Tracker {
    pub fn new(rect: Rect) -> Tracker {
        Tracker {
            pos: rect,
            last_motion: (0, 0),
            template: None,
        }
    }

    /// The tracked box (not padded).
    pub fn rect(&self) -> Rect {
        self.pos
    }

    pub fn step(&mut self, prev: &RgbImage, cur: &RgbImage, shifts: &[Shift]) -> TrackState {
        let (w, h) = cur.dimensions();
        let old = self.pos;
        if self.template.is_none() {
            self.template = whole_crop(prev, old);
        }
        let mut cands: Vec<Shift> = vec![(0, 0)];
        let push = |s: Shift, c: &mut Vec<Shift>| {
            if !c.contains(&s) {
                c.push(s);
            }
        };
        let local = local_shifts(prev, cur, old);
        for &s in shifts
            .iter()
            .chain(local.iter())
            .chain([self.last_motion].iter())
        {
            push(s, &mut cands);
        }
        // Refine every candidate by a pixel or two.
        let base = cands.clone();
        for &(cx, cy) in &base {
            for dy in -2..=2 {
                for dx in -2..=2 {
                    push((cx + dx, cy + dy), &mut cands);
                }
            }
        }
        let visible = old.clip(w, h).map(|r| r.area()).unwrap_or(0);
        if visible >= 64 && visible * 4 >= old.area() {
            let mut best: Option<(Shift, f32)> = None;
            for &s in &cands {
                if let Some(bad) = mismatch(prev, cur, old.translate(s.0, s.1), s)
                    && best.is_none_or(|(_, b)| bad < b - 1e-6)
                {
                    best = Some((s, bad));
                }
            }
            if let Some((s, bad)) = best
                && bad <= 0.1
                && self.looks_right(cur, old.translate(s.0, s.1))
            {
                return self.found(cur, s, old);
            }
            let tpl = self
                .template
                .as_ref()
                .cloned()
                .or_else(|| whole_crop(prev, old));
            if let Some(t) = tpl
                && let Some((s, score)) = template_search(&t, cur, old, 48)
                && score >= 0.8
            {
                return self.found(cur, s, old);
            }
        } else if visible == 0 {
            // Out of the frame: keep moving with the content around it.
            let s = shifts
                .first()
                .or(local.first())
                .copied()
                .unwrap_or(self.last_motion);
            self.pos = old.translate(s.0, s.1);
            self.last_motion = s;
            return TrackState {
                rect: self.pos,
                lost: false,
            };
        }
        // Not confirmed: follow the main motion and cover both places.
        let s = shifts.first().or(local.first()).copied().unwrap_or((0, 0));
        self.moved(s, true, old)
    }

    /// Whether `at` in `cur` still shows the remembered content.
    fn looks_right(&self, cur: &RgbImage, at: Rect) -> bool {
        let Some(t) = &self.template else {
            return true;
        };
        let Some(r) = at.clip(cur.width(), cur.height()) else {
            return false;
        };
        let (mut total, mut bad) = (0u64, 0u64);
        for y in r.y..r.bottom() {
            for x in r.x..r.right() {
                let (tx, ty) = ((x - at.x) as u32, (y - at.y) as u32);
                if tx >= t.width() || ty >= t.height() {
                    continue;
                }
                total += 1;
                let (a, b) = (t.get_pixel(tx, ty).0, cur.get_pixel(x as u32, y as u32).0);
                let d: u32 = a
                    .iter()
                    .zip(b.iter())
                    .map(|(&p, &q)| (p as i32 - q as i32).unsigned_abs())
                    .sum();
                if d > motion::PIXEL_TOLERANCE {
                    bad += 1;
                }
            }
        }
        total >= 32 && (bad as f32 / total as f32) <= 0.25
    }

    fn found(&mut self, cur: &RgbImage, s: Shift, old: Rect) -> TrackState {
        let st = self.moved(s, false, old);
        // Remember the content as it looks now, when it is wholly in view.
        if let Some(t) = whole_crop(cur, self.pos) {
            self.template = Some(t);
        }
        st
    }

    fn moved(&mut self, s: Shift, lost: bool, old: Rect) -> TrackState {
        self.pos = old.translate(s.0, s.1);
        if s != (0, 0) {
            self.last_motion = s;
        }
        let rect = if lost {
            self.pos.union(&old).pad(8)
        } else {
            self.pos
        };
        TrackState { rect, lost }
    }
}

/// Fraction of the pixels of `rect` (in `cur`) that differ from `prev` moved
/// by `shift`. Pixels whose source is outside the frame are skipped; `None`
/// when too few remain to judge.
fn mismatch(prev: &RgbImage, cur: &RgbImage, rect: Rect, shift: Shift) -> Option<f32> {
    let r = rect.clip(cur.width(), cur.height())?;
    let (total, bad) = motion::region_mismatch(prev, cur, r, shift);
    (total >= 32).then_some(bad as f32 / total as f32)
}

/// Motions found in the area around `rect` only. Picks up motion that is too
/// small a part of the frame for the frame-wide search, such as a small
/// pane scrolling on a big screen.
fn local_shifts(prev: &RgbImage, cur: &RgbImage, rect: Rect) -> Vec<Shift> {
    let (w, h) = cur.dimensions();
    let m = (rect.w.max(rect.h) as i32).max(160);
    let Some(area) = Rect::new(
        rect.x - m,
        rect.y - m,
        rect.w + 2 * m as u32,
        rect.h + 2 * m as u32,
    )
    .clip(w, h) else {
        return Vec::new();
    };
    if area.w < 64 || area.h < 64 {
        return Vec::new();
    }
    let crop = |img: &RgbImage| {
        image::imageops::crop_imm(img, area.x as u32, area.y as u32, area.w, area.h).to_image()
    };
    let (a, b) = (crop(prev), crop(cur));
    if motion::changed_fraction(&a, &b) < 0.002 {
        return Vec::new();
    }
    let (ga, gb) = (
        motion::Gray::from_rgb(&a, 160),
        motion::Gray::from_rgb(&b, 160),
    );
    let coarse = motion::candidate_shifts(&ga, &gb, 2);
    motion::refine_shifts(&a, &b, &coarse, ga.scale.ceil() as i32 + 1)
}

/// `rect` of `img`, if it lies wholly inside the frame.
fn whole_crop(img: &RgbImage, rect: Rect) -> Option<RgbImage> {
    let inside = rect.x >= 0
        && rect.y >= 0
        && rect.right() <= img.width() as i32
        && rect.bottom() <= img.height() as i32
        && rect.w > 0
        && rect.h > 0;
    inside.then(|| {
        image::imageops::crop_imm(img, rect.x as u32, rect.y as u32, rect.w, rect.h).to_image()
    })
}

/// Search for `tpl` (the content of `rect`) inside `cur`, within `radius`
/// pixels of `rect`, on a 2x-subsampled grey image. Returns the best shift
/// and its normalised cross-correlation.
fn template_search(
    tpl_img: &RgbImage,
    cur: &RgbImage,
    rect: Rect,
    radius: i32,
) -> Option<(Shift, f32)> {
    let (w, h) = (cur.width() as i32, cur.height() as i32);
    if rect.w != tpl_img.width() || rect.h != tpl_img.height() {
        return None;
    }
    let r = rect;
    let step = 2;
    let gray = |img: &RgbImage, x: i32, y: i32| -> f32 {
        let p = img.get_pixel(x as u32, y as u32);
        (p[0] as f32 * 3.0 + p[1] as f32 * 6.0 + p[2] as f32) / 10.0
    };
    let mut tpl = Vec::new();
    let mut y = 0;
    while y < r.h as i32 {
        let mut x = 0;
        while x < r.w as i32 {
            tpl.push(gray(tpl_img, x, y));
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
