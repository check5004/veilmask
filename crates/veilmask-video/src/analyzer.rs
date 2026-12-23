//! Incremental, fail-closed frame analysis.
//!
//! For each frame the analyser decides what it must look at again:
//! * pixels identical to the previous frame (or identical after a detected
//!   scroll/drag shift) keep the previous detections, moved with them;
//! * every other row is OCR'd again (full-width bands, so a partly edited
//!   line is always read as a whole);
//! * if OCR fails, the whole frame is masked.

use crate::motion::{self, ChangeMap, Gray, Shift};
use image::RgbImage;
use veilmask_core::ocr::{self, Detection, MapOptions, OcrLine, TextLocator};
use veilmask_core::{Class, Rect, Scanner};

#[derive(Debug, Clone)]
pub struct AnalyzerOptions {
    /// OCR the whole frame whenever anything changed (slowest, simplest).
    pub full_ocr_on_change: bool,
    /// Full-frame OCR at least every N frames (0 = never).
    pub refresh_every: u32,
    /// Rows added above and below changed areas before OCR.
    pub band_margin: u32,
    /// Columns added left and right of changed areas before OCR. Changed
    /// areas also grow to cover every known text line they touch.
    pub side_margin: u32,
    /// OCR full-width bands of changed rows instead of changed areas only
    /// (the old, slower behaviour).
    pub full_width_bands: bool,
    /// If dirty bands cover more than this fraction, OCR the whole frame.
    pub full_ocr_threshold: f32,
    pub map: MapOptions,
}

