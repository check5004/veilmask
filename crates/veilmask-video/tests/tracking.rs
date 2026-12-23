//! Manual masks must stay on their content while it scrolls or is dragged.
//!
//! Each scenario renders a synthetic screen (a window with a fixed header
//! over a desktop; the window shows part of a long "page" of text-like
//! blocks), moves things around frame by frame, and checks that the mask the
//! user drew on frame 0 covers the visible part of its content on every frame.

use image::{Rgb, RgbImage};
use veilmask_core::Rect;
use veilmask_video::motion::{self, Gray};
use veilmask_video::track;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }
    fn range(&mut self, lo: u32, hi: u32) -> u32 {
        lo + self.next() % (hi - lo)
    }
}

/// A long page: rows of dark "glyph" blocks on white, 24 px apart.
fn page(w: u32, h: u32, seed: u64) -> RgbImage {
    let mut r = Rng(seed);
    let mut img = RgbImage::from_pixel(w, h, Rgb([250, 250, 250]));
    let mut y = 6;
    while y + 14 < h {
        let mut x = 8 + r.range(0, 40);
        let end = w - 8 - r.range(0, 200);
        while x + 10 < end {
            let gw = r.range(5, 10);
            let gh = r.range(9, 13);
            let shade = r.range(20, 90) as u8;
            for yy in y + (13 - gh)..y + 13 {
                for xx in x..x + gw {
                    img.put_pixel(xx, yy, Rgb([shade, shade, shade + 20]));
                }
            }
            x += gw + r.range(1, 4);
            if r.next().is_multiple_of(7) {
                x += 8; // word gap
            }
        }
        y += 24;
    }
    img
}

fn desktop(w: u32, h: u32) -> RgbImage {
    RgbImage::from_fn(w, h, |x, y| {
        let v = ((x / 40 + y / 40) % 2 * 30 + 60) as u8;
        Rgb([v, v + 30, v + 60])
    })
}

/// What is on screen in one frame.
#[derive(Clone, Copy)]
struct View {
    /// Window position on the desktop.
    wx: i32,
    wy: i32,
    /// Scroll offset into the page.
    oy: i32,
    /// Mouse pointer position, if drawn.
    cursor: Option<(i32, i32)>,
}

struct Scene {
    desk: RgbImage,
    page: RgbImage,
    win_w: u32,
    win_h: u32,
    header: u32,
    /// The sensitive word, in page coordinates.
    word: Rect,
    noise: bool,
}

impl Scene {
    fn render(&self, v: View, frame: u32) -> RgbImage {
        let mut img = self.desk.clone();
        let (fw, fh) = img.dimensions();
        let mut put = |x: i32, y: i32, p: Rgb<u8>| {
            if x >= 0 && y >= 0 && (x as u32) < fw && (y as u32) < fh {
                img.put_pixel(x as u32, y as u32, p);
            }
        };
        for y in 0..self.win_h as i32 {
            for x in 0..self.win_w as i32 {
                let p = if (y as u32) < self.header {
                    // Fixed header with a title.
                    if y > 10 && y < 22 && x > 12 && x < 160 && (x / 7) % 2 == 0 {
                        Rgb([230, 230, 240])
                    } else {
                        Rgb([40, 44, 60])
                    }
                } else {
                    let py = y - self.header as i32 + v.oy;
                    if py >= 0 && (py as u32) < self.page.height() {
                        *self.page.get_pixel(x as u32, py as u32)
                    } else {
                        Rgb([250, 250, 250])
                    }
                };
                put(v.wx + x, v.wy + y, p);
            }
        }
        if let Some((cx, cy)) = v.cursor {
            for y in 0..18 {
                for x in 0..=(y / 2) {
                    put(cx + x, cy + y, Rgb([0, 0, 0]));
                }
            }
        }
        if self.noise {
            // Compression-like noise.
            let mut r = Rng(frame as u64 * 7919 + 1);
            for p in img.pixels_mut() {
                let d = (r.next() % 5) as i32 - 2;
                for c in p.0.iter_mut() {
                    *c = (*c as i32 + d).clamp(0, 255) as u8;
                }
            }
        }
        img
    }

    /// Visible part of the word on screen, if any.
    fn word_on_screen(&self, v: View) -> Option<Rect> {
        let content = Rect::new(
            v.wx,
            v.wy + self.header as i32,
            self.win_w,
            self.win_h - self.header,
        );
        let r = self.word.translate(v.wx, v.wy + self.header as i32 - v.oy);
        let r = r.intersect(&content)?;
        let (fw, fh) = self.desk.dimensions();
        r.clip(fw, fh)
    }
}

/// Shifts as the video pipeline computes them.
fn shifts(prev: &RgbImage, cur: &RgbImage) -> Vec<motion::Shift> {
    if motion::changed_fraction(prev, cur) < 0.02 {
        return Vec::new();
    }
    let (a, b) = (Gray::from_rgb(prev, 384), Gray::from_rgb(cur, 384));
    let coarse = motion::candidate_shifts(&a, &b, 3);
    motion::refine_shifts(prev, cur, &coarse, a.scale.ceil() as i32 + 1)
}

