//! Motion analysis between consecutive frames.
//!
//! * Phase correlation on a downscaled grey image proposes a few candidate
//!   shifts (page scroll, a dragged window, ...).
//! * Every pixel of the new frame is then checked at full resolution: it is
//!   "explained" if it equals the previous frame at the same place or at one
//!   of the shifted places. Rows with unexplained pixels are "dirty" and must
//!   be analysed again. Nothing is assumed about content we have not seen.

use image::RgbImage;
use rustfft::FftPlanner;
use rustfft::num_complex::Complex32;
use veilmask_core::Rect;

/// Integer pixel shift (content moved by +dx, +dy).
pub type Shift = (i32, i32);

/// Downscaled grey image.
#[derive(Debug, Clone)]
pub struct Gray {
    pub w: usize,
    pub h: usize,
    pub data: Vec<f32>,
    /// Full-resolution pixels per downscaled pixel.
    pub scale: f32,
}

impl Gray {
    pub fn from_rgb(img: &RgbImage, max_w: usize) -> Gray {
        let (fw, fh) = (img.width() as usize, img.height() as usize);
        let step = fw.div_ceil(max_w).max(1);
        let w = fw / step;
        let h = fh / step;
        let mut data = vec![0f32; w * h];
        let raw = img.as_raw();
        for y in 0..h {
            for x in 0..w {
                let mut s = 0u32;
                for yy in 0..step {
                    let row = (y * step + yy) * fw;
                    for xx in 0..step {
                        let i = (row + x * step + xx) * 3;
                        s += raw[i] as u32 * 3 + raw[i + 1] as u32 * 6 + raw[i + 2] as u32;
                    }
                }
                data[y * w + x] = s as f32 / (10.0 * (step * step) as f32);
            }
        }
        Gray {
            w,
            h,
            data,
            scale: step as f32,
        }
    }
}

fn fft2d(planner: &mut FftPlanner<f32>, buf: &mut [Complex32], w: usize, h: usize, inverse: bool) {
    let row_fft = if inverse {
        planner.plan_fft_inverse(w)
    } else {
        planner.plan_fft_forward(w)
    };
    for row in buf.chunks_mut(w) {
        row_fft.process(row);
    }
    let col_fft = if inverse {
        planner.plan_fft_inverse(h)
    } else {
        planner.plan_fft_forward(h)
    };
    let mut col = vec![Complex32::new(0.0, 0.0); h];
    for x in 0..w {
        for y in 0..h {
            col[y] = buf[y * w + x];
        }
        col_fft.process(&mut col);
        for y in 0..h {
            buf[y * w + x] = col[y];
        }
    }
}

/// Up to `n` candidate shifts (in full-resolution pixels) from `prev` to `cur`,
/// strongest first. (0, 0) is not included unless it is a peak.
pub fn candidate_shifts(prev: &Gray, cur: &Gray, n: usize) -> Vec<Shift> {
    let (w, h) = (prev.w, prev.h);
    if w < 8 || h < 8 || cur.w != w || cur.h != h {
        return Vec::new();
    }
    let window = |x: usize, y: usize| -> f32 {
        let wx = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * x as f32 / (w - 1) as f32).cos();
        let wy = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * y as f32 / (h - 1) as f32).cos();
        wx * wy
    };
    let mean = |g: &Gray| g.data.iter().sum::<f32>() / g.data.len() as f32;
    let (ma, mb) = (mean(prev), mean(cur));
    let mut a: Vec<Complex32> = Vec::with_capacity(w * h);
    let mut b: Vec<Complex32> = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let win = window(x, y);
            a.push(Complex32::new((prev.data[y * w + x] - ma) * win, 0.0));
            b.push(Complex32::new((cur.data[y * w + x] - mb) * win, 0.0));
        }
    }
    let mut planner = FftPlanner::new();
    fft2d(&mut planner, &mut a, w, h, false);
    fft2d(&mut planner, &mut b, w, h, false);
    // Normalised cross-power spectrum.
    let mut r: Vec<Complex32> = a
        .iter()
        .zip(&b)
        .map(|(fa, fb)| {
            let c = fb * fa.conj();
            let m = c.norm();
            if m > 1e-6 {
                c / m
            } else {
                Complex32::new(0.0, 0.0)
            }
        })
        .collect();
    fft2d(&mut planner, &mut r, w, h, true);
    let mag: Vec<f32> = r.iter().map(|c| c.re).collect();

    // Peaks with simple non-maximum suppression.
    let mut idx: Vec<usize> = (0..mag.len()).collect();
    idx.sort_by(|&i, &j| mag[j].total_cmp(&mag[i]));
    let mut peaks: Vec<(usize, usize)> = Vec::new();
    for i in idx.into_iter().take(64) {
        let (px, py) = (i % w, i / w);
        let near = peaks.iter().any(|&(qx, qy)| {
            let dx = (px as i64 - qx as i64).rem_euclid(w as i64);
            let dy = (py as i64 - qy as i64).rem_euclid(h as i64);
            dx.min(w as i64 - dx) <= 2 && dy.min(h as i64 - dy) <= 2
        });
        if !near {
            peaks.push((px, py));
        }
        if peaks.len() >= n {
            break;
        }
    }
    peaks
        .into_iter()
        .map(|(px, py)| {
            let sx = if px > w / 2 {
                px as i32 - w as i32
            } else {
                px as i32
            };
            let sy = if py > h / 2 {
                py as i32 - h as i32
            } else {
                py as i32
            };
            (
                (sx as f32 * prev.scale).round() as i32,
                (sy as f32 * prev.scale).round() as i32,
            )
        })
        .collect()
}

