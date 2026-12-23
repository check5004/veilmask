//! Masking of a live sequence of frames.
//!
//! What is guaranteed for every frame that comes out:
//! * the pixels shown are the pixels that were compared and read: changes
//!   too small to count as a change are not shown either (they are held back
//!   until they add up, so slowly fading-in text cannot slip through);
//! * every known text line is either confirmed pixel by pixel (in place or
//!   moved by a scroll) or read again, at every place where it may stand;
//! * every pixel that the previous frame does not explain is read, together
//!   with the lines next to it;
//! * a line of text that is cut off by an edge is not shown;
//! * if OCR fails, the whole frame is covered.
//!
//! Rules and layout heuristics always run on all text lines of the screen,
//! not only on the lines just read, so a value typed next to a label that
//! has been there for a while is still recognised.

use crate::cut::{self, differs, main_colour};
use image::RgbImage;
use std::time::{Duration, Instant};
use veilmask_core::imaging::{self, MaskOp};
use veilmask_core::ocr::{self, Detection, MapOptions, OcrError, OcrLine, TextLocator};
use veilmask_core::{Class, ImageStyle, Profile, Rect, Scanner};
use veilmask_video::analyzer::dedup;
use veilmask_video::motion::{self, Gray, PIXEL_TOLERANCE, Shift};

const MOTION_WIDTH: usize = 384;
/// Rows of paper added at the edges of the frame before it is read.
const EDGE_PAPER: u32 = 24;
/// Below this fraction of changed pixels there is no motion to look for.
const SMALL_CHANGE: f32 = 0.02;
/// Unexplained pixels in a 32px tile that make it count as changed.
const MIN_CHANGED_PX: u32 = 3;

#[derive(Debug, Clone)]
pub struct MaskerOptions {
    /// Pixels added left and right of a changed area before it is read.
    pub side_margin: u32,
    /// Pixels added above and below a changed area before it is read.
    pub band_margin: u32,
    /// A mask whose text changed and could not be read again stays this long.
    pub hold: Duration,
    /// Read the whole frame again once the screen is quiet, at most this
    /// often, if only parts were read since the last time.
    pub recheck_every: Duration,
    /// How long nothing must have changed before that.
    pub recheck_after: Duration,
    pub map: MapOptions,
}

impl Default for MaskerOptions {
    fn default() -> Self {
        MaskerOptions {
            side_margin: 96,
            band_margin: 16,
            hold: Duration::from_secs(3),
            recheck_every: Duration::from_secs(10),
            recheck_after: Duration::from_millis(1500),
            map: MapOptions::default(),
        }
    }
}

/// How a frame was handled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    /// Nothing had to be read: the previous frame explains everything.
    Reused,
    /// Only the changed areas were read.
    Partial,
    /// The whole frame was read.
    Full,
    /// OCR failed; the whole frame is covered.
    Covered,
}

#[derive(Debug, Clone)]
pub struct MaskedFrame {
    pub image: RgbImage,
    pub detections: Vec<Detection>,
    pub pass: Pass,
}

struct Held {
    det: Detection,
    until: Instant,
}

/// A place where text that was masked may stand now.
struct Unsure {
    det: Detection,
    /// Something not seen before stands there.
    new: bool,
}

struct Known {
    frame: RgbImage,
    gray: Gray,
    /// Text of the whole screen, moved along with its pixels.
    lines: Vec<OcrLine>,
    /// Which of them are cut off by an edge, and so perhaps misread.
    cut: Vec<Rect>,
    /// What `lines` contained at the last scan, plus held masks.
    detections: Vec<Detection>,
    held: Vec<Held>,
}

pub struct LiveMasker {
    scanner: Scanner,
    profile: Profile,
    opt: MaskerOptions,
    known: Option<Known>,
    partial_since_full: bool,
    last_full: Option<Instant>,
    last_change: Instant,
    fixed: Vec<Rect>,
    /// The settings or masks changed: draw again even if the screen did not.
    stale: bool,
}

impl LiveMasker {
    pub fn new(scanner: Scanner, profile: Profile, opt: MaskerOptions) -> LiveMasker {
        LiveMasker {
            scanner,
            profile,
            opt,
            known: None,
            partial_since_full: false,
            last_full: None,
            last_change: Instant::now(),
            fixed: Vec::new(),
            stale: false,
        }
    }

    /// Use other rules from the next frame on. The text already read is kept
    /// and scanned again, so this needs no OCR.
    pub fn set_rules(&mut self, scanner: Scanner, profile: Profile, map: MapOptions) {
        self.opt.map = map;
        self.scanner = scanner;
        self.profile = profile;
        self.stale = true;
        if let Some(k) = &mut self.known {
            k.held.clear();
            k.detections = ocr::detect_in_lines(&self.scanner, &k.lines, self.opt.map);
            dedup(&mut k.detections);
        }
    }

