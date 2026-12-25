//! Bilinear resizing with the sampling of `image::imageops::resize` and
//! `FilterType::Triangle`: when shrinking, every source pixel counts.

use image::RgbImage;

struct Taps {
    start: usize,
    weights: Vec<f32>,
}

fn taps(input: u32, output: u32) -> Vec<Taps> {
    let ratio = input as f32 / output as f32;
    let scale = ratio.max(1.0);
    (0..output)
        .map(|out| {
            let center = (out as f32 + 0.5) * ratio;
            let start = ((center - scale).floor() as i64).clamp(0, input as i64 - 1);
            let end = ((center + scale).ceil() as i64).clamp(start + 1, input as i64);
            let center = center - 0.5;
            let mut weights: Vec<f32> = (start..end)
                .map(|i| (1.0 - ((i as f32 - center) / scale).abs()).max(0.0))
                .collect();
            let sum: f32 = weights.iter().sum();
            weights.iter_mut().for_each(|w| *w /= sum);
            Taps {
                start: start as usize,
                weights,
            }
        })
        .collect()
}

pub fn resize(img: &RgbImage, w: u32, h: u32) -> RgbImage {
    let (sw, sh) = img.dimensions();
    if (sw, sh) == (w, h) {
        return img.clone();
    }
    let src = img.as_raw();
    let stride = sw as usize * 3;
    let columns = (sw != w).then(|| taps(sw, w));
    let rows = taps(sh, h);
    let mut out = vec![0u8; w as usize * h as usize * 3];
    let mut line = vec![0f32; stride];
    for (row, dst) in rows.iter().zip(out.chunks_exact_mut(w as usize * 3)) {
        line.fill(0.0);
        for (i, &weight) in row.weights.iter().enumerate() {
            let from = &src[(row.start + i) * stride..][..stride];
            for (a, &b) in line.iter_mut().zip(from) {
                *a += b as f32 * weight;
            }
        }
        match &columns {
            None => {
                for (d, &v) in dst.iter_mut().zip(&line) {
                    *d = to_u8(v);
                }
            }
            Some(columns) => {
                for (d, tap) in dst.as_chunks_mut::<3>().0.iter_mut().zip(columns) {
                    let mut v = [0f32; 3];
                    let from = &line[tap.start * 3..][..tap.weights.len() * 3];
                    for (p, &weight) in from.as_chunks::<3>().0.iter().zip(&tap.weights) {
                        v[0] += p[0] * weight;
                        v[1] += p[1] * weight;
                        v[2] += p[2] * weight;
                    }
                    *d = v.map(to_u8);
                }
            }
        }
    }
    RgbImage::from_raw(w, h, out).expect("size matches")
}

fn to_u8(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;
    use image::imageops::{self, FilterType};

    #[test]
    fn same_as_the_image_crate() {
        let img = RgbImage::from_fn(97, 61, |x, y| {
            Rgb([(x * 37 + y * 11) as u8, (x * y) as u8, (x ^ y) as u8])
        });
        for (w, h) in [(97, 61), (128, 64), (97, 96), (40, 61), (33, 17)] {
            let a = resize(&img, w, h);
            let b = imageops::resize(&img, w, h, FilterType::Triangle);
            let most = a.as_raw().iter().zip(b.as_raw());
            let most = most.map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            assert!(most <= 1, "{w}x{h}: {most}");
        }
    }
}