/// Per-pixel tolerance: sum of absolute RGB differences. Absorbs video
/// compression noise; text edges differ far more than this.
pub const PIXEL_TOLERANCE: u32 = 36;

#[inline]
fn px_eq(a: &[u8], ai: usize, b: &[u8], bi: usize) -> bool {
    let d = (a[ai] as i32 - b[bi] as i32).unsigned_abs()
        + (a[ai + 1] as i32 - b[bi + 1] as i32).unsigned_abs()
        + (a[ai + 2] as i32 - b[bi + 2] as i32).unsigned_abs();
    d <= PIXEL_TOLERANCE
}

/// Refine coarse candidate shifts at full resolution: test the
/// neighbourhood of each candidate on sampled pixels and keep the shifts that
/// explain most of them.
///
/// Only sampled pixels that changed in place are tested (the static
/// background says nothing about motion), and the exact candidate is tried
/// first: when it already explains almost everything, the neighbourhood is
/// not searched.
pub fn refine_shifts(prev: &RgbImage, cur: &RgbImage, coarse: &[Shift], radius: i32) -> Vec<Shift> {
    let samples = changed_samples(prev, cur, 7, 3);
    if samples.len() < 64 {
        return Vec::new();
    }
    let mut out: Vec<Shift> = Vec::new();
    for &(cx, cy) in coarse {
        if (cx, cy) == (0, 0) {
            continue;
        }
        let exact = match_ratio(prev, cur, &samples, (cx, cy));
        let mut best: Option<(Shift, f32)> = Some(((cx, cy), exact));
        // A shift off by a pixel can still explain most samples of
        // blocky content, so the direct neighbours are always compared.
        for dy in -1..=1 {
            for dx in -1..=1 {
                let s = (cx + dx, cy + dy);
                if s == (0, 0) || (dx, dy) == (0, 0) {
                    continue;
                }
                let score = match_ratio(prev, cur, &samples, s);
                if best.is_none_or(|(_, b)| score > b) {
                    best = Some((s, score));
                }
            }
        }
        if best.is_some_and(|(_, b)| b < 0.9) {
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    let s = (cx + dx, cy + dy);
                    if s == (0, 0) || (dx, dy) == (0, 0) {
                        continue;
                    }
                    let score = match_ratio(prev, cur, &samples, s);
                    if best.is_none_or(|(_, b)| score > b) {
                        best = Some((s, score));
                    }
                }
            }
        }
        if let Some((s, score)) = best
            && score > 0.5
            && !out.contains(&s)
        {
            out.push(s);
        }
    }
    out
}

/// Sampled pixel positions (every `row_step`-th row, every `col_step`-th
/// column) whose colour changed in place.
fn changed_samples(
    prev: &RgbImage,
    cur: &RgbImage,
    row_step: usize,
    col_step: usize,
) -> Vec<(i32, i32)> {
    let (w, h) = (cur.width() as i32, cur.height() as i32);
    let (p, c) = (prev.as_raw(), cur.as_raw());
    let mut out = Vec::new();
    let mut y = 0;
    while y < h {
        let mut x = 0;
        while x < w {
            let ci = ((y * w + x) * 3) as usize;
            if !px_eq(c, ci, p, ci) {
                out.push((x, y));
            }
            x += col_step as i32;
        }
        y += row_step as i32;
    }
    out
}