struct Outcome {
    missed: Vec<usize>,
    lost: usize,
    max_inflation: f32,
}

fn run(scene: &Scene, views: &[View]) -> Outcome {
    let mut rect = scene.word_on_screen(views[0]).unwrap().pad(2);
    let mut state = track::Tracker::new(rect);
    let mut prev = scene.render(views[0], 0);
    let mut missed = Vec::new();
    let mut max_inflation: f32 = 1.0;
    let mut lost = 0;
    let word_area = scene.word.pad(2).area() as f32;
    for (i, v) in views.iter().enumerate().skip(1) {
        let cur = scene.render(*v, i as u32);
        let s = shifts(&prev, &cur);
        let st = state.step(&prev, &cur, &s);
        rect = st.rect;
        lost += st.lost as usize;
        if let Some(w) = scene.word_on_screen(*v) {
            let covered = rect.x <= w.x
                && rect.y <= w.y
                && rect.right() >= w.right()
                && rect.bottom() >= w.bottom();
            if !covered {
                missed.push(i);
            }
            max_inflation = max_inflation.max(rect.area() as f32 / word_area);
        }
        prev = cur;
    }
    Outcome {
        missed,
        lost,
        max_inflation,
    }
}

fn scene(noise: bool) -> Scene {
    Scene {
        desk: desktop(960, 600),
        page: page(560, 3000, 42),
        win_w: 560,
        win_h: 420,
        header: 40,
        word: Rect::new(150, 24 * 9 - 2, 120, 16),
        noise,
    }
}

fn views(n: usize, f: impl Fn(usize) -> View) -> Vec<View> {
    (0..n).map(f).collect()
}

const BASE: View = View {
    wx: 100,
    wy: 80,
    oy: 0,
    cursor: None,
};

fn check(name: &str, scene: &Scene, v: &[View], max_inflation: f32) {
    let o = run(scene, v);
    eprintln!(
        "{name}: missed {} of {} frames {:?}, unsure {}, max inflation {:.1}x",
        o.missed.len(),
        v.len() - 1,
        &o.missed[..o.missed.len().min(10)],
        o.lost,
        o.max_inflation
    );
    assert!(o.missed.is_empty(), "{name}: mask left its content");
    assert!(
        o.max_inflation <= max_inflation,
        "{name}: mask grew {:.1}x",
        o.max_inflation
    );
}

#[test]
fn scroll() {
    let s = scene(false);
    check(
        "scroll",
        &s,
        &views(40, |i| View {
            oy: 12 * i as i32,
            ..BASE
        }),
        3.0,
    );
}

#[test]
fn scroll_with_noise() {
    let s = scene(true);
    check(
        "scroll+noise",
        &s,
        &views(40, |i| View {
            oy: 12 * i as i32,
            ..BASE
        }),
        3.0,
    );
}

#[test]
fn page_down_jumps() {
    let s = scene(false);
    // 90 px per frame: beyond a small local search.
    check(
        "jumps",
        &s,
        &views(6, |i| View {
            oy: 90 * i as i32,
            ..BASE
        }),
        3.0,
    );
}

#[test]
fn drag_window() {
    let s = scene(false);
    check(
        "drag",
        &s,
        &views(25, |i| View {
            wx: 100 + 9 * i as i32,
            wy: 80 + 4 * i as i32,
            ..BASE
        }),
        3.0,
    );
}

#[test]
fn fast_drag() {
    let s = scene(false);
    check(
        "fast drag",
        &s,
        &views(5, |i| View {
            wx: 20 + 70 * i as i32,
            wy: 80 - 15 * i as i32,
            ..BASE
        }),
        3.0,
    );
}

#[test]
fn pointer_over_the_word() {
    let s = scene(false);
    check(
        "pointer",
        &s,
        &views(30, |i| View {
            oy: 6 * i as i32,
            cursor: Some((100 + 150 + 5 * i as i32, 80 + 40 + 24 * 9 - 6 * i as i32)),
            ..BASE
        }),
        3.0,
    );
}

#[test]
fn scroll_out_and_back() {
    let s = scene(false);
    // The word leaves the window at the top and comes back.
    let v = views(61, |i| {
        let t = if i <= 30 { i } else { 60 - i } as i32;
        View { oy: 15 * t, ..BASE }
    });
    check("out and back", &s, &v, 3.0);
}

#[test]
fn small_pane_on_a_big_screen() {
    // The scrolling window is a small part of the frame, so little changes
    // per frame and the global motion search is skipped.
    let s = Scene {
        desk: desktop(1920, 1080),
        win_w: 360,
        win_h: 300,
        ..scene(false)
    };
    check(
        "small pane",
        &s,
        &views(30, |i| View {
            wx: 700,
            wy: 400,
            oy: 10 * i as i32,
            cursor: None,
        }),
        3.0,
    );
}

#[test]
fn drag_past_the_screen_edge_and_back() {
    let s = scene(false);
    let v = views(41, |i| {
        let t = if i <= 20 { i } else { 40 - i } as i32;
        View {
            wx: 100 - 20 * t,
            wy: 80 + 3 * t,
            ..BASE
        }
    });
    check("off the edge and back", &s, &v, 3.0);
}
