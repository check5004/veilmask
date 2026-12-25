//! Cutting a line of text out of the picture, upright.

use crate::det::{Point, Quad, bounds, order};
use image::{Rgb, RgbImage, imageops};

/// `None` for a box without area.
pub fn cut(img: &RgbImage, quad: &Quad) -> Option<RgbImage> {
    let (x0, y0, x1, y1) = bounds(quad);
    let (left, top) = (x0.max(0.0) as u32, y0.max(0.0) as u32);
    let right = x1.min(img.width() as f32) as u32;
    let bottom = y1.min(img.height() as f32) as u32;
    if right <= left || bottom <= top {
        return None;
    }
    let (w, h) = (right - left, bottom - top);
    let part = imageops::crop_imm(img, left, top, w, h).to_image();
    let q = order(quad.map(|p| Point {
        x: p.x - left as f32,
        y: p.y - top as f32,
    }));
    let (fw, fh) = (w as f32, h as f32);
    let upright = [(0.0, 0.0), (fw, 0.0), (fw, fh), (0.0, fh)].map(|(x, y)| Point { x, y });
    let line = if q == upright {
        part
    } else {
        straighten(&part, &q)?
    };
    // Tall boxes hold vertical text.
    Some(if line.height() as f32 >= line.width() as f32 * 1.5 {
        imageops::rotate270(&line)
    } else {
        line
    })
}

/// Undo the perspective of a tilted box.
fn straighten(img: &RgbImage, q: &Quad) -> Option<RgbImage> {
    let dist = |a: Point, b: Point| (a.x - b.x).hypot(a.y - b.y);
    let w = dist(q[0], q[1]).max(dist(q[2], q[3])).round();
    let h = dist(q[0], q[3]).max(dist(q[1], q[2])).round();
    if w < 1.0 || h < 1.0 {
        return None;
    }
    let to = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].map(|(x, y)| Point { x, y });
    let m = homography(&to, q)?;
    Some(RgbImage::from_fn(w as u32, h as u32, |x, y| {
        let (x, y) = (x as f64, y as f64);
        let z = m[6] * x + m[7] * y + 1.0;
        if z.abs() < 1e-9 {
            return *img.get_pixel(0, 0);
        }
        cubic(
            img,
            ((m[0] * x + m[1] * y + m[2]) / z) as f32,
            ((m[3] * x + m[4] * y + m[5]) / z) as f32,
        )
    }))
}

/// The projective map that takes `from` to `to`, without its last element,
/// which is 1.
fn homography(from: &Quad, to: &Quad) -> Option<[f64; 8]> {
    let mut a = [[0f64; 9]; 8];
    for (i, (f, t)) in from.iter().zip(to).enumerate() {
        let (x, y, u, v) = (f.x as f64, f.y as f64, t.x as f64, t.y as f64);
        a[2 * i] = [x, y, 1.0, 0.0, 0.0, 0.0, -x * u, -y * u, u];
        a[2 * i + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -x * v, -y * v, v];
    }
    for i in 0..8 {
        let pivot = (i..8).max_by(|&r, &s| a[r][i].abs().total_cmp(&a[s][i].abs()))?;
        if a[pivot][i].abs() < 1e-9 {
            return None;
        }
        a.swap(i, pivot);
        for r in 0..8 {
            if r != i {
                let f = a[r][i] / a[i][i];
                let row = a[i];
                for (v, p) in a[r].iter_mut().zip(row) {
                    *v -= f * p;
                }
            }
        }
    }
    Some(std::array::from_fn(|i| a[i][8] / a[i][i]))
}

fn cubic(img: &RgbImage, x: f32, y: f32) -> Rgb<u8> {
    fn weights(d: f32) -> [f32; 4] {
        const A: f32 = -0.5;
        let near = |t: f32| (A + 2.0) * t * t * t - (A + 3.0) * t * t + 1.0;
        let far = |t: f32| A * t * t * t - 5.0 * A * t * t + 8.0 * A * t - 4.0 * A;
        [far(d + 1.0), near(d), near(1.0 - d), far(2.0 - d)]
    }
    let (x0, y0) = (x.floor(), y.floor());
    let (wx, wy) = (weights(x - x0), weights(y - y0));
    let mut sum = [0f32; 3];
    for (j, &b) in wy.iter().enumerate() {
        let yy = (y0 as i32 - 1 + j as i32).clamp(0, img.height() as i32 - 1) as u32;
        for (i, &a) in wx.iter().enumerate() {
            let xx = (x0 as i32 - 1 + i as i32).clamp(0, img.width() as i32 - 1) as u32;
            let p = img.get_pixel(xx, yy);
            for (s, &v) in sum.iter_mut().zip(&p.0) {
                *s += a * b * v as f32;
            }
        }
    }
    Rgb(sum.map(|v| v.round().clamp(0.0, 255.0) as u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(p: [(f32, f32); 4]) -> Quad {
        p.map(|(x, y)| Point { x, y })
    }

    #[test]
    fn upright_boxes_are_copied() {
        let img = RgbImage::from_fn(60, 40, |x, y| Rgb([x as u8, y as u8, 7]));
        let c = cut(&img, &quad([(10., 5.), (50., 5.), (50., 20.), (10., 20.)])).unwrap();
        assert_eq!(c.dimensions(), (40, 15));
        assert_eq!(c.get_pixel(0, 0).0, [10, 5, 7]);
        assert!(cut(&img, &quad([(10., 5.), (10., 5.), (10., 20.), (10., 20.)])).is_none());
    }

    #[test]
    fn tilted_boxes_are_straightened() {
        // A picture whose red value is the distance along a 1:10 slope.
        let n = (1.01f32).sqrt();
        let img = RgbImage::from_fn(120, 60, |x, y| {
            Rgb([((x as f32 + y as f32 * 0.1) / n) as u8, 0, 0])
        });
        let q = quad([(10., 10.), (90., 18.), (88., 38.), (8., 30.)]);
        let c = cut(&img, &q).unwrap();
        assert_eq!(c.dimensions(), (80, 20));
        for x in [5u32, 40, 70] {
            let column: Vec<u8> = (2..18).map(|y| c.get_pixel(x, y)[0]).collect();
            let spread = column.iter().max().unwrap() - column.iter().min().unwrap();
            assert!(spread <= 2, "column {x}: {column:?}");
        }
    }
}