/// Fraction of `samples` (pixels that changed in place) where
/// `cur(x, y) == prev(x-dx, y-dy)`. Samples whose source lies outside the
/// frame are not counted.
fn match_ratio(prev: &RgbImage, cur: &RgbImage, samples: &[(i32, i32)], (dx, dy): Shift) -> f32 {
    let (w, h) = (cur.width() as i32, cur.height() as i32);
    let (p, c) = (prev.as_raw(), cur.as_raw());
    let mut hit = 0u32;
    let mut total = 0u32;
    for &(x, y) in samples {
        let (sx, sy) = (x - dx, y - dy);
        if sx < 0 || sy < 0 || sx >= w || sy >= h {
            continue;
        }
        total += 1;
        let ci = ((y * w + x) * 3) as usize;
        if px_eq(c, ci, p, ((sy * w + sx) * 3) as usize) {
            hit += 1;
        }
    }
    if total < 64 {
        0.0
    } else {
        hit as f32 / total as f32
    }
}

/// Fraction of sampled pixels that changed in place: a cheap first look
/// that lets the caller skip motion estimation when almost nothing changed
/// (a moving mouse pointer, a ticking clock).
pub fn changed_fraction(prev: &RgbImage, cur: &RgbImage) -> f32 {
    let n = changed_samples(prev, cur, 4, 4).len();
    let total = (cur.width() as usize).div_ceil(4) * (cur.height() as usize).div_ceil(4);
    n as f32 / total.max(1) as f32
}

/// Result of comparing a frame with the previous one.
#[derive(Debug, Clone, Default)]
pub struct ChangeMap {
    /// Shifts (other than 0,0) that explain part of the frame.
    pub shifts: Vec<Shift>,
    /// Row ranges `[start, end)` with pixels that no shift explains.
    pub dirty_rows: Vec<(u32, u32)>,
    /// Fraction of all pixels that are unexplained.
    pub dirty_fraction: f32,
    /// `TILE`x`TILE` tiles with at least `min_px` unexplained pixels.
    pub dirty_tiles: Vec<Rect>,
}

/// Tile size of `ChangeMap::dirty_tiles`.
pub const TILE: u32 = 32;

impl ChangeMap {
    pub fn is_static(&self) -> bool {
        self.dirty_rows.is_empty()
    }
}

/// Compare `cur` with `prev` using the given shifts. A row is dirty when at
/// least `min_px` of its pixels are unexplained.
pub fn change_map(prev: &RgbImage, cur: &RgbImage, shifts: &[Shift], min_px: u32) -> ChangeMap {
    change_map_ignoring(prev, cur, shifts, min_px, &[])
}

