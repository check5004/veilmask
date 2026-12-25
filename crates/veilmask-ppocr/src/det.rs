//! Text detection: model input, and boxes from the model's text map.

use crate::resize::resize;
use image::{GrayImage, RgbImage, imageops};
use imageproc::contours::find_contours;

// Tuned for recall, as in `veilmask_ocr::PaddleOcr::load`: masking a little
// too much is fine, missing text is not.
const PIXEL_THRESHOLD: f32 = 0.25;
const BOX_THRESHOLD: f32 = 0.45;
const UNCLIP_RATIO: f32 = 1.8;
const MAX_CANDIDATES: usize = 3000;
const MIN_SIZE: f32 = 3.0;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

/// Corners of a line of text: top left, top right, bottom right, bottom left.
pub type Quad = [Point; 4];

pub struct Input {
    pub data: Vec<f32>,
    pub w: usize,
    pub h: usize,
}

/// Scale to at most `max_side`, round the sides to multiples of 32 and
/// normalise.
pub fn prepare(image: &RgbImage, max_side: u32) -> Input {
    let (mut w, mut h) = image.dimensions();
    let mut padded = None;
    if w + h < 64 {
        let mut p = RgbImage::new(w.max(32), h.max(32));
        imageops::replace(&mut p, image, 0, 0);
        (w, h) = p.dimensions();
        padded = Some(p);
    }
    let image = padded.as_ref().unwrap_or(image);
    let ratio = (max_side as f32 / w.max(h) as f32).min(1.0);
    let fit = |n: u32| (((n as f32 * ratio) as u32 + 16) / 32 * 32).max(32);
    let resized = resize(image, fit(w), fit(h));
    let (w, h) = (resized.width() as usize, resized.height() as usize);
    const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
    const STD: [f32; 3] = [0.229, 0.224, 0.225];
    let mut data = vec![0f32; 3 * w * h];
    // The model was trained on BGR input.
    for (c, plane) in data.chunks_exact_mut(w * h).enumerate() {
        let table: [f32; 256] = std::array::from_fn(|v| (v as f32 / 255.0 - MEAN[c]) / STD[c]);
        for (d, p) in plane.iter_mut().zip(resized.as_raw().as_chunks::<3>().0) {
            *d = table[p[2 - c] as usize];
        }
    }
    Input { data, w, h }
}

struct RotatedRect {
    center: Point,
    /// Direction of the first side.
    dir: Point,
    w: f32,
    h: f32,
}

impl RotatedRect {
    /// Corners sorted into the order of [`Quad`].
    fn corners(&self) -> Quad {
        let (u, v) = (
            self.dir,
            Point {
                x: -self.dir.y,
                y: self.dir.x,
            },
        );
        let at = |a: f32, b: f32| Point {
            x: self.center.x + u.x * a * self.w / 2.0 + v.x * b * self.h / 2.0,
            y: self.center.y + u.y * a * self.w / 2.0 + v.y * b * self.h / 2.0,
        };
        order([at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0)])
    }
}

/// Left pair and right pair by x, then each pair by y.
pub fn order(mut p: Quad) -> Quad {
    p.sort_by(|a, b| a.x.total_cmp(&b.x));
    let (tl, bl) = if p[1].y > p[0].y {
        (p[0], p[1])
    } else {
        (p[1], p[0])
    };
    let (tr, br) = if p[3].y > p[2].y {
        (p[2], p[3])
    } else {
        (p[3], p[2])
    };
    [tl, tr, br, bl]
}

fn convex_hull(points: &[Point]) -> Vec<Point> {
    let mut p = points.to_vec();
    p.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let turn = |a: Point, b: Point, c: Point| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    let half = |points: &mut dyn Iterator<Item = Point>| {
        let mut out: Vec<Point> = Vec::new();
        for q in points {
            while out.len() > 1 && turn(out[out.len() - 2], out[out.len() - 1], q) <= 0.0 {
                out.pop();
            }
            out.push(q);
        }
        out.pop();
        out
    };
    let mut hull = half(&mut p.iter().copied());
    hull.extend(half(&mut p.iter().rev().copied()));
    hull
}

