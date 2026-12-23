//! The offline video job: analyse → render → verify (→ fix → render ...).
//!
//! Guarantees, in order of strength:
//! 1. Every frame is analysed. A frame is never skipped; unchanged pixels
//!    reuse earlier results only when they are pixel-identical (after a
//!    verified shift).
//! 2. Masks are extended `temporal_pad` frames before and after every
//!    detection, also at the shifted position, to cover OCR flicker.
//! 3. OCR failure masks the whole frame.
//! 4. Every masked frame is OCR'd again. In the first round this runs in
//!    a second thread while analysis continues, on the masked frames as they
//!    are sent to the encoder (or, with `verify_output_file`, on the decoded
//!    output). Any remaining finding is masked and the video re-rendered,
//!    and later rounds check the decoded output. If findings remain after the
//!    last round, those frames are masked completely.
//! 5. The output is written to a temporary file and only renamed to the
//!    target name after all of the above succeeded.

use crate::analyzer::{Analyzer, AnalyzerOptions, FrameKind};
use crate::ffmpeg::{
    self, EncoderChoice, FfmpegError, FrameReader, FrameWriter, VideoInfo, WriterOptions,
};
use crate::motion::{self, Gray, Shift};
use crate::track::{self, ManualMask};
use image::RgbImage;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::time::Instant;
use veilmask_core::imaging::{MaskOp, apply_masks_rgb};
use veilmask_core::ocr::TextLocator;
use veilmask_core::{Class, Profile, Rect, Scanner};

#[derive(Debug, Clone)]
pub struct VideoOptions {
    pub analyzer: AnalyzerOptions,
    /// Frames before and after each detection that are masked too.
    pub temporal_pad: u32,
    pub keep_audio: bool,
    /// Run OCR-based automatic detection.
    pub auto_detect: bool,
    /// Decode the output and OCR it again.
    pub verify: bool,
    /// Verification OCRs every N-th frame like analysis does; the frames in
    /// between only where they show something neither neighbour shows.
    pub verify_step: u32,
    /// OCR every N-th frame (1 = every frame). Frames in between keep the
    /// masks of the last analysed frame, moved with the content, and masks
    /// are extended at least N-1 frames both ways, so text that appears
    /// between two analysed frames is still covered. The verification pass
    /// then checks every frame of the output.
    pub analyze_every: u32,
    pub max_fix_rounds: u32,
    /// Check the first round on the decoded output file after rendering,
    /// instead of on the masked frames while analysing. Slower.
    pub verify_output_file: bool,
    /// Do not write anything: only check `input` (typically an already
    /// masked video) for text the profile would mask, and report the frames.
    pub check_only: bool,
}

impl VideoOptions {
    /// Frames masks are extended before and after each detection.
    pub fn effective_pad(&self) -> u32 {
        self.temporal_pad.max(self.analyze_every.max(1) - 1)
    }
}