impl Default for AnalyzerOptions {
    fn default() -> Self {
        AnalyzerOptions {
            full_ocr_on_change: false,
            refresh_every: 120,
            band_margin: 40,
            side_margin: 96,
            full_width_bands: false,
            full_ocr_threshold: 0.5,
            map: MapOptions::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameKind {
    /// Whole frame OCR'd.
    Full,
    /// Only changed bands OCR'd.
    Partial,
    /// Nothing changed (possibly after a shift); detections carried over.
    Reused,
    /// OCR failed; the whole frame is masked.
    FailClosed,
}

#[derive(Debug, Clone)]
pub struct FrameResult {
    pub detections: Vec<Detection>,
    pub kind: FrameKind,
    /// Dominant content shift from the previous frame.
    pub shift: Shift,
    /// All shifts found from the previous frame.
    pub shifts: Vec<Shift>,
    /// Pixel area that was OCR'd.
    pub ocr_area: u64,
}

pub struct Analyzer<'a> {
    locator: &'a dyn TextLocator,
    scanner: Scanner,
    opt: AnalyzerOptions,
    prev: Option<(RgbImage, Gray)>,
    prev_dets: Vec<Detection>,
    /// Boxes of the text lines seen so far, moved with the content.
    known_lines: Vec<Rect>,
    since_full: u32,
}

const MOTION_WIDTH: usize = 384;
/// Below this fraction of changed pixels, motion estimation is skipped.
const SMALL_CHANGE: f32 = 0.02;

impl<'a> Analyzer<'a> {
    pub fn new(
        locator: &'a dyn TextLocator,
        scanner: Scanner,
        opt: AnalyzerOptions,
    ) -> Analyzer<'a> {
        Analyzer {
            locator,
            scanner,
            opt,
            prev: None,
            prev_dets: Vec::new(),
            known_lines: Vec::new(),
            since_full: 0,
        }
    }

    pub fn analyze(&mut self, frame: &RgbImage) -> FrameResult {
        let (w, h) = frame.dimensions();
        let gray = Gray::from_rgb(frame, MOTION_WIDTH);
        let full_rect = Rect::new(0, 0, w, h);

        let Some((prev, prev_gray)) = self.prev.take() else {
            let r = self.ocr_regions(
                frame,
                &[full_rect],
                Vec::new(),
                FrameKind::Full,
                (0, 0),
                vec![],
            );
            self.prev = Some((frame.clone(), gray));
            return r;
        };

        // Candidate motions, refined at full resolution. When almost nothing
        // changed (pointer, clock, a blinking cursor) there is no motion to
        // look for.
        let shifts = if motion::changed_fraction(&prev, frame) < SMALL_CHANGE {
            Vec::new()
        } else {
            let coarse = motion::candidate_shifts(&prev_gray, &gray, 3);
            let radius = prev_gray.scale.ceil() as i32 + 1;
            motion::refine_shifts(&prev, frame, &coarse, radius)
        };
        let cm: ChangeMap = motion::change_map(&prev, frame, &shifts, 3);
        let dominant = shifts.first().copied().unwrap_or((0, 0));

        // Carry over detections whose pixels are unchanged (maybe moved).
        // A detection is never dropped without looking again: if it cannot
        // be confirmed, it stays masked at every candidate position for this
        // frame and those rows are OCR'd again.
        let mut carried = Vec::new();
        let mut unconfirmed = Vec::new();
        let mut forced_rows: Vec<(u32, u32)> = Vec::new();
        let mut forced_rects: Vec<Rect> = Vec::new();
        for d in &self.prev_dets {
            let candidates = std::iter::once((0, 0)).chain(shifts.iter().copied());
            // Every move that fits is kept, not only the first: where rows
            // look alike (the same address on each line of a list), staying
            // put fits as well as the real scroll does, and keeping only
            // that would leave the moved text bare.
            let mut moved: Vec<Rect> = candidates
                .clone()
                .map(|s| (s, d.rect.translate(s.0, s.1)))
                .filter(|&(s, r)| motion::region_matches(&prev, frame, r, s, 0.02))
                .map(|(_, r)| r)
                .collect();
            moved.dedup();
            match moved.is_empty() {
                false => {
                    for r in moved {
                        if r.clip(w, h).is_some() {
                            carried.push(Detection {
                                rect: r,
                                ..d.clone()
                            });
                        }
                    }
                }
                true => {
                    for s in candidates {
                        let r = d.rect.translate(s.0, s.1);
                        if let Some(c) = r.clip(w, h) {
                            forced_rows.push((c.y as u32, c.bottom() as u32));
                            forced_rects.push(c);
                            unconfirmed.push(Detection {
                                rect: r,
                                ..d.clone()
                            });
                        }
                    }
                }
            }
        }

        // Two detections can land on the same spot now; without this a list
        // of look-alike rows would double its boxes on every frame.
        dedup(&mut carried);

        self.since_full += 1;
        let refresh = self.opt.refresh_every > 0 && self.since_full >= self.opt.refresh_every;
        // Text lines move with the content: a line box follows the dominant
        // shift where its pixels did, and stays put otherwise (a fixed
        // header above a scrolling page).
        if dominant != (0, 0) {
            for r in self.known_lines.iter_mut() {
                let moved = r.translate(dominant.0, dominant.1);
                if motion::region_matches(&prev, frame, moved, dominant, 0.05) {
                    *r = moved;
                }
            }
        }
        self.known_lines.retain(|r| r.clip(w, h).is_some());
        let nothing_changed = cm.dirty_tiles.is_empty() && forced_rects.is_empty();
        let result = if nothing_changed && !refresh {
            self.prev_dets = carried.clone();
            FrameResult {
                detections: carried,
                kind: FrameKind::Reused,
                shift: dominant,
                shifts: shifts.clone(),
                ocr_area: 0,
            }
        } else {
            let regions = if self.opt.full_width_bands {
                let mut dirty_rows = cm.dirty_rows.clone();
                dirty_rows.extend(forced_rows);
                dirty_rows.sort_unstable();
                motion::bands(&dirty_rows, self.opt.band_margin, w, h)
            } else {
                let mut dirty = cm.dirty_tiles.clone();
                dirty.extend(forced_rects);
                motion::regions(
                    &dirty,
                    &self.known_lines,
                    self.opt.side_margin,
                    self.opt.band_margin,
                    w,
                    h,
                )
            };
            let area: u64 = regions.iter().map(|b| b.area()).sum();
            let full = refresh
                || self.opt.full_ocr_on_change
                || area as f32 > full_rect.area() as f32 * self.opt.full_ocr_threshold;
            let regions = if full { vec![full_rect] } else { regions };
            let kind = if full {
                FrameKind::Full
            } else {
                FrameKind::Partial
            };
            let mut r = self.ocr_regions(frame, &regions, carried, kind, dominant, shifts.clone());
            // Unconfirmed detections are masked in this frame only; they
            // carry on only if OCR finds them again.
            if r.kind != FrameKind::FailClosed {
                r.detections.extend(unconfirmed);
            }
            r
        };
        self.prev = Some((frame.clone(), gray));
        result
    }

    fn ocr_regions(
        &mut self,
        frame: &RgbImage,
        regions: &[Rect],
        carried: Vec<Detection>,
        kind: FrameKind,
        shift: Shift,
        shifts: Vec<Shift>,
    ) -> FrameResult {
        if kind == FrameKind::Full {
            self.since_full = 0;
        }
        let (lines, area) = match read_regions(self.locator, frame, regions) {
            Ok(v) => v,
            Err((e, area)) => {
                log::warn!("OCR failed, masking the whole frame: {e}");
                self.prev_dets = Vec::new();
                return FrameResult {
                    detections: vec![whole_frame(frame)],
                    kind: FrameKind::FailClosed,
                    shift,
                    shifts,
                    ocr_area: area,
                };
            }
        };
        // Lines inside the regions just read are replaced by what was found.
        self.known_lines.retain(|l| {
            !regions.iter().any(|r| {
                l.x >= r.x && l.y >= r.y && l.right() <= r.right() && l.bottom() <= r.bottom()
            })
        });
        self.known_lines.extend(lines.iter().map(|l| l.bbox));
        dedup_rects(&mut self.known_lines);
        let mut dets = carried;
        let found = ocr::detect_in_lines(&self.scanner, &lines, self.opt.map);
        if log::log_enabled!(log::Level::Trace) {
            for d in &found {
                for l in lines.iter().filter(|l| l.bbox.intersects(&d.rect)) {
                    log::trace!("{} {:?} <- {:?}", d.rule_id, d.rect, l.text);
                }
            }
        }
        dets.extend(found);
        dedup(&mut dets);
        self.prev_dets = dets.clone();
        FrameResult {
            detections: dets,
            kind,
            shift,
            shifts,
            ocr_area: area,
        }
    }
}

impl Analyzer<'_> {
    /// OCR `regions` of `frame` and scan them, without touching the state
    /// kept between frames. OCR failure reports the whole frame.
    pub fn spot_check(&self, frame: &RgbImage, regions: &[Rect]) -> Vec<Detection> {
        match read_regions(self.locator, frame, regions) {
            Ok((lines, _)) => {
                let mut d = ocr::detect_in_lines(&self.scanner, &lines, self.opt.map);
                dedup(&mut d);
                d
            }
            Err((e, _)) => {
                log::warn!("OCR failed: {e}");
                vec![whole_frame(frame)]
            }
        }
    }