    /// Return a frame next time even if nothing changed.
    pub fn redraw(&mut self) {
        self.stale = true;
    }

    /// Mask `frame`. `fixed` are areas the user always wants covered. `None`
    /// means that the last masked frame is still right.
    pub fn process(
        &mut self,
        locator: &dyn TextLocator,
        frame: RgbImage,
        fixed: &[Rect],
    ) -> Option<MaskedFrame> {
        self.process_at(locator, frame, fixed, Instant::now())
    }

    fn process_at(
        &mut self,
        locator: &dyn TextLocator,
        mut frame: RgbImage,
        fixed: &[Rect],
        now: Instant,
    ) -> Option<MaskedFrame> {
        if fixed != self.fixed {
            self.fixed = fixed.to_vec();
            self.stale = true;
        }
        let (w, h) = frame.dimensions();
        let whole = Rect::new(0, 0, w, h);
        let prev = self.known.take().filter(|k| k.frame.dimensions() == (w, h));
        let Some(mut prev) = prev else {
            let gray = Gray::from_rgb(&frame, MOTION_WIDTH);
            let next = Known {
                frame,
                gray,
                lines: Vec::new(),
                cut: Vec::new(),
                detections: Vec::new(),
                held: Vec::new(),
            };
            self.last_change = now;
            return Some(self.read(locator, next, vec![whole], Vec::new(), Vec::new(), now));
        };

        let changed = settle(&prev.frame, &mut frame);
        let holding = prev.held.len();
        prev.held.retain(|x| x.until > now);
        self.stale |= prev.held.len() != holding;
        if !changed {
            let recheck = self.partial_since_full
                && now.duration_since(self.last_change) >= self.opt.recheck_after
                && self
                    .last_full
                    .is_none_or(|t| now.duration_since(t) >= self.opt.recheck_every);
            if recheck {
                let carried = std::mem::take(&mut prev.detections);
                prev.lines.clear();
                return Some(self.read(locator, prev, vec![whole], carried, Vec::new(), now));
            }
            if !std::mem::take(&mut self.stale) {
                self.known = Some(prev);
                return None;
            }
            let carried = std::mem::take(&mut prev.detections);
            return Some(self.finish(prev, carried, Vec::new(), Pass::Reused));
        }
        self.last_change = now;

        // Find scrolls and window moves.
        let gray = Gray::from_rgb(&frame, MOTION_WIDTH);
        let shifts: Vec<Shift> = if motion::changed_fraction(&prev.frame, &frame) < SMALL_CHANGE {
            Vec::new()
        } else {
            let coarse = motion::candidate_shifts(&prev.gray, &gray, 3);
            let radius = prev.gray.scale.ceil() as i32 + 1;
            motion::refine_shifts(&prev.frame, &frame, &coarse, radius)
        };
        let places = || std::iter::once((0, 0)).chain(shifts.iter().copied());
        let tiles = motion::change_map(&prev.frame, &frame, &shifts, MIN_CHANGED_PX).dirty_tiles;
        // All places where the content of `r` stands now. There can be more
        // than one: a line that scrolls into view may look exactly like one
        // that is already there. It has to look just the same: the next line
        // of a log may differ in one digit. A match says little if only a
        // small part of `r` was compared, because it was or is mostly outside
        // the picture: blank paper is alike everywhere, and so is the edge of
        // the next line. So `r` must have been visible, and places where it
        // is not count only if there are no others (it is leaving the
        // picture). What stands nowhere is read again.
        let mostly = |r: Rect| r.clip(w, h).is_some_and(|c| c.area() * 3 >= r.area() * 2);
        let stands = |r: Rect| -> Vec<Shift> {
            if !mostly(r) {
                return Vec::new();
            }
            let mut at: Vec<Shift> = places()
                .filter(|&s| {
                    let to = r.translate(s.0, s.1).clip(w, h);
                    let compared = to.and_then(|c| c.intersect(&whole.translate(s.0, s.1)));
                    compared.is_some_and(|c| {
                        !is_flat(&frame, c)
                            && motion::region_mismatch(&prev.frame, &frame, c, s).1
                                < MIN_CHANGED_PX as u64
                    })
                })
                .collect();
            let inside = |s: &Shift| mostly(r.translate(s.0, s.1));
            if at.iter().any(inside) {
                at.retain(inside);
            }
            at
        };
        // Lines whose pixels are unchanged keep their text.
        let mut lines: Vec<OcrLine> = Vec::with_capacity(prev.lines.len());
        let mut elsewhere = Vec::new();
        let mut half_read = Vec::new();
        for l in &prev.lines {
            if !shifts.is_empty() && prev.cut.contains(&l.bbox) {
                // More or less of it shows now: read it again wherever it is.
                half_read.extend(
                    places()
                        .filter(|&s| visible_ink(&prev.frame, &frame, l.bbox, s) > 0.5)
                        .filter_map(|s| l.bbox.translate(s.0, s.1).clip(w, h)),
                );
                continue;
            }
            let at = stands(l.bbox);
            for s in places() {
                if at.contains(&s) {
                    let l = move_line(l.clone(), s);
                    if !lines.iter().any(|o| same_place(&o.bbox, &l.bbox)) {
                        lines.push(l);
                    }
                } else {
                    elsewhere.push((l.bbox, s, at.is_empty()));
                }
            }
        }
        // Whether a part of the text in `r` may stand at `r + s`. Not if a
        // known line stands there, or if nothing there is new and the text
        // itself cannot be seen (it scrolled under a header, say). `gone`:
        // the text was not found anywhere as a whole.
        let may_show = |r: Rect, s: Shift, gone: bool| {
            let to = r.translate(s.0, s.1);
            if to.clip(w, h).is_none() {
                return false;
            }
            if tiles.iter().any(|t| t.intersects(&to)) {
                return gone; // read anyway
            }
            let known: u64 = lines
                .iter()
                .filter_map(|l| l.bbox.intersect(&to))
                .map(|i| i.area())
                .sum();
            known * 2 < to.area() && visible_ink(&prev.frame, &frame, r, s) > 0.05
        };
        let mut dirty = tiles.clone();
        dirty.extend(half_read);
        dirty.extend(
            elsewhere
                .into_iter()
                .filter(|&(r, s, gone)| may_show(r, s, gone))
                .filter_map(|(r, s, _)| r.translate(s.0, s.1).clip(w, h)),
        );
        // The same for the masks. A mask that cannot be confirmed covers all
        // places it may have gone to, in this frame, while they are read.
        let mut carried = Vec::new();
        let mut unsure = Vec::new();
        for d in prev.detections {
            let at = stands(d.rect);
            for s in places() {
                let rect = d.rect.translate(s.0, s.1);
                if at.contains(&s) {
                    carried.push(Detection { rect, ..d.clone() });
                } else if at.is_empty()
                    && may_show(d.rect, s, true)
                    && let Some(rect) = rect.clip(w, h)
                {
                    dirty.push(rect);
                    unsure.push(Unsure {
                        det: Detection { rect, ..d.clone() },
                        new: tiles.iter().any(|t| t.intersects(&rect)),
                    });
                }
            }
        }
        let mut held = Vec::new();
        for x in prev.held {
            let s = (stands(x.det.rect).first())
                .or(shifts.first())
                .copied()
                .unwrap_or((0, 0));
            let rect = x.det.rect.translate(s.0, s.1);
            if rect.clip(w, h).is_some() {
                let det = Detection { rect, ..x.det };
                held.push(Held { det, ..x });
            }
        }

        let mut next = Known {
            frame,
            gray,
            lines,
            cut: Vec::new(),
            detections: Vec::new(),
            held,
        };
        if dirty.is_empty() {
            // Moved text can stand next to other labels now: scan again.
            return Some(self.finish(next, carried, Vec::new(), Pass::Reused));
        }
        // Lines next to a change are read again as a whole; the others are
        // known and left out of what is read.
        let (again, mut keep): (Vec<OcrLine>, Vec<OcrLine>) =
            std::mem::take(&mut next.lines).into_iter().partition(|l| {
                let b = l.bbox;
                let near = Rect::new(b.x - b.h as i32, b.y - 2, b.w + 2 * b.h, b.h + 4);
                dirty.iter().any(|d| d.intersects(&near))
            });
        let mut boxes: Vec<Rect> = again.iter().map(|l| l.bbox).collect();
        // So is everything else in their row: a key that was read in parts is
        // not recognised.
        loop {
            let before = dirty.len();
            spread(&next.frame, &keep, &mut dirty);
            let mut joined = Vec::new();
            keep.retain(|l| {
                let joins = (boxes.iter().chain(&dirty[before..])).any(|d| same_row(&l.bbox, d));
                if joins {
                    joined.push(l.bbox);
                }
                !joins
            });
            if joined.is_empty() {
                break;
            }
            dirty.extend(&joined);
            boxes.extend(joined);
        }
        next.lines = keep;
        dirty.extend(&boxes);
        let regions = motion::regions(
            &dirty,
            &boxes,
            self.opt.side_margin,
            self.opt.band_margin,
            w,
            h,
        );
        Some(self.read(locator, next, regions, carried, unsure, now))
    }

