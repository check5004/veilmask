//! Play a video through the live masker as if it were a screen, and write
//! what the share window would have shown. Frames that arrive while a frame
//! is being read are skipped, like in a live session; `--every-frame` reads
//! all of them.
//!
//! cargo run --release -p veilmask-live --example live_video -- in.mp4 out.mp4 [profile] [--every-frame]
//!
//! Check the result with `veilmask-cli -p <profile> video out.mp4 --check-only`.

use anyhow::{Context, Result};
use std::path::PathBuf;
use std::time::Instant;
use veilmask_core::Engine;
use veilmask_live::{LiveMasker, MaskerOptions, Pass};
use veilmask_ocr::{OcrOptions, PaddleOcr};
use veilmask_video::ffmpeg::{self, FrameReader, FrameWriter, WriterOptions};

fn main() -> Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let every = args.iter().any(|a| a == "--every-frame");
    args.retain(|a| a != "--every-frame");
    let input = PathBuf::from(args.first().context("input video")?);
    let output = PathBuf::from(args.get(1).context("output video")?);
    let engine = Engine::load(None)?;
    let id = args.get(2).map_or("screen_share", |s| s.as_str());
    let profile = engine.profile(id).context("unknown profile")?.clone();

    let ocr = PaddleOcr::load_default(&OcrOptions::default())?;
    let ff = ffmpeg::find_ffmpeg().context("ffmpeg not found")?;
    let info = ffmpeg::probe(&ff, &input)?;
    let mut reader = FrameReader::open(&ff, &input, &info)?;
    let encoder = ffmpeg::pick_encoder(&ff, &output)?;
    let options = WriterOptions { keep_audio: false };
    let mut writer = FrameWriter::create(&ff, &input, &output, &info, &encoder, &options)?;
    let mut masker = LiveMasker::new(engine.scanner(&profile), profile, MaskerOptions::default());

    let mut shown = None;
    let mut ready_at = 0.0f64;
    let mut times = Vec::new();
    let mut passes = [0u32; 4];
    let mut n = 0u32;
    while let Some(frame) = reader.next_frame()? {
        let t = n as f64 / info.fps.max(1.0);
        n += 1;
        // Until the reader is free again, the last safe frame stays.
        if every || t >= ready_at {
            let started = Instant::now();
            if let Some(out) = masker.process(&ocr, frame, &[]) {
                shown = Some(out.image);
                passes[match out.pass {
                    Pass::Reused => 0,
                    Pass::Partial => 1,
                    Pass::Full => 2,
                    Pass::Covered => 3,
                }] += 1;
            }
            let took = started.elapsed().as_secs_f64();
            times.push(took * 1000.0);
            ready_at = t + took;
        }
        writer.write(shown.as_ref().expect("the first frame is always read"))?;
    }
    writer.finish()?;
    times.sort_by(f64::total_cmp);
    let at = |q: f64| times[((times.len() - 1) as f64 * q) as usize];
    println!(
        "{n} frames, {} read; ms per read: median {:.0}, 90% {:.0}, max {:.0}; reused {}, partial {}, full {}, covered {}",
        times.len(),
        at(0.5),
        at(0.9),
        at(1.0),
        passes[0],
        passes[1],
        passes[2],
        passes[3],
    );
    Ok(())
}