/// Smallest rectangle around the points, at any angle.
fn min_area_rect(points: &[Point]) -> Option<RotatedRect> {
    let hull = convex_hull(points);
    if hull.len() < 3 {
        return None;
    }
    let mut best: Option<(f32, RotatedRect)> = None;
    for i in 0..hull.len() {
        let (a, b) = (hull[i], hull[(i + 1) % hull.len()]);
        let len = (b.x - a.x).hypot(b.y - a.y);
        if len < 1e-6 {
            continue;
        }
        let u = Point {
            x: (b.x - a.x) / len,
            y: (b.y - a.y) / len,
        };
        let (mut n0, mut n1, mut p0, mut p1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for q in &hull {
            let (dx, dy) = (q.x - a.x, q.y - a.y);
            let (n, p) = (u.x * dx + u.y * dy, -u.y * dx + u.x * dy);
            (n0, n1, p0, p1) = (n0.min(n), n1.max(n), p0.min(p), p1.max(p));
        }
        let (w, h) = (n1 - n0, p1 - p0);
        if best.as_ref().is_none_or(|(area, _)| w * h < *area) {
            let (n, p) = ((n0 + n1) / 2.0, (p0 + p1) / 2.0);
            best = Some((
                w * h,
                RotatedRect {
                    center: Point {
                        x: a.x + n * u.x - p * u.y,
                        y: a.y + n * u.y + p * u.x,
                    },
                    dir: u,
                    w,
                    h,
                },
            ));
        }
    }
    best.map(|(_, r)| r)
}

/// Mean of the map inside a quad.
fn score(map: &[f32], w: usize, h: usize, quad: &Quad) -> f32 {
    let bound = |v: f32, n: usize| v.clamp(0.0, n as f32 - 1.0) as usize;
    let xs = quad.map(|p| p.x);
    let ys = quad.map(|p| p.y);
    let min = |v: [f32; 4]| v.into_iter().fold(f32::MAX, f32::min);
    let max = |v: [f32; 4]| v.into_iter().fold(f32::MIN, f32::max);
    let (x0, x1) = (bound(min(xs).floor(), w), bound(max(xs).ceil(), w) + 1);
    let (y0, y1) = (bound(min(ys).floor(), h), bound(max(ys).ceil(), h) + 1);
    let (mut sum, mut count) = (0f32, 0usize);
    let mut cuts: Vec<f32> = Vec::with_capacity(4);
    for y in y0..y1 {
        let mid = y as f32 + 0.5;
        cuts.clear();
        for i in 0..4 {
            let (a, b) = (quad[i], quad[(i + 1) % 4]);
            if (a.y <= mid && mid < b.y) || (b.y <= mid && mid < a.y) {
                cuts.push(a.x + (mid - a.y) * (b.x - a.x) / (b.y - a.y));
            }
        }
        cuts.sort_by(f32::total_cmp);
        for pair in cuts.as_chunks::<2>().0 {
            let a = pair[0].max(x0 as f32) as usize;
            let b = pair[1].min(x1 as f32) as usize;
            if a < b {
                sum += map[y * w + a..y * w + b.min(w)].iter().sum::<f32>();
                count += b.min(w) - a;
            }
        }
    }
    if count == 0 { 0.0 } else { sum / count as f32 }
}

/// Boxes of the text lines in a `w * h` text map, in pixels of an image of
/// `image_w * image_h`.
pub fn boxes(map: &[f32], w: usize, h: usize, image_w: u32, image_h: u32) -> Vec<Quad> {
    let mask = GrayImage::from_raw(
        w as u32,
        h as u32,
        map.iter()
            .map(|&v| if v > PIXEL_THRESHOLD { 255 } else { 0 })
            .collect(),
    )
    .expect("size matches");
    let (sx, sy) = (image_w as f32 / w as f32, image_h as f32 / h as f32);
    let mut out = Vec::new();
    for contour in find_contours::<u32>(&mask).into_iter().take(MAX_CANDIDATES) {
        let points: Vec<Point> = contour
            .points
            .iter()
            .map(|p| Point {
                x: p.x as f32,
                y: p.y as f32,
            })
            .collect();
        let Some(mut r) = min_area_rect(&points) else {
            continue;
        };
        if r.w.min(r.h) < MIN_SIZE || score(map, w, h, &r.corners()) < BOX_THRESHOLD {
            continue;
        }
        // The model marks the core of a line only. Growing a rectangle with
        // round corners and taking the smallest rectangle around the result
        // is the same as moving its sides.
        let grow = r.w * r.h * UNCLIP_RATIO / (2.0 * (r.w + r.h));
        r.w += 2.0 * grow;
        r.h += 2.0 * grow;
        if r.w.min(r.h) < MIN_SIZE + 2.0 {
            continue;
        }
        out.push(r.corners().map(|p| Point {
            x: (p.x * sx).round().clamp(0.0, image_w as f32),
            y: (p.y * sy).round().clamp(0.0, image_h as f32),
        }));
    }
    out
}

pub fn bounds(q: &Quad) -> (f32, f32, f32, f32) {
    let x = q.iter().map(|p| p.x);
    let y = q.iter().map(|p| p.y);
    (
        x.clone().fold(f32::MAX, f32::min),
        y.clone().fold(f32::MAX, f32::min),
        x.fold(f32::MIN, f32::max),
        y.fold(f32::MIN, f32::max),
    )
}

/// Top to bottom; boxes within 10 pixels of each other left to right.
pub fn sort_reading_order(quads: &mut [Quad]) {
    let key = |q: &Quad| {
        let (x, y, _, _) = bounds(q);
        (x, y)
    };
    quads.sort_by(|a, b| {
        let ((ax, ay), (bx, by)) = (key(a), key(b));
        ay.total_cmp(&by).then(ax.total_cmp(&bx))
    });
    for i in 0..quads.len().saturating_sub(1) {
        for j in (0..=i).rev() {
            let ((ax, ay), (bx, by)) = (key(&quads[j]), key(&quads[j + 1]));
            if (by - ay).abs() < 10.0 && bx < ax {
                quads.swap(j, j + 1);
            } else {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_and_grows_a_box() {
        let (w, h) = (200, 100);
        let mut map = vec![0f32; w * h];
        for y in 40..50 {
            for x in 20..120 {
                map[y * w + x] = 0.9;
            }
        }
        let b = boxes(&map, w, h, 400, 200);
        assert_eq!(b.len(), 1);
        let (x0, y0, x1, y1) = bounds(&b[0]);
        // 99 x 9 grown by 99 * 9 * 1.8 / 216 = 7.4 on each side, times two.
        assert_eq!((x0, y0, x1, y1), (25.0, 65.0, 253.0, 113.0));
    }

    #[test]
    fn weak_text_is_dropped() {
        let mut map = vec![0f32; 100 * 100];
        map[4000..4080].fill(0.3);
        assert!(boxes(&map, 100, 100, 100, 100).is_empty());
    }

    #[test]
    fn tilted_text_keeps_its_angle() {
        let points: Vec<Point> = [(0.0, 0.0), (100.0, 20.0), (96.0, 40.0), (-4.0, 20.0)]
            .map(|(x, y)| Point { x, y })
            .to_vec();
        let c = min_area_rect(&points).unwrap().corners();
        assert!(
            (c[0].x - 0.0).abs() < 0.5 && (c[0].y - 0.0).abs() < 0.5,
            "{c:?}"
        );
        assert!(
            (c[1].x - 100.0).abs() < 0.5 && (c[1].y - 20.0).abs() < 0.5,
            "{c:?}"
        );
    }
}