    /// OCR `regions` and finish the frame with the new text.
    #[allow(clippy::too_many_arguments)]
    fn read(
        &mut self,
        locator: &dyn TextLocator,
        mut next: Known,
        regions: Vec<Rect>,
        carried: Vec<Detection>,
        unsure: Vec<Unsure>,
        now: Instant,
    ) -> MaskedFrame {
        let (w, h) = next.frame.dimensions();
        let full = regions == [Rect::new(0, 0, w, h)] && next.lines.is_empty();
        let known: Vec<Rect> = next.lines.iter().map(|l| l.bbox).collect();
        let found = match read_regions(locator, &next.frame, &regions, &known) {
            Ok(l) => l,
            Err(e) => {
                // Nothing is known about this frame: start over with the next.
                log::warn!("OCR failed, covering the whole frame: {e}");
                self.known = None;
                return MaskedFrame {
                    image: RgbImage::from_pixel(w, h, image::Rgb(imaging::SOLID_COLOR)),
                    detections: Vec::new(),
                    pass: Pass::Covered,
                };
            }
        };
        if full {
            self.last_full = Some(now);
            self.partial_since_full = false;
        } else {
            self.partial_since_full = true;
        }
        // An area whose text could not be read this time stays masked for a
        // while, unless it is empty now.
        for Unsure { det: d, .. } in unsure.iter().filter(|u| u.new) {
            let read_again = found
                .iter()
                .filter_map(|l| l.bbox.intersect(&d.rect))
                .map(|i| i.area())
                .sum::<u64>()
                * 4
                >= d.rect.area();
            if !read_again && !is_flat(&next.frame, d.rect) {
                next.held.push(Held {
                    det: d.clone(),
                    until: now + self.opt.hold,
                });
            }
        }
        next.lines.extend(found);
        let pass = if full { Pass::Full } else { Pass::Partial };
        let cover = unsure.into_iter().map(|u| u.det).collect();
        self.finish(next, carried, cover, pass)
    }