impl Default for VideoOptions {
    fn default() -> Self {
        VideoOptions {
            analyzer: AnalyzerOptions::default(),
            temporal_pad: 3,
            keep_audio: true,
            auto_detect: true,
            verify: true,
            verify_step: 4,
            analyze_every: 1,
            max_fix_rounds: 2,
            verify_output_file: false,
            check_only: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Stage {
    Analyze,
    Render(u32),
    Verify(u32),
}

#[derive(Debug, Clone, Copy)]
pub struct Progress {
    pub stage: Stage,
    pub frame: u64,
    pub total: u64,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct VideoReport {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub frames: u64,
    pub encoder: String,
    pub full_ocr_frames: u64,
    pub partial_ocr_frames: u64,
    pub reused_frames: u64,
    /// Frames not OCR'd because of `analyze_every`.
    pub skipped_frames: u64,
    pub detections_by_class: BTreeMap<Class, u64>,
    pub fail_closed_frames: Vec<u64>,
    pub lost_track_frames: Vec<u64>,
    pub verify_rounds: u32,
    pub leak_frames_fixed: Vec<u64>,
    pub full_frame_masked: Vec<u64>,
    pub verified: bool,
    /// Wall-clock seconds spent in each stage.
    pub seconds_analyze: f64,
    pub seconds_render: f64,
    pub seconds_verify: f64,
    /// Wall-clock seconds of the whole job. Analysis, rendering and the first
    /// verification overlap, so this is less than their sum.
    pub seconds_total: f64,
    /// Check-only runs: frames on which maskable text is still visible.
    pub leaks_found: Vec<u64>,
}

#[derive(Debug, thiserror::Error)]
pub enum VideoError {
    #[error(transparent)]
    Ffmpeg(#[from] FfmpegError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("cancelled")]
    Cancelled,
    #[error("automatic detection needs the OCR models: {0}")]
    NoOcr(String),
}

pub struct VideoJob<'a> {
    pub input: PathBuf,
    pub output: PathBuf,
    pub ffmpeg: PathBuf,
    pub profile: &'a Profile,
    pub scanner: Scanner,
    pub locator: Option<&'a dyn TextLocator>,
    /// A second OCR engine for verification, so that it can run at the same
    /// time as analysis. `None` shares `locator` (the two then take turns).
    pub verify_locator: Option<&'a dyn TextLocator>,
    pub manual: Vec<ManualMask>,
    pub options: VideoOptions,
}

#[derive(Debug, Clone, Default)]
struct FrameMasks {
    items: Vec<(Rect, Class)>,
    shift: Shift,
}

/// Progress callback: return `false` to cancel.
pub type ProgressFn<'a> = dyn FnMut(Progress) -> bool + 'a;

pub fn process(job: &VideoJob, progress: &mut ProgressFn) -> Result<VideoReport, VideoError> {
    if job.options.auto_detect && job.locator.is_none() {
        return Err(VideoError::NoOcr("OCR engine not loaded".into()));
    }
    let info = ffmpeg::probe(&job.ffmpeg, &job.input)?;
    if job.options.check_only {
        if job.locator.is_none() {
            return Err(VideoError::NoOcr("OCR engine not loaded".into()));
        }
        let t = std::time::Instant::now();
        let total = info.estimated_frames();
        let leaks = verify(job, &info, &job.input, 0, total, progress)?;
        return Ok(VideoReport {
            width: info.width,
            height: info.height,
            fps: info.fps,
            frames: total,
            verify_rounds: 1,
            verified: leaks.is_empty(),
            leaks_found: leaks.keys().copied().collect(),
            seconds_verify: t.elapsed().as_secs_f64(),
            ..Default::default()
        });
    }
    let encoder = ffmpeg::pick_encoder(&job.ffmpeg, &job.output)?;
    let mut report = VideoReport {
        width: info.width,
        height: info.height,
        fps: info.fps,
        encoder: encoder.name.clone(),
        ..Default::default()
    };

    let t0 = std::time::Instant::now();
    let tmp = temp_output(&job.output);
    let can_verify = job.options.verify && job.locator.is_some();
    let stream_verify = can_verify && !job.options.verify_output_file;
    let (mut masks, first_leaks) = first_pass(
        job,
        &info,
        &encoder,
        &tmp,
        stream_verify,
        &mut report,
        progress,
    )?;
    report.frames = masks.len() as u64;
    let total = masks.len() as u64;
    let mut first_leaks = Some(first_leaks);
    let mut extra: BTreeMap<u64, Vec<(Rect, Class)>> = BTreeMap::new();
    let mut full_frame: Vec<u64> = Vec::new();

    let mut round = 0;
    // After a fix, only the frames that got new masks can differ from the
    // output already checked; those are OCR'd again while rendering.
    let mut recheck: Option<BTreeSet<u64>> = None;
    loop {
        let mut checked_while_rendering = None;
        if round > 0 {
            let t = Instant::now();
            let check = if can_verify && !job.options.verify_output_file {
                recheck.as_ref()
            } else {
                None
            };
            let (leaks, secs) = render(
                job,
                &info,
                &encoder,
                &masks,
                &extra,
                &full_frame,
                &tmp,
                round,
                total,
                check,
                progress,
            )?;
            report.seconds_render += t.elapsed().as_secs_f64() - secs;
            report.seconds_verify += secs;
            checked_while_rendering = leaks;
        }
        if !can_verify {
            break;
        }
        report.verify_rounds = round + 1;
        let known = if round == 0 {
            first_leaks.take().flatten()
        } else {
            checked_while_rendering
        };
        let leaks = match known {
            Some(l) => l,
            None => {
                let t = Instant::now();
                let l = verify(job, &info, &tmp, round, total, progress)?;
                report.seconds_verify += t.elapsed().as_secs_f64();
                l
            }
        };
        if leaks.is_empty() {
            report.verified = true;
            break;
        }
        if round >= job.options.max_fix_rounds {
            // Still leaking: mask those frames completely and stop.
            full_frame.extend(leaks.keys().copied());
            full_frame.sort_unstable();
            full_frame.dedup();
            report.full_frame_masked = full_frame.clone();
            render(
                job,
                &info,
                &encoder,
                &masks,
                &extra,
                &full_frame,
                &tmp,
                round + 1,
                total,
                None,
                progress,
            )?;
            report.verified = true;
            break;
        }
        let pad = job.options.effective_pad() as u64;
        let mut changed = BTreeSet::new();
        for (&j, rects) in &leaks {
            report.leak_frames_fixed.push(j);
            for m in j.saturating_sub(pad)..=(j + pad).min(total.saturating_sub(1)) {
                extra
                    .entry(m)
                    .or_default()
                    .extend(rects.iter().map(|&(r, c)| (r.pad(4), c)));
                changed.insert(m);
            }
        }
        recheck = Some(changed);
        round += 1;
    }
    // Free memory before the rename.
    masks.clear();
    report.seconds_total = t0.elapsed().as_secs_f64();
    std::fs::rename(&tmp, &job.output).or_else(|_| {
        std::fs::copy(&tmp, &job.output)?;
        std::fs::remove_file(&tmp)
    })?;
    Ok(report)
}

fn temp_output(output: &Path) -> PathBuf {
    let ext = output.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
    let stem = output.file_stem().and_then(|s| s.to_str()).unwrap_or("out");
    output.with_file_name(format!(".{stem}.veilmask-partial.{ext}"))
}

/// Called for every analysed frame with all masks known so far.
type FrameSink<'s> = dyn FnMut(u64, &RgbImage, &[FrameMasks]) -> Result<(), VideoError> + 's;

fn analyze(
    job: &VideoJob,
    info: &VideoInfo,
    report: &mut VideoReport,
    progress: &mut ProgressFn,
    sink: &mut FrameSink,
) -> Result<Vec<FrameMasks>, VideoError> {
    let total = info.estimated_frames();
    let mut reader = FrameReader::open(&job.ffmpeg, &job.input, info)?;
    let mut analyzer = match (job.options.auto_detect, job.locator) {
        (true, Some(loc)) => Some(Analyzer::new(
            loc,
            job.scanner.clone(),
            job.options.analyzer.clone(),
        )),
        _ => None,
    };
    let mut out: Vec<FrameMasks> = Vec::new();
    let mut prev: Option<(RgbImage, Gray)> = None;
    // Active manual masks: index into job.manual -> tracker.
    let mut tracks: BTreeMap<usize, track::Tracker> = BTreeMap::new();
    let step = job.options.analyze_every.max(1) as u64;
    // Masks of the last analysed frame, for the frames skipped after it.
    let mut last_auto: Vec<(Rect, Class)> = Vec::new();
    let mut i: u64 = 0;
    let mut next = reader.next_frame()?;
    while let Some(frame) = next.take() {
        next = reader.next_frame()?;
        let is_last = next.is_none();
        let mut fm = FrameMasks::default();
        let shifts: Vec<Shift>;
        // With frame skipping, motion is measured between consecutive frames
        // so that masks follow scrolling in the skipped frames too.
        let cheap_shifts = |prev: &Option<(RgbImage, Gray)>, frame: &RgbImage| match prev {
            Some((pf, pg)) => {
                let g = Gray::from_rgb(frame, 384);
                let coarse = motion::candidate_shifts(pg, &g, 3);
                motion::refine_shifts(pf, frame, &coarse, pg.scale.ceil() as i32 + 1)
            }
            None => Vec::new(),
        };
        if let Some(a) = analyzer.as_mut() {
            let run_ocr = step == 1 || i.is_multiple_of(step) || is_last;
            let local = if step > 1 {
                Some(cheap_shifts(&prev, &frame))
            } else {
                None
            };
            if run_ocr {
                let r = a.analyze(&frame);
                match r.kind {
                    FrameKind::Full => report.full_ocr_frames += 1,
                    FrameKind::Partial => report.partial_ocr_frames += 1,
                    FrameKind::Reused => report.reused_frames += 1,
                    FrameKind::FailClosed => report.fail_closed_frames.push(i),
                }
                last_auto.clear();
                for d in &r.detections {
                    *report.detections_by_class.entry(d.class).or_insert(0) += 1;
                    fm.items.push((d.rect, d.class));
                    last_auto.push((d.rect, d.class));
                }
                match local {
                    Some(l) => {
                        fm.shift = l.first().copied().unwrap_or((0, 0));
                        shifts = l;
                    }
                    None => {
                        fm.shift = r.shift;
                        shifts = r.shifts;
                    }
                }
            } else {
                let l = local.unwrap_or_default();
                fm.shift = l.first().copied().unwrap_or((0, 0));
                for (r, _) in last_auto.iter_mut() {
                    *r = r.translate(fm.shift.0, fm.shift.1);
                }
                fm.items.extend(last_auto.iter().copied());
                report.skipped_frames += 1;
                shifts = l;
            }
        } else if prev.is_some() {
            shifts = cheap_shifts(&prev, &frame);
            fm.shift = shifts.first().copied().unwrap_or((0, 0));
        } else {
            shifts = Vec::new();
        }

        // Manual masks.
        for (idx, m) in job.manual.iter().enumerate() {
            if i == m.start {
                tracks.insert(idx, track::Tracker::new(m.rect));
            }
            if i > m.end {
                tracks.remove(&idx);
            }
        }
        let mut lost = false;
        for (&idx, tracker) in tracks.iter_mut() {
            let m = &job.manual[idx];
            let mut rect = tracker.rect();
            if m.track
                && i > m.start
                && let Some((pf, _)) = &prev
            {
                let st = tracker.step(pf, &frame, &shifts);
                lost |= st.lost;
                rect = st.rect;
            }
            fm.items.push((rect, m.class));
        }
        if lost {
            report.lost_track_frames.push(i);
        }

        let gray = if analyzer.is_none() || step > 1 {
            Gray::from_rgb(&frame, 384)
        } else {
            Gray {
                w: 0,
                h: 0,
                data: Vec::new(),
                scale: 1.0,
            }
        };
        out.push(fm);
        sink(i, &frame, &out)?;
        prev = Some((frame, gray));
        i += 1;
        if !progress(Progress {
            stage: Stage::Analyze,
            frame: i,
            total: total.max(i),
        }) {
            return Err(VideoError::Cancelled);
        }
    }
    Ok(out)
}

/// Masks for frame `j`, including temporal padding.
fn masks_for(
    j: usize,
    masks: &[FrameMasks],
    prefix: &[(i64, i64)],
    pad: usize,
) -> Vec<(Rect, Class)> {
    let lo = j.saturating_sub(pad);
    let hi = (j + pad).min(masks.len().saturating_sub(1));
    let mut v = Vec::new();
    for (m, fm) in masks.iter().enumerate().take(hi + 1).skip(lo) {
        let dx = (prefix[j].0 - prefix[m].0) as i32;
        let dy = (prefix[j].1 - prefix[m].1) as i32;
        for &(r, c) in &fm.items {
            v.push((r, c));
            if m != j && (dx, dy) != (0, 0) {
                v.push((r.translate(dx, dy), c));
            }
        }
    }
    v
}

#[allow(clippy::too_many_arguments)]
fn render(
    job: &VideoJob,
    info: &VideoInfo,
    encoder: &EncoderChoice,
    masks: &[FrameMasks],
    extra: &BTreeMap<u64, Vec<(Rect, Class)>>,
    full_frame: &[u64],
    tmp: &Path,
    round: u32,
    total: u64,
    check: Option<&BTreeSet<u64>>,
    progress: &mut ProgressFn,
) -> Result<(Option<Leaks>, f64), VideoError> {
    // Frames in `check` are OCR'd again once masked, each on its own.
    let mut checker = match (check, job.verify_locator.or(job.locator)) {
        (Some(_), Some(loc)) => {
            let mut c = Checker::new(job, loc);
            c.step = 1;
            Some(c)
        }
        _ => None,
    };
    let mut check_secs = 0.0;
    let mut prefix = Vec::with_capacity(masks.len());
    let mut acc = (0i64, 0i64);
    for fm in masks {
        acc.0 += fm.shift.0 as i64;
        acc.1 += fm.shift.1 as i64;
        prefix.push(acc);
    }
    let mut reader = FrameReader::open(&job.ffmpeg, &job.input, info)?;
    let mut writer = FrameWriter::create(
        &job.ffmpeg,
        &job.input,
        tmp,
        info,
        encoder,
        &WriterOptions {
            keep_audio: job.options.keep_audio,
        },
    )?;
    let pad = job.options.effective_pad() as usize;
    let mut j = 0usize;
    while let Some(mut frame) = reader.next_frame()? {
        let full = Rect::new(0, 0, frame.width(), frame.height());
        let mut items = if j < masks.len() {
            masks_for(j, masks, &prefix, pad)
        } else {
            // More frames than during analysis (should not happen): fail closed.
            vec![(full, Class::Secret)]
        };
        if let Some(e) = extra.get(&(j as u64)) {
            items.extend(e.iter().copied());
        }
        if full_frame.binary_search(&(j as u64)).is_ok() {
            items.push((full, Class::Secret));
        }
        mask_frame(job, &mut frame, items);
        writer.write(&frame)?;
        if let (Some(c), Some(set)) = (checker.as_mut(), check)
            && set.contains(&(j as u64))
        {
            let t = Instant::now();
            c.check(j as u64, frame, Vec::new());
            check_secs += t.elapsed().as_secs_f64();
        }
        j += 1;
        if !progress(Progress {
            stage: Stage::Render(round),
            frame: j as u64,
            total,
        }) {
            return Err(VideoError::Cancelled);
        }
    }
    writer.finish()?;
    Ok((checker.map(|c| c.leaks), check_secs))
}

fn mask_frame(job: &VideoJob, frame: &mut RgbImage, items: Vec<(Rect, Class)>) {
    let ops: Vec<MaskOp> = items
        .into_iter()
        .map(|(rect, class)| MaskOp {
            rect,
            class,
            style: job.profile.image_style_for(class),
        })
        .collect();
    apply_masks_rgb(frame, &ops);
}

type Leaks = BTreeMap<u64, Vec<(Rect, Class)>>;

/// Analysis, rendering and the first verification in one pass over the
/// input. A frame is masked and sent to the encoder as soon as the masks of
/// all frames it takes padding from are known, and to the checker thread,
/// which OCRs it again with its own engine while analysis goes on.
#[allow(clippy::too_many_arguments)]
fn first_pass(
    job: &VideoJob,
    info: &VideoInfo,
    encoder: &EncoderChoice,
    tmp: &Path,
    stream_verify: bool,
    report: &mut VideoReport,
    progress: &mut ProgressFn,
) -> Result<(Vec<FrameMasks>, Option<Leaks>), VideoError> {
    let writer = FrameWriter::create(
        &job.ffmpeg,
        &job.input,
        tmp,
        info,
        encoder,
        &WriterOptions {
            keep_audio: job.options.keep_audio,
        },
    )?;
    let cancel = AtomicBool::new(false);
    let checked = AtomicU64::new(0);
    std::thread::scope(|s| {
        let mut checker_thread = None;
        let mut tx = None;
        if stream_verify && let Some(loc) = job.verify_locator.or(job.locator) {
            // Enough frames to smooth out slow frames on either side,
            // within about 400 MB.
            let frame_bytes = (info.width as usize * info.height as usize * 3).max(1);
            let cap = (400_000_000 / frame_bytes).clamp(4, 64);
            let (t, rx) = sync_channel::<(u64, RgbImage, Vec<Rect>)>(cap);
            tx = Some(t);
            let (cancel, checked) = (&cancel, &checked);
            checker_thread = Some(s.spawn(move || {
                let mut c = Checker::new(job, loc);
                let mut busy = 0.0;
                for (j, frame, masked) in rx {
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let t = Instant::now();
                    c.check(j, frame, masked);
                    busy += t.elapsed().as_secs_f64();
                    checked.store(j + 1, Ordering::Relaxed);
                }
                let t = Instant::now();
                c.finish();
                busy += t.elapsed().as_secs_f64();
                log::debug!(
                    "verification: {} in-between frames OCR'd in part",
                    c.spot_frames
                );
                (c.leaks, busy)
            }));
        }
        let run = || -> Result<(Vec<FrameMasks>, Option<Leaks>), VideoError> {
            let mut st = Streamer {
                pending: VecDeque::new(),
                prefix: Vec::new(),
                writer,
                tx,
                pad: job.options.effective_pad() as usize,
                seconds: 0.0,
            };
            let t = Instant::now();
            let masks = analyze(job, info, report, progress, &mut |i, frame, masks| {
                st.push(job, i, frame, masks)
            })?;
            st.finish(job, &masks)?;
            report.seconds_analyze = t.elapsed().as_secs_f64() - st.seconds;
            report.seconds_render = st.seconds;
            let Streamer { writer, tx, .. } = st;
            drop(tx);
            let t = Instant::now();
            writer.finish()?;
            report.seconds_render += t.elapsed().as_secs_f64();
            let Some(h) = checker_thread else {
                return Ok((masks, None));
            };
            while !h.is_finished() {
                if !progress(Progress {
                    stage: Stage::Verify(0),
                    frame: checked.load(Ordering::Relaxed),
                    total: masks.len() as u64,
                }) {
                    return Err(VideoError::Cancelled);
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            let (leaks, busy) = h.join().expect("verification thread panicked");
            report.seconds_verify += busy;
            Ok((masks, Some(leaks)))
        };
        let r = run();
        if r.is_err() {
            cancel.store(true, Ordering::Relaxed);
        }
        r
    })
}

/// Masks frames of the first pass in order, as soon as their padding is known.
struct Streamer {
    pending: VecDeque<(u64, RgbImage)>,
    prefix: Vec<(i64, i64)>,
    writer: FrameWriter,
    tx: Option<SyncSender<(u64, RgbImage, Vec<Rect>)>>,
    pad: usize,
    seconds: f64,
}

impl Streamer {
    fn push(
        &mut self,
        job: &VideoJob,
        i: u64,
        frame: &RgbImage,
        masks: &[FrameMasks],
    ) -> Result<(), VideoError> {
        let t = Instant::now();
        while self.prefix.len() < masks.len() {
            let (x, y) = self.prefix.last().copied().unwrap_or((0, 0));
            let s = masks[self.prefix.len()].shift;
            self.prefix.push((x + s.0 as i64, y + s.1 as i64));
        }
        self.pending.push_back((i, frame.clone()));
        while let Some(&(j, _)) = self.pending.front() {
            if j as usize + self.pad >= masks.len() {
                break;
            }
            let (j, f) = self.pending.pop_front().expect("front exists");
            self.emit(job, j, f, masks)?;
        }
        self.seconds += t.elapsed().as_secs_f64();
        Ok(())
    }

    fn finish(&mut self, job: &VideoJob, masks: &[FrameMasks]) -> Result<(), VideoError> {
        let t = Instant::now();
        while let Some((j, f)) = self.pending.pop_front() {
            self.emit(job, j, f, masks)?;
        }
        self.seconds += t.elapsed().as_secs_f64();
        Ok(())
    }

    fn emit(
        &mut self,
        job: &VideoJob,
        j: u64,
        mut frame: RgbImage,
        masks: &[FrameMasks],
    ) -> Result<(), VideoError> {
        let items = masks_for(j as usize, masks, &self.prefix, self.pad);
        let rects: Vec<Rect> = items.iter().map(|&(r, _)| r).collect();
        mask_frame(job, &mut frame, items);
        self.writer.write(&frame)?;
        if let Some(tx) = &self.tx {
            // A closed channel means the checker stopped; its result says why.
            let _ = tx.send((j, frame, rects));
        }
        Ok(())
    }
}

/// OCRs masked frames again, like the input was analysed: only what changed
/// since the previous checked frame is read again, so a still or scrolling
/// screen costs little. Layout heuristics and catch-all rules are off: in
/// the output, values next to labels are masked, and OCR noise at mask edges
/// looks like IDs to catch-all rules.
///
/// With `verify_step` N > 1, every N-th frame is checked like that. The
/// frames in between are still checked, more cheaply: only the parts that
/// appear in neither checked neighbour (at the same place or moved with the
/// content) are OCR'd. Whatever they show that is not new was checked in a
/// neighbour.
struct Checker<'a> {
    analyzer: Analyzer<'a>,
    step: u64,
    leaks: Leaks,
    last: Option<RgbImage>,
    /// Frames waiting for the next checked frame, with their mask boxes.
    pending: Vec<(u64, RgbImage, Vec<Rect>)>,
    spot_frames: u64,
}

impl<'a> Checker<'a> {
    fn new(job: &VideoJob, loc: &'a dyn TextLocator) -> Checker<'a> {
        let mut opt = job.options.analyzer.clone();
        opt.map.layout = false;
        Checker {
            analyzer: Analyzer::new(loc, job.scanner.without_fallback(), opt),
            step: job.options.verify_step.max(1) as u64,
            leaks: BTreeMap::new(),
            last: None,
            pending: Vec::new(),
            spot_frames: 0,
        }
    }

    /// `masked`: the boxes painted over in this frame (may be empty).
    fn check(&mut self, j: u64, frame: RgbImage, masked: Vec<Rect>) {
        if self.step > 1 && !j.is_multiple_of(self.step) {
            self.pending.push((j, frame, masked));
            return;
        }
        let found = self.analyzer.analyze(&frame).detections;
        self.add(j, found);
        let pending = std::mem::take(&mut self.pending);
        for (k, f, m) in &pending {
            self.spot(*k, f, m, Some(&frame));
        }
        if self.step > 1 {
            self.last = Some(frame);
        }
    }

    fn finish(&mut self) {
        for (k, f, m) in std::mem::take(&mut self.pending) {
            self.spot(k, &f, &m, None);
        }
    }

    fn spot(&mut self, j: u64, frame: &RgbImage, masked: &[Rect], next: Option<&RgbImage>) {
        let (w, h) = frame.dimensions();
        let mut new = match &self.last {
            Some(prev) => crate::analyzer::unexplained_tiles(prev, frame, masked),
            None => vec![Rect::new(0, 0, w, h)],
        };
        if let Some(next) = next {
            let after = crate::analyzer::unexplained_tiles(next, frame, masked);
            new.retain(|t| after.iter().any(|a| a.intersects(t)));
        }
        if new.is_empty() {
            return;
        }
        self.spot_frames += 1;
        let o = self.analyzer.options();
        let regions = motion::regions(&new, &[], o.side_margin, o.band_margin, w, h);
        let found = self.analyzer.spot_check(frame, &regions);
        self.add(j, found);
    }

    fn add(&mut self, j: u64, found: Vec<veilmask_core::ocr::Detection>) {
        for d in &found {
            log::debug!("frame {j}: still visible: {} at {:?}", d.rule_id, d.rect);
        }
        if !found.is_empty() {
            self.leaks
                .entry(j)
                .or_default()
                .extend(found.into_iter().map(|d| (d.rect, d.class)));
        }
    }
}

fn verify(
    job: &VideoJob,
    info: &VideoInfo,
    tmp: &Path,
    round: u32,
    total: u64,
    progress: &mut ProgressFn,
) -> Result<Leaks, VideoError> {
    let Some(loc) = job.verify_locator.or(job.locator) else {
        return Ok(BTreeMap::new());
    };
    let out_info = ffmpeg::probe(&job.ffmpeg, tmp)?;
    let info = VideoInfo {
        width: out_info.width,
        height: out_info.height,
        fps: info.fps,
        ..out_info
    };
    let mut reader = FrameReader::open(&job.ffmpeg, tmp, &info)?;
    let mut checker = Checker::new(job, loc);
    let mut j = 0u64;
    while let Some(frame) = reader.next_frame()? {
        checker.check(j, frame, Vec::new());
        j += 1;
        if !progress(Progress {
            stage: Stage::Verify(round),
            frame: j,
            total,
        }) {
            return Err(VideoError::Cancelled);
        }
    }
    checker.finish();
    Ok(checker.leaks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temporal_padding_with_shift() {
        let r = Rect::new(10, 100, 50, 10);
        let masks = vec![
            FrameMasks {
                items: vec![],
                shift: (0, 0),
            },
            FrameMasks {
                items: vec![],
                shift: (0, -20),
            },
            FrameMasks {
                items: vec![(r, Class::Secret)],
                shift: (0, -20),
            },
        ];
        let mut prefix = vec![];
        let mut acc = (0i64, 0i64);
        for m in &masks {
            acc.0 += m.shift.0 as i64;
            acc.1 += m.shift.1 as i64;
            prefix.push(acc);
        }
        // Frame 0 gets the detection of frame 2, both at the same place and
        // moved back by the scroll (+40 px).
        let v = masks_for(0, &masks, &prefix, 3);
        assert!(v.contains(&(r, Class::Secret)));
        assert!(v.contains(&(r.translate(0, 40), Class::Secret)));
    }
}
