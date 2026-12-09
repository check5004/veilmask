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
    /// Rows added above and below dirty rows before OCR.
    pub band_margin: u32,
    /// If dirty bands cover more than this fraction, OCR the whole frame.
    pub full_ocr_threshold: f32,
    pub map: MapOptions,
}

impl Default for AnalyzerOptions {
    fn default() -> Self {
        AnalyzerOptions {
            full_ocr_on_change: false,
            refresh_every: 60,
            band_margin: 40,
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
    since_full: u32,
}

const MOTION_WIDTH: usize = 384;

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

        // Candidate motions, refined at full resolution.
        let coarse = motion::candidate_shifts(&prev_gray, &gray, 3);
        let radius = prev_gray.scale.ceil() as i32 + 1;
        let shifts = motion::refine_shifts(&prev, frame, &coarse, radius);
        let cm: ChangeMap = motion::change_map(&prev, frame, &shifts, 3);
        let dominant = shifts.first().copied().unwrap_or((0, 0));

        // Carry over detections whose pixels are unchanged (maybe moved).
        // A detection is never dropped without looking again: if it cannot
        // be confirmed, it stays masked at every candidate position for this
        // frame and those rows are OCR'd again.
        let mut carried = Vec::new();
        let mut unconfirmed = Vec::new();
        let mut forced_rows: Vec<(u32, u32)> = Vec::new();
        for d in &self.prev_dets {
            let candidates = std::iter::once((0, 0)).chain(shifts.iter().copied());
            let moved = candidates
                .clone()
                .map(|s| (s, d.rect.translate(s.0, s.1)))
                .find(|&(s, r)| motion::region_matches(&prev, frame, r, s, 0.02));
            match moved {
                Some((_, r)) => {
                    if r.clip(w, h).is_some() {
                        carried.push(Detection {
                            rect: r,
                            ..d.clone()
                        });
                    }
                }
                None => {
                    for s in candidates {
                        let r = d.rect.translate(s.0, s.1);
                        if let Some(c) = r.clip(w, h) {
                            forced_rows.push((c.y as u32, c.bottom() as u32));
                            unconfirmed.push(Detection {
                                rect: r,
                                ..d.clone()
                            });
                        }
                    }
                }
            }
        }

        self.since_full += 1;
        let refresh = self.opt.refresh_every > 0 && self.since_full >= self.opt.refresh_every;
        let mut dirty_rows = cm.dirty_rows.clone();
        dirty_rows.extend(forced_rows);
        dirty_rows.sort_unstable();
        let result = if dirty_rows.is_empty() && !refresh {
            self.prev_dets = carried.clone();
            FrameResult {
                detections: carried,
                kind: FrameKind::Reused,
                shift: dominant,
                shifts: shifts.clone(),
                ocr_area: 0,
            }
        } else {
            let bands = motion::bands(&dirty_rows, self.opt.band_margin, w, h);
            let band_area: u64 = bands.iter().map(|b| b.area()).sum();
            let full = refresh
                || self.opt.full_ocr_on_change
                || band_area as f32 > full_rect.area() as f32 * self.opt.full_ocr_threshold;
            let regions = if full { vec![full_rect] } else { bands };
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
            match self.locator.locate(crop.as_ref().unwrap_or(frame)) {
                Ok(found) => {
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
                Err(e) => {
                    log::warn!("OCR failed, masking the whole frame: {e}");
                    let dets = vec![Detection {
                        rect: Rect::new(0, 0, frame.width(), frame.height()),
                        class: Class::Secret,
                        rule_id: "ocr_failure".into(),
                        rule_name: "OCR 失敗 (フレーム全体をマスク)".into(),
                    }];
                    self.prev_dets = Vec::new();
                    return FrameResult {
                        detections: dets,
                        kind: FrameKind::FailClosed,
                        shift,
                        shifts,
                        ocr_area: area,
                    };
                }
            }
        }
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