    /// Scan all lines and publish. `carried` masks stay as long as their
    /// pixels do, `unsure` ones cover this frame only.
    fn finish(
        &mut self,
        mut next: Known,
        carried: Vec<Detection>,
        unsure: Vec<Detection>,
        pass: Pass,
    ) -> MaskedFrame {
        self.stale = false;
        next.detections = ocr::detect_in_lines(&self.scanner, &next.lines, self.opt.map);
        // The new mask of the same text replaces the old one. Merging them
        // would make masks grow with every small difference.
        let fresh = next.detections.len();
        for d in carried {
            if !next.detections[..fresh].iter().any(|f| replaces(f, &d)) {
                next.detections.push(d);
            }
        }
        dedup(&mut next.detections);
        self.publish(next, unsure, pass)
    }

    fn publish(&mut self, mut next: Known, extra: Vec<Detection>, pass: Pass) -> MaskedFrame {
        let mut detections = next.detections.clone();
        detections.extend(next.held.iter().map(|x| x.det.clone()));
        detections.extend(extra);
        dedup(&mut detections);
        let mut ops: Vec<MaskOp> = detections
            .iter()
            .map(|d| MaskOp {
                rect: d.rect,
                class: d.class,
                style: self.profile.image_style_for(d.class),
            })
            .collect();
        ops.extend(self.fixed.iter().map(|&rect| MaskOp {
            rect,
            class: Class::Secret,
            style: ImageStyle::Solid,
        }));
        let mut image = next.frame.clone();
        let pieces = cut::cut_text(&next.frame, next.lines.iter().map(|l| l.bbox));
        cut::paint(&mut image, &pieces);
        imaging::apply_masks_rgb(&mut image, &ops);
        // A line that is cut off is easily misread. It is painted over now,
        // and read again when more of it shows: do not keep its masks.
        next.cut = (next.lines.iter())
            .map(|l| l.bbox)
            .filter(|l| {
                let covers = |p: &Rect| {
                    let rows = p.bottom().min(l.bottom()) - p.y.max(l.y);
                    p.x < l.right() && p.right() > l.x && rows * 2 > l.h.min(p.h) as i32
                };
                pieces.iter().any(|(p, _)| covers(p))
            })
            .collect();
        next.detections.retain(|d| {
            let middle = d.rect.y + d.rect.h as i32 / 2;
            !next.cut.iter().any(|l| {
                (l.y..l.bottom()).contains(&middle) && d.rect.x < l.right() && d.rect.right() > l.x
            })
        });
        self.known = Some(next);
        MaskedFrame {
            image,
            detections,
            pass,
        }
    }
}