    pub fn options(&self) -> &AnalyzerOptions {
        &self.opt
    }
}

/// Tiles of `cur` whose pixels are not found in `reference`, at the same
/// place or moved by one of the motions between the two. Pixels of `cur`
/// inside `masked` (painted over) do not count.
pub fn unexplained_tiles(reference: &RgbImage, cur: &RgbImage, masked: &[Rect]) -> Vec<Rect> {
    if reference.dimensions() != cur.dimensions() {
        let (w, h) = cur.dimensions();
        return vec![Rect::new(0, 0, w, h)];
    }
    let shifts = if motion::changed_fraction(reference, cur) < SMALL_CHANGE {
        Vec::new()
    } else {
        let (a, b) = (
            Gray::from_rgb(reference, MOTION_WIDTH),
            Gray::from_rgb(cur, MOTION_WIDTH),
        );
        let coarse = motion::candidate_shifts(&a, &b, 3);
        motion::refine_shifts(reference, cur, &coarse, a.scale.ceil() as i32 + 1)
    };
    motion::change_map_ignoring(reference, cur, &shifts, 1, masked).dirty_tiles
}

fn whole_frame(frame: &RgbImage) -> Detection {
    Detection {
        rect: Rect::new(0, 0, frame.width(), frame.height()),
        class: Class::Secret,
        rule_id: "ocr_failure".into(),
        rule_name: "OCR 失敗 (フレーム全体をマスク)".into(),
    }
}

type OcrFailure = (veilmask_core::ocr::OcrError, u64);

/// OCR each region and return the lines in frame coordinates, and the area read.
fn read_regions(
    locator: &dyn TextLocator,
    frame: &RgbImage,
    regions: &[Rect],
) -> Result<(Vec<OcrLine>, u64), OcrFailure> {
    let mut lines: Vec<OcrLine> = Vec::new();
    let mut area = 0;
    for r in regions {
        let Some(r) = r.clip(frame.width(), frame.height()) else {
            continue;
        };
        area += r.area();
        let crop = if r.w == frame.width() && r.h == frame.height() {
            None
        } else {
            Some(image::imageops::crop_imm(frame, r.x as u32, r.y as u32, r.w, r.h).to_image())
        };
        let found = locator
            .locate(crop.as_ref().unwrap_or(frame))
            .map_err(|e| (e, area))?;
        for mut l in found {
            l.bbox = l.bbox.translate(r.x, r.y);
            if let Some(cb) = l.char_boxes.as_mut() {
                for b in cb.iter_mut() {
                    *b = b.translate(r.x, r.y);
                }
            }
            lines.push(l);
        }
    }
    Ok((lines, area))
}

/// Drop exact duplicates and boxes contained in another box.
fn dedup_rects(rs: &mut Vec<Rect>) {
    rs.sort_by_key(|r| std::cmp::Reverse(r.area()));
    let mut out: Vec<Rect> = Vec::with_capacity(rs.len());
    for r in rs.drain(..) {
        let inside = out.iter().any(|o| {
            r.x >= o.x && r.y >= o.y && r.right() <= o.right() && r.bottom() <= o.bottom()
        });
        if !inside {
            out.push(r);
        }
    }
    *rs = out;
}

/// Collapse near-duplicate detections: a detection contained in another of
/// the same or more severe class is removed, and boxes of one class that
/// mostly overlap (IoU > 0.5) are merged into their union.
pub fn dedup(dets: &mut Vec<Detection>) {
    let mut out: Vec<Detection> = Vec::with_capacity(dets.len());
    'next: for d in dets.drain(..) {
        for o in out.iter_mut() {
            let (a, b) = (&d.rect, &o.rect);
            let contained =
                a.x >= b.x && a.y >= b.y && a.right() <= b.right() && a.bottom() <= b.bottom();
            if contained && o.class.severity() <= d.class.severity() {
                continue 'next;
            }
            if o.class == d.class
                && let Some(i) = a.intersect(b)
            {
                let iou = i.area() as f32 / (a.area() + b.area() - i.area()) as f32;
                if iou > 0.5 {
                    o.rect = a.union(b);
                    continue 'next;
                }
            }
        }
        out.push(d);
    }
    *dets = out;
}