/// [`change_map`], with the pixels of `cur` inside `ignore` counted as
/// explained.
pub fn change_map_ignoring(
    prev: &RgbImage,
    cur: &RgbImage,
    shifts: &[Shift],
    min_px: u32,
    ignore: &[Rect],
) -> ChangeMap {
    let (w, h) = (cur.width() as i32, cur.height() as i32);
    // Per row, the x ranges to ignore.
    let mut ignored_x: Vec<Vec<(i32, i32)>> = Vec::new();
    if !ignore.is_empty() {
        ignored_x = vec![Vec::new(); h as usize];
        for r in ignore {
            let Some(c) = r.clip(w as u32, h as u32) else {
                continue;
            };
            for y in c.y..c.bottom() {
                ignored_x[y as usize].push((c.x, c.right()));
            }
        }
    }
    let ignored_x = &ignored_x;
    let (p, c) = (prev.as_raw(), cur.as_raw());
    let tiles_x = (w as u32).div_ceil(TILE) as usize;
    let tiles_y = (h as u32).div_ceil(TILE) as usize;
    // Rows are independent: split them over threads.
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .clamp(1, 16);
    let chunk = (h as usize).div_ceil(threads).max(1) as i32;
    let parts: Vec<(Vec<u32>, Vec<u32>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads as i32)
            .map(|t| {
                scope.spawn(move || {
                    let (y0, y1) = (t * chunk, ((t + 1) * chunk).min(h));
                    let mut row_counts = Vec::with_capacity((y1 - y0).max(0) as usize);
                    let mut tile_count = vec![0u32; tiles_x * tiles_y];
                    for y in y0..y1 {
                        let mut count = 0u32;
                        let row = y * w;
                        let skip: &[(i32, i32)] = ignored_x
                            .get(y as usize)
                            .map(|v| v.as_slice())
                            .unwrap_or(&[]);
                        for x in 0..w {
                            let ci = ((row + x) * 3) as usize;
                            if px_eq(c, ci, p, ci) {
                                continue;
                            }
                            if skip.iter().any(|&(a, b)| x >= a && x < b) {
                                continue;
                            }
                            let explained = shifts.iter().any(|&(dx, dy)| {
                                let (sx, sy) = (x - dx, y - dy);
                                sx >= 0
                                    && sy >= 0
                                    && sx < w
                                    && sy < h
                                    && px_eq(c, ci, p, ((sy * w + sx) * 3) as usize)
                            });
                            if !explained {
                                count += 1;
                                tile_count[(y as u32 / TILE) as usize * tiles_x
                                    + (x as u32 / TILE) as usize] += 1;
                            }
                        }
                        row_counts.push(count);
                    }
                    (row_counts, tile_count)
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut tile_count = vec![0u32; tiles_x * tiles_y];
    let mut row_counts = Vec::with_capacity(h as usize);
    for (rows, tiles) in parts {
        row_counts.extend(rows);
        for (a, b) in tile_count.iter_mut().zip(tiles) {
            *a += b;
        }
    }
    let mut dirty_rows = Vec::new();
    let mut run_start: Option<u32> = None;
    let mut unexplained_total = 0u64;
    for (y, &count) in row_counts.iter().enumerate() {
        unexplained_total += count as u64;
        let dirty = count >= min_px;
        match (dirty, run_start) {
            (true, None) => run_start = Some(y as u32),
            (false, Some(s)) => {
                dirty_rows.push((s, y as u32));
                run_start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = run_start {
        dirty_rows.push((s, h as u32));
    }
    let mut dirty_tiles = Vec::new();
    for ty in 0..tiles_y {
        for tx in 0..tiles_x {
            if tile_count[ty * tiles_x + tx] >= min_px {
                let (x0, y0) = (tx as u32 * TILE, ty as u32 * TILE);
                dirty_tiles.push(Rect::new(
                    x0 as i32,
                    y0 as i32,
                    TILE.min(w as u32 - x0),
                    TILE.min(h as u32 - y0),
                ));
            }
        }
    }
    ChangeMap {
        shifts: shifts.to_vec(),
        dirty_rows,
        dirty_fraction: unexplained_total as f32 / (w as f32 * h as f32).max(1.0),
        dirty_tiles,
    }
}

/// Regions to OCR again: dirty areas grown by `margin_x`/`margin_y`, grown
/// further to cover every known text line they touch (so a partly changed
/// line is always read as a whole), and merged where they overlap.
pub fn regions(
    dirty: &[Rect],
    known_lines: &[Rect],
    margin_x: u32,
    margin_y: u32,
    width: u32,
    height: u32,
) -> Vec<Rect> {
    let grow = |r: &Rect| {
        Rect::from_corners(
            (r.x - margin_x as i32).max(0) as f32,
            (r.y - margin_y as i32).max(0) as f32,
            (r.right() + margin_x as i32).min(width as i32) as f32,
            (r.bottom() + margin_y as i32).min(height as i32) as f32,
        )
    };
    let mut out: Vec<Rect> = dirty.iter().map(grow).collect();
    for _ in 0..4 {
        merge_overlapping(&mut out);
        let mut changed = false;
        for r in out.iter_mut() {
            for l in known_lines {
                // Lines that touch the region, with a little slack so that
                // a line just above or below is read whole too.
                if l.pad(4).intersects(r) {
                    let u = r.union(&l.pad(4));
                    let u = u.clip(width, height).unwrap_or(u);
                    if u != *r {
                        *r = u;
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    merge_overlapping(&mut out);
    out
}

fn merge_overlapping(rs: &mut Vec<Rect>) {
    loop {
        let mut merged = false;
        let mut i = 0;
        while i < rs.len() {
            let mut j = i + 1;
            while j < rs.len() {
                if rs[i].intersects(&rs[j]) {
                    let b = rs.swap_remove(j);
                    rs[i] = rs[i].union(&b);
                    merged = true;
                } else {
                    j += 1;
                }
            }
            i += 1;
        }
        if !merged {
            break;
        }
    }
}

/// Merge dirty row ranges into full-width bands, grown by `margin` rows and
/// merged when closer than `margin`.
pub fn bands(dirty_rows: &[(u32, u32)], margin: u32, width: u32, height: u32) -> Vec<Rect> {
    let mut out: Vec<(u32, u32)> = Vec::new();
    for &(s, e) in dirty_rows {
        let s = s.saturating_sub(margin);
        let e = (e + margin).min(height);
        if let Some(last) = out.last_mut()
            && s <= last.1
        {
            last.1 = last.1.max(e);
            continue;
        }
        out.push((s, e));
    }
    out.into_iter()
        .map(|(s, e)| Rect::new(0, s as i32, width, e - s))
        .collect()
}

/// Whether all pixels of `rect` in `cur` equal the pixels of `rect - shift`
/// in `prev` (allowing `max_bad` fraction of mismatches).
pub fn region_matches(
    prev: &RgbImage,
    cur: &RgbImage,
    rect: Rect,
    shift: Shift,
    max_bad: f32,
) -> bool {
    let (w, h) = (cur.width(), cur.height());
    let Some(r) = rect.clip(w, h) else {
        return true;
    };
    let (total, bad) = region_mismatch(prev, cur, r, shift);
    total == 0 || (bad as f32 / total as f32) <= max_bad
}

/// Pixels of `r` (inside the frame) compared with `prev` moved by the shift,
/// and how many of them differ. Pixels whose source lies outside the frame
/// are not counted.
pub fn region_mismatch(prev: &RgbImage, cur: &RgbImage, r: Rect, (dx, dy): Shift) -> (u64, u64) {
    let (w, h) = (cur.width(), cur.height());
    let (p, c) = (prev.as_raw(), cur.as_raw());
    let (wi, hi) = (w as i32, h as i32);
    let mut bad = 0u64;
    let mut total = 0u64;
    for y in r.y..r.bottom() {
        for x in r.x..r.right() {
            let (sx, sy) = (x - dx, y - dy);
            if sx < 0 || sy < 0 || sx >= wi || sy >= hi {
                // Newly revealed pixels: they are in dirty rows and get
                // OCR'd anyway, so they neither confirm nor refute.
                continue;
            }
            total += 1;
            let ci = ((y * wi + x) * 3) as usize;
            if !px_eq(c, ci, p, ((sy * wi + sx) * 3) as usize) {
                bad += 1;
            }
        }
    }
    (total, bad)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    /// Pseudo-random "text-like" picture.
    fn picture(w: u32, h: u32, seed: u32) -> RgbImage {
        let mut s = seed;
        RgbImage::from_fn(w, h, |_, _| {
            s = s.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let v = if (s >> 16).is_multiple_of(7) { 0 } else { 255 };
            Rgb([v, v, v])
        })
    }

    fn shifted(src: &RgbImage, dx: i32, dy: i32) -> RgbImage {
        let (w, h) = (src.width() as i32, src.height() as i32);
        RgbImage::from_fn(src.width(), src.height(), |x, y| {
            let (sx, sy) = (x as i32 - dx, y as i32 - dy);
            if sx >= 0 && sy >= 0 && sx < w && sy < h {
                *src.get_pixel(sx as u32, sy as u32)
            } else {
                Rgb([255, 0, 0])
            }
        })
    }

    #[test]
    fn detects_scroll() {
        let a = picture(320, 240, 7);
        let b = shifted(&a, 0, -24);
        let ga = Gray::from_rgb(&a, 160);
        let gb = Gray::from_rgb(&b, 160);
        let coarse = candidate_shifts(&ga, &gb, 3);
        let fine = refine_shifts(&a, &b, &coarse, 2);
        assert!(fine.contains(&(0, -24)), "coarse {coarse:?} fine {fine:?}");
        let cm = change_map(&a, &b, &fine, 3);
        // Only the newly revealed strip at the bottom is dirty.
        assert_eq!(cm.dirty_rows.len(), 1, "{:?}", cm.dirty_rows);
        assert!(cm.dirty_rows[0].0 >= 240 - 24 - 1);
    }

    #[test]
    fn static_frame_is_static() {
        let a = picture(64, 64, 1);
        assert!(change_map(&a, &a.clone(), &[], 1).is_static());
    }

    #[test]
    fn bands_merge() {
        let r = regions(
            &[Rect::new(100, 100, 32, 32), Rect::new(140, 100, 32, 32)],
            &[Rect::new(20, 110, 400, 20)],
            8,
            8,
            1000,
            500,
        );
        assert_eq!(r.len(), 1, "{r:?}");
        assert!(r[0].x <= 16 && r[0].right() >= 424, "{r:?}");
        let b = bands(&[(10, 12), (20, 22), (100, 101)], 5, 50, 120);
        assert_eq!(b, vec![Rect::new(0, 5, 50, 22), Rect::new(0, 95, 50, 11)]);
    }
}