/// Undo changes of `cur` that are too small to count as a change, so that
/// what is compared, read and shown is the same picture. Because the old
/// value stays, a slow fade adds up until it does count. Returns whether
/// anything is left that changed.
fn settle(prev: &RgbImage, cur: &mut RgbImage) -> bool {
    let row = prev.width() as usize * 3;
    if row == 0 {
        return false;
    }
    let rows = prev.height() as usize;
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .clamp(1, 8);
    let chunk = rows.div_ceil(threads).max(1) * row;
    let p: &[u8] = prev.as_raw();
    let c: &mut [u8] = cur;
    std::thread::scope(|s| {
        let handles: Vec<_> = p
            .chunks(chunk)
            .zip(c.chunks_mut(chunk))
            .map(|(p, c)| {
                s.spawn(move || {
                    if p == c {
                        return false;
                    }
                    let mut changed = false;
                    let (p, c) = (p.as_chunks::<3>().0, c.as_chunks_mut::<3>().0);
                    for (a, b) in p.iter().zip(c) {
                        let d = a[0].abs_diff(b[0]) as u32
                            + a[1].abs_diff(b[1]) as u32
                            + a[2].abs_diff(b[2]) as u32;
                        if d > PIXEL_TOLERANCE {
                            changed = true;
                        } else if d > 0 {
                            *b = *a;
                        }
                    }
                    changed
                })
            })
            .collect();
        handles
            .into_iter()
            .fold(false, |any, h| h.join().unwrap_or(true) | any)
    })
}

fn move_line(mut l: OcrLine, (dx, dy): Shift) -> OcrLine {
    l.bbox = l.bbox.translate(dx, dy);
    if let Some(boxes) = &mut l.char_boxes {
        for b in boxes {
            *b = b.translate(dx, dy);
        }
    }
    l
}

/// Extend changed areas to the left and right over everything that is not
/// empty and not a known line. Text that was too faint to read before, and of
/// which only a part changed now, is then read as a whole.
fn spread(img: &RgbImage, known: &[OcrLine], dirty: &mut Vec<Rect>) {
    const TILE: i32 = motion::TILE as i32;
    let (cols, rows) = (
        (img.width() as i32 + TILE - 1) / TILE,
        (img.height() as i32 + TILE - 1) / TILE,
    );
    let tile = |x: i32, y: i32| Rect::new(x * TILE, y * TILE, TILE as u32, TILE as u32);
    let mut done = vec![false; (cols * rows) as usize];
    let mut todo: Vec<(i32, i32)> = Vec::new();
    for d in dirty
        .iter()
        .filter_map(|d| d.clip(img.width(), img.height()))
    {
        for y in d.y / TILE..=(d.bottom() - 1) / TILE {
            for x in d.x / TILE..=(d.right() - 1) / TILE {
                if !std::mem::replace(&mut done[(y * cols + x) as usize], true) {
                    todo.push((x, y));
                }
            }
        }
    }
    while let Some((x, y)) = todo.pop() {
        for nx in [x - 1, x + 1] {
            if nx < 0 || nx >= cols || std::mem::replace(&mut done[(y * cols + nx) as usize], true)
            {
                continue;
            }
            let t = tile(nx, y);
            if !known.iter().any(|l| l.bbox.intersects(&t)) && !is_flat(img, t) {
                dirty.push(t);
                todo.push((nx, y));
            }
        }
    }
}

/// Whether `a` and `b` are parts of one line of text: side by side, with no
/// more than a few spaces between them.
fn same_row(a: &Rect, b: &Rect) -> bool {
    let rows = a.bottom().min(b.bottom()) - a.y.max(b.y);
    let gap = a.x.max(b.x) - a.right().min(b.right());
    rows * 2 >= a.h.min(b.h) as i32 && gap <= a.h.max(b.h) as i32
}

fn same_place(a: &Rect, b: &Rect) -> bool {
    let common = a.intersect(b).map_or(0, |i| i.area());
    common * 10 >= a.area().max(b.area()) * 7
}

/// Whether `new` hides the text that `old` was for: it is on the same line and
/// leaves out nothing at the sides but some of the margin.
fn replaces(new: &Detection, old: &Detection) -> bool {
    let (n, o) = (new.rect, old.rect);
    let side = (n.h.min(o.h) / 6) as i32;
    let rows = n.bottom().min(o.bottom()) - n.y.max(o.y);
    new.class.severity() <= old.class.severity()
        && n.x <= o.x + side
        && n.right() >= o.right() - side
        && rows * 5 >= n.h.min(o.h) as i32 * 4
}

