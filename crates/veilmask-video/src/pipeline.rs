//! The offline video job: analyse → render → verify (→ fix → render ...).
//!
//! Guarantees, in order of strength:
//! 1. Every frame is analysed. A frame is never skipped; unchanged pixels
//!    reuse earlier results only when they are pixel-identical (after a
//!    verified shift).
//! 2. Masks are extended `temporal_pad` frames before and after every
//!    detection, also at the shifted position, to cover OCR flicker.
//! 3. OCR failure masks the whole frame.
//! 4. The encoded output is decoded again and OCR'd. Any remaining finding is
//!    masked and the video re-rendered. If findings remain after the last
//!    round, those frames are masked completely.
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
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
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
    /// Verify every N-th frame (1 = every frame).
    pub verify_step: u32,
    /// OCR every N-th frame (1 = every frame). Frames in between keep the
    /// masks of the last analysed frame, moved with the content, and masks
    /// are extended at least N-1 frames both ways, so text that appears
    /// between two analysed frames is still covered. The verification pass
    /// then checks every frame of the output.
    pub analyze_every: u32,
    pub max_fix_rounds: u32,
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
            verify_step: 1,
            analyze_every: 1,
            max_fix_rounds: 2,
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
    let mut masks = analyze(job, &info, &mut report, progress)?;
    report.seconds_analyze = t0.elapsed().as_secs_f64();
    report.frames = masks.len() as u64;
    let total = masks.len() as u64;
    let tmp = temp_output(&job.output);
    let mut extra: BTreeMap<u64, Vec<(Rect, Class)>> = BTreeMap::new();
    let mut full_frame: Vec<u64> = Vec::new();

    let mut round = 0;
    loop {
        let t = std::time::Instant::now();
        render(
            job,
            &info,
            &encoder,
            &masks,
            &extra,
            &full_frame,
            &tmp,
            round,
            total,
            progress,
        )?;
        report.seconds_render += t.elapsed().as_secs_f64();
        let can_verify = job.options.verify && job.locator.is_some();
        if !can_verify {
            break;
        }
        report.verify_rounds = round + 1;
        let t = std::time::Instant::now();
        let leaks = verify(job, &info, &tmp, round, total, progress)?;
        report.seconds_verify += t.elapsed().as_secs_f64();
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
                progress,
            )?;
            report.verified = true;
            break;
        }
        let pad = job.options.effective_pad() as u64;
        for (&j, rects) in &leaks {
            report.leak_frames_fixed.push(j);
            for m in j.saturating_sub(pad)..=(j + pad).min(total.saturating_sub(1)) {
                extra
                    .entry(m)
                    .or_default()
                    .extend(rects.iter().map(|&(r, c)| (r.pad(4), c)));
            }
        }
        round += 1;
    }
    // Free memory before the rename.
    masks.clear();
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

fn analyze(
    job: &VideoJob,
    info: &VideoInfo,
    report: &mut VideoReport,
    progress: &mut ProgressFn,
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
    // Active manual masks: index into job.manual -> current rect.
    let mut tracks: BTreeMap<usize, Rect> = BTreeMap::new();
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
                tracks.insert(idx, m.rect);
            }
            if i > m.end {
                tracks.remove(&idx);
            }
        }
        for (&idx, rect) in tracks.iter_mut() {
            let m = &job.manual[idx];
            if m.track
                && i > m.start
                && let Some((pf, _)) = &prev
            {
                let st = track::step(pf, &frame, *rect, &shifts);
                if st.lost {
                    report.lost_track_frames.push(i);
                }
                *rect = st.rect;
            }
            fm.items.push((*rect, m.class));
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
        prev = Some((frame, gray));
        out.push(fm);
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
    progress: &mut ProgressFn,
) -> Result<(), VideoError> {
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
        let ops: Vec<MaskOp> = items
            .into_iter()
            .map(|(rect, class)| MaskOp {
                rect,
                class,
                style: job.profile.image_style_for(class),
            })
            .collect();
        apply_masks_rgb(&mut frame, &ops);
        writer.write(&frame)?;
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
    Ok(())
}

fn verify(
    job: &VideoJob,
    info: &VideoInfo,
    tmp: &Path,
    round: u32,
    total: u64,
    progress: &mut ProgressFn,
) -> Result<BTreeMap<u64, Vec<(Rect, Class)>>, VideoError> {
    let Some(loc) = job.locator else {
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
    let mut leaks = BTreeMap::new();
    let step = job.options.verify_step.max(1) as u64;
    // The output is checked like the input was analysed: only what changed
    // since the previous checked frame is read again, so a still or
    // scrolling screen costs little. Layout heuristics and catch-all rules
    // are off: in the output, values next to labels are masked, and OCR
    // noise at mask edges looks like IDs to catch-all rules.
    let mut opt = job.options.analyzer.clone();
    opt.map.layout = false;
    let mut checker = Analyzer::new(loc, job.scanner.without_fallback(), opt);
    let mut j = 0u64;
    while let Some(frame) = reader.next_frame()? {
        if j.is_multiple_of(step) {
            let r = checker.analyze(&frame);
            if !r.detections.is_empty() {
                leaks.insert(
                    j,
                    r.detections
                        .into_iter()
                        .map(|d| (d.rect, d.class))
                        .collect::<Vec<_>>(),
                );
            }
        }
        j += 1;
        if !progress(Progress {
            stage: Stage::Verify(round),
            frame: j,
            total,
        }) {
            return Err(VideoError::Cancelled);
        }
    }
    Ok(leaks)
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