/// Whether `r` shows (almost) a single colour, so there is no text in it.
fn is_flat(img: &RgbImage, r: Rect) -> bool {
    let Some(r) = r.clip(img.width(), img.height()) else {
        return true;
    };
    let mut lo = [255u8; 3];
    let mut hi = [0u8; 3];
    for y in r.y as u32..r.bottom() as u32 {
        for x in r.x as u32..r.right() as u32 {
            let p = img.get_pixel(x, y).0;
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
    }
    (0..3).map(|i| (hi[i] - lo[i]) as u32).sum::<u32>() <= PIXEL_TOLERANCE
}

/// How much of the text in `r` of `prev` can be seen in `cur`, moved by `s`:
/// the fraction of its pixels that differ from the background.
fn visible_ink(prev: &RgbImage, cur: &RgbImage, r: Rect, (dx, dy): Shift) -> f32 {
    let (w, h) = prev.dimensions();
    let Some(r) = r.clip(w, h) else { return 0.0 };
    let paper = main_colour(prev, r);
    let (mut ink, mut seen) = (0u32, 0u32);
    for y in r.y..r.bottom() {
        for x in r.x..r.right() {
            let p = prev.get_pixel(x as u32, y as u32).0;
            if !differs(p, paper) {
                continue;
            }
            ink += 1;
            let (cx, cy) = (x + dx, y + dy);
            if cx >= 0
                && cy >= 0
                && cx < w as i32
                && cy < h as i32
                && !differs(cur.get_pixel(cx as u32, cy as u32).0, p)
            {
                seen += 1;
            }
        }
    }
    seen as f32 / ink.max(1) as f32
}

/// OCR `regions` of `frame`, with the lines at `known` painted over so that
/// they are not read again.
fn read_regions(
    locator: &dyn TextLocator,
    frame: &RgbImage,
    regions: &[Rect],
    known: &[Rect],
) -> Result<Vec<OcrLine>, OcrError> {
    let (w, h) = frame.dimensions();
    let mut out = Vec::new();
    for r in regions.iter().filter_map(|r| r.clip(w, h)) {
        let mut crop =
            image::imageops::crop_imm(frame, r.x as u32, r.y as u32, r.w, r.h).to_image();
        for k in known {
            let (Some(line), Some(part)) = (k.clip(w, h), k.intersect(&r)) else {
                continue;
            };
            let paper = image::Rgb(main_colour(frame, line));
            for y in part.y - r.y..part.bottom() - r.y {
                for x in part.x - r.x..part.right() - r.x {
                    crop.put_pixel(x as u32, y as u32, paper);
                }
            }
        }
        // Text right at the edge of a picture is often misread: add some
        // paper above and below where the frame ends.
        let above = if r.y == 0 { EDGE_PAPER } else { 0 };
        let below = if r.bottom() == h as i32 {
            EDGE_PAPER
        } else {
            0
        };
        if above + below > 0 {
            let strip = |y: u32| Rect::new(0, y as i32, r.w, r.h.min(EDGE_PAPER));
            let top = image::Rgb(main_colour(&crop, strip(0)));
            let bottom = image::Rgb(main_colour(&crop, strip(r.h.saturating_sub(EDGE_PAPER))));
            crop = RgbImage::from_fn(r.w, above + r.h + below, |x, y| match y {
                y if y < above => top,
                y if y < above + r.h => *crop.get_pixel(x, y - above),
                _ => bottom,
            });
        }
        out.extend(locator.locate(&crop)?.into_iter().filter_map(|l| {
            let mut l = move_line(l, (r.x, r.y - above as i32));
            l.bbox = l.bbox.clip(w, h)?;
            Some(l)
        }));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{H, ToyOcr, page, read, write};
    use std::sync::atomic::Ordering;
    use veilmask_core::Engine;

    const KEY: &str = "AKIAIOSFODNN7EXAMPLE";

    fn masker(profile: &str) -> LiveMasker {
        let e = Engine::builtin();
        let p = e.profile(profile).unwrap().clone();
        LiveMasker::new(e.scanner(&p), p, MaskerOptions::default())
    }

    fn shows_key(img: &RgbImage) -> bool {
        read(img).iter().any(|t| t.contains(KEY))
    }

    #[test]
    fn scrolling_never_shows_a_secret() {
        let ocr = ToyOcr::default();
        let mut m = masker("log_analysis");
        let (mut seen, mut header, mut frames) = (0, 0, 0);
        for scroll in (0..900).step_by(31) {
            let mut img = page(700, 400);
            for i in 0..60 {
                let y = 5 + i * 24 - scroll;
                let text = if i % 9 == 4 {
                    KEY.to_string()
                } else {
                    format!("line {i} ok {}", i * 7919 % 1000)
                };
                write(&mut img, 20, y, &text);
            }
            // A header that stays in place.
            for y in 0..34 {
                for x in 0..700 {
                    img.put_pixel(x, y, image::Rgb([255; 3]));
                }
            }
            write(&mut img, 5, 8, "header");
            seen += shows_key(&img) as u32;
            let out = m.process(&ocr, img, &[]).unwrap();
            assert!(!shows_key(&out.image), "scroll {scroll}");
            header += read(&out.image).iter().any(|t| t == "header") as u32;
            frames += 1;
            assert!(read(&out.image).iter().any(|t| t.starts_with("line")));
        }
        assert!(seen > 20, "the test must show secrets: {seen}");
        // Masks that move under it may touch the header for a frame.
        assert!(header * 10 >= frames * 7, "{header} of {frames}");
    }

    /// A line that scrolls into view can look exactly like one that is
    /// already there, so that nothing about it is new.
    #[test]
    fn repeated_secrets_are_masked_wherever_they_appear() {
        for step in [12, 24, 48, 60] {
            let ocr = ToyOcr::default();
            let mut m = masker("log_analysis");
            for scroll in (0..240).step_by(step) {
                let mut img = page(700, 400);
                for i in 0..40 {
                    let text = match i % 9 {
                        4 => KEY.to_string(),
                        n => format!("line {n} ok {}", n * 7919 % 1000),
                    };
                    write(&mut img, 20, 5 + i * 24 - scroll, &text);
                }
                let out = m.process(&ocr, img, &[]).unwrap();
                assert!(!shows_key(&out.image), "step {step} scroll {scroll}");
            }
        }
    }

    #[test]
    fn a_key_read_in_parts_is_read_again_as_a_whole() {
        let ocr = ToyOcr::default();
        ocr.half_blind.store(true, Ordering::Relaxed);
        let mut m = masker("log_analysis");
        let mut whole = page(600, 200);
        write(&mut whole, 20, 100, KEY);
        // The lowest pixels in the middle appear later.
        let mut img = whole.clone();
        for x in 130..190 {
            img.put_pixel(x, 100 + H - 1, image::Rgb([255; 3]));
        }
        m.process(&ocr, img, &[]).unwrap();
        let lines = &m.known.as_ref().unwrap().lines;
        assert!(lines.iter().all(|l| l.text.len() < 7), "read in parts");
        let out = m.process(&ocr, whole, &[]).unwrap();
        assert!(!shows_key(&out.image));
    }

    #[test]
    fn masks_do_not_spread_to_other_lines_while_scrolling() {
        for step in [7, 12, 31] {
            let ocr = ToyOcr::default();
            let mut m = masker("log_analysis");
            // Masks reach into the next lines, which all look the same.
            m.opt.map = MapOptions::default().with_padding_percent(80);
            // One letter off, so that it is no key.
            let almost = KEY.replacen("AKIA", "AKiA", 1);
            assert_ne!(almost, KEY);
            let mut now = Instant::now();
            let down = (0..12).map(|i| i * step);
            for scroll in down.clone().chain(down.rev()) {
                let mut img = page(600, 200);
                let mut plain = Vec::new();
                for i in 0..24 {
                    let y = 5 + i * 24 - scroll;
                    let text = match i % 9 {
                        4 => KEY,
                        7 => almost.as_str(),
                        _ => "request ok",
                    };
                    write(&mut img, 20, y, text);
                    // Lines at the edge may be cut off.
                    if ![3, 4, 5].contains(&(i % 9)) && y >= 3 && y + H as i32 <= 197 {
                        plain.push(y);
                    }
                }
                now += Duration::from_millis(300);
                if let Some(out) = m.process_at(&ocr, img.clone(), &[], now) {
                    assert!(!shows_key(&out.image), "step {step} scroll {scroll}");
                }
                // Once it stands still, nothing but the secrets is covered.
                now += Duration::from_secs(4);
                m.redraw();
                let out = m.process_at(&ocr, img, &[], now).unwrap();
                let seen = ToyOcr::default().locate(&out.image).unwrap();
                for y in plain {
                    let whole = |l: &OcrLine| l.bbox.y == y && l.bbox.h == H;
                    assert!(
                        seen.iter().any(whole),
                        "step {step} scroll {scroll} line {y}"
                    );
                }
            }
        }
    }

    #[test]
    fn unchanged_frames_need_no_work_and_profile_changes_no_ocr() {
        let ocr = ToyOcr::default();
        let mut m = masker("log_analysis");
        let mut img = page(700, 200);
        write(&mut img, 20, 20, "taro@example.com");
        let out = m.process(&ocr, img.clone(), &[]).unwrap();
        assert_eq!(out.pass, Pass::Full);
        assert_eq!(read(&out.image).len(), 1, "only secrets are masked");
        assert!(m.process(&ocr, img.clone(), &[]).is_none());

        let e = Engine::builtin();
        let p = e.profile("ai_upload").unwrap().clone();
        m.set_rules(e.scanner(&p), p.clone(), MapOptions::default());
        let out = m.process(&ocr, img.clone(), &[]).unwrap();
        assert!(read(&out.image).is_empty());
        assert_eq!(ocr.calls.load(Ordering::Relaxed), 1);

        // So does a wider margin.
        let covered = |out: &MaskedFrame| {
            let mut changed = 0;
            for (a, b) in out.image.pixels().zip(img.pixels()) {
                changed += u32::from(a != b);
            }
            changed
        };
        let before = covered(&out);
        let map = MapOptions::default().with_padding_percent(150);
        m.set_rules(e.scanner(&p), p, map);
        let out = m.process(&ocr, img.clone(), &[]).unwrap();
        assert!(covered(&out) > before);
        assert_eq!(ocr.calls.load(Ordering::Relaxed), 1);

        // A new fixed mask is drawn at once, too.
        let fixed = [Rect::new(600, 100, 50, 50)];
        let out = m.process(&ocr, img.clone(), &fixed).unwrap();
        assert_eq!(out.image.get_pixel(620, 120).0, imaging::SOLID_COLOR);
        assert!(m.process(&ocr, img, &fixed).is_none());
        assert_eq!(ocr.calls.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn small_changes_are_held_back_until_they_are_read() {
        let ocr = ToyOcr::default();
        let mut m = masker("log_analysis");
        let base = page(700, 200);
        let mut target = base.clone();
        write(&mut target, 100, 80, KEY);
        let mut last = m.process(&ocr, base.clone(), &[]).unwrap().image;
        let area = Rect::new(100, 80, 16 * KEY.len() as u32 + 2, H);
        for step in 1..=60u32 {
            let mut img = base.clone();
            for (o, (a, b)) in img.iter_mut().zip(base.iter().zip(target.iter())) {
                *o = ((*a as u32 * (60 - step) + *b as u32 * step) / 60) as u8;
            }
            if let Some(f) = m.process(&ocr, img, &[]) {
                last = f.image;
            }
        }
        assert!(!shows_key(&last));
        assert!(
            m.known
                .as_ref()
                .unwrap()
                .lines
                .iter()
                .any(|l| l.text == KEY)
        );
        assert!(last.get_pixel(area.x as u32 + 40, 85).0 == imaging::SOLID_COLOR);
    }

    #[test]
    fn value_next_to_an_old_label_is_masked() {
        let ocr = ToyOcr::default();
        let mut m = masker("customer_delivery");
        let mut img = page(900, 300);
        write(&mut img, 20, 100, "氏名");
        m.process(&ocr, img.clone(), &[]).unwrap();
        // Far enough from the label to be read without it.
        write(&mut img, 300, 100, "ミホン");
        let out = m.process(&ocr, img, &[]).unwrap();
        assert_eq!(out.pass, Pass::Partial);
        assert_eq!(read(&out.image), ["氏名"]);
    }

    #[test]
    fn unreadable_replacement_stays_masked_for_a_while() {
        let ocr = ToyOcr::default();
        let mut m = masker("log_analysis");
        let t0 = Instant::now();
        let mut img = page(700, 200);
        write(&mut img, 100, 80, KEY);
        m.process_at(&ocr, img.clone(), &[], t0).unwrap();
        // The red start column vanishes: the reader finds nothing here.
        for y in 80..80 + H {
            for x in 90..110 {
                img.put_pixel(x, y, image::Rgb([200, 200, 120]));
            }
        }
        let at = |ms| t0 + Duration::from_millis(ms);
        for ms in [100, 200, 300] {
            if let Some(f) = m.process_at(&ocr, img.clone(), &[], at(ms)) {
                assert_eq!(f.image.get_pixel(200, 85).0, imaging::SOLID_COLOR);
            }
        }
        let out = m.process_at(&ocr, img, &[], at(4000)).unwrap();
        assert_ne!(out.image.get_pixel(200, 85).0, imaging::SOLID_COLOR);
    }

    #[test]
    fn ocr_failure_covers_everything() {
        let ocr = ToyOcr::default();
        let mut m = masker("log_analysis");
        let mut img = page(300, 100);
        write(&mut img, 10, 10, "hello");
        ocr.fail.store(true, Ordering::Relaxed);
        let out = m.process(&ocr, img.clone(), &[]).unwrap();
        assert_eq!(out.pass, Pass::Covered);
        assert!(out.image.pixels().all(|p| p.0 == imaging::SOLID_COLOR));
        // The next frame is read from scratch even if it is the same.
        ocr.fail.store(false, Ordering::Relaxed);
        let out = m.process(&ocr, img, &[]).unwrap();
        assert_eq!(out.pass, Pass::Full);
        assert_eq!(read(&out.image), ["hello"]);
    }

    #[test]
    fn quiet_screen_is_read_again_as_a_whole() {
        let ocr = ToyOcr::default();
        let mut m = masker("log_analysis");
        let t0 = Instant::now();
        let at = |s| t0 + Duration::from_secs(s);
        let mut img = page(700, 400);
        write(&mut img, 20, 20, "first");
        m.process_at(&ocr, img.clone(), &[], at(0)).unwrap();
        write(&mut img, 20, 300, "second");
        let out = m.process_at(&ocr, img.clone(), &[], at(1)).unwrap();
        assert_eq!(out.pass, Pass::Partial);
        assert!(m.process_at(&ocr, img.clone(), &[], at(3)).is_none());
        let out = m.process_at(&ocr, img.clone(), &[], at(11)).unwrap();
        assert_eq!(out.pass, Pass::Full);
        assert!(m.process_at(&ocr, img, &[], at(30)).is_none());
    }
}
