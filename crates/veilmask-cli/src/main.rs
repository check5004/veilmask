//! veilmask command line interface.

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use veilmask_core::imaging::{self, MaskOp};
use veilmask_core::ocr::{
    DEFAULT_PADDING_PERCENT, MAX_PADDING_PERCENT, MapOptions, TextLocator, detect_in_lines,
};
use veilmask_core::spec::Capabilities;
use veilmask_core::{Engine, Profile};
use veilmask_ocr::{OcrOptions, PaddleOcr};
use veilmask_video::{FfmpegMedia, ManualMask, VideoJob, VideoOptions};

#[derive(Parser)]
#[command(
    name = "veilmask-cli",
    version,
    about = "Mask secrets and personal information in text, images and videos. Runs fully offline."
)]
struct Cli {
    /// Config file with extra rules and profiles (default: user config dir).
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    /// Profile id (see `veilmask-cli rules`).
    #[arg(long, short, global = true, default_value = "ai_upload")]
    profile: String,
    /// Mask every piece of text the OCR finds (images and videos).
    #[arg(long, global = true)]
    all_text: bool,
    /// Margin around detected text, in percent of the text height (images
    /// and videos).
    #[arg(
        long,
        global = true,
        value_name = "PERCENT",
        default_value_t = DEFAULT_PADDING_PERCENT,
        value_parser = clap::value_parser!(u32).range(0..=MAX_PADDING_PERCENT as i64)
    )]
    padding: u32,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Mask a text file ("-" = stdin/stdout).
    Text {
        input: PathBuf,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Mask an image (OCR) and remove its metadata.
    Image {
        input: PathBuf,
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Extra manual mask: x,y,w,h (repeatable).
        #[arg(long = "rect")]
        rects: Vec<String>,
        /// Only strip metadata and apply manual rects; no OCR.
        #[arg(long)]
        no_ocr: bool,
    },
    /// Mask a video (OCR on every changed frame + verification).
    Video {
        input: PathBuf,
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// OCR the whole frame whenever anything changes (slower).
        #[arg(long)]
        strict: bool,
        /// Skip the verification pass.
        #[arg(long)]
        no_verify: bool,
        /// Only check INPUT (an already masked video) and list the frames on
        /// which maskable text is still visible. Writes nothing.
        #[arg(long)]
        check_only: bool,
        /// OCR every N-th frame only (faster; masks are carried and extended
        /// in between, and the verification pass still checks every frame).
        #[arg(long, default_value_t = 1)]
        analyze_every: u32,
        /// Verification: OCR every N-th frame fully. The frames in between are
        /// checked too, by OCR of only what neither neighbour shows.
        #[arg(long, default_value_t = 4)]
        verify_every: u32,
        /// Verify the decoded output file after rendering instead of the masked
        /// frames during analysis (slower).
        #[arg(long)]
        verify_file: bool,
        /// Remove the audio track.
        #[arg(long)]
        drop_audio: bool,
        /// Frames masked before/after each detection.
        #[arg(long, default_value_t = 3)]
        pad_frames: u32,
        /// Manual mask "x,y,w,h[@start-end][:track]" in frames (repeatable).
        #[arg(long = "rect")]
        rects: Vec<String>,
        /// Only manual masks; no OCR.
        #[arg(long)]
        no_ocr: bool,
        /// Print the report as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Remove metadata (EXIF/GPS etc.) from an image without masking.
    Strip {
        input: PathBuf,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// List rules and profiles.
    Rules,
    /// Show machine capabilities and enabled features.
    Spec,
}

fn default_output(input: &Path, ext: Option<&str>) -> PathBuf {
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("output");
    let ext = ext
        .map(str::to_string)
        .or_else(|| {
            input
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_string)
        })
        .unwrap_or_else(|| "txt".into());
    input.with_file_name(format!("{stem}.masked.{ext}"))
}

fn parse_rect(s: &str) -> Result<veilmask_core::Rect> {
    let v: Vec<i64> = s
        .split(',')
        .map(|p| p.trim().parse::<i64>())
        .collect::<Result<_, _>>()
        .with_context(|| format!("invalid rect `{s}` (expected x,y,w,h)"))?;
    if v.len() != 4 || v[2] <= 0 || v[3] <= 0 {
        bail!("invalid rect `{s}` (expected x,y,w,h)");
    }
    Ok(veilmask_core::Rect::new(
        v[0] as i32,
        v[1] as i32,
        v[2] as u32,
        v[3] as u32,
    ))
}

fn parse_manual(s: &str) -> Result<ManualMask> {
    let (s, track) = match s.strip_suffix(":track") {
        Some(rest) => (rest, true),
        None => (s, false),
    };
    let (rect, range) = match s.split_once('@') {
        Some((r, range)) => (r, Some(range)),
        None => (s, None),
    };
    let (start, end) = match range {
        Some(r) => {
            let (a, b) = r.split_once('-').context("range must be start-end")?;
            (a.parse()?, if b.is_empty() { u64::MAX } else { b.parse()? })
        }
        None => (0, u64::MAX),
    };
    Ok(ManualMask {
        rect: parse_rect(rect)?,
        class: veilmask_core::Class::Secret,
        start,
        end,
        track,
    })
}

fn load_ocr() -> Result<PaddleOcr> {
    PaddleOcr::load_default(&OcrOptions::default()).map_err(|e| anyhow::anyhow!("{e}"))
}

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let cli = Cli::parse();
    let engine = Engine::load(cli.config.as_deref())?;
    let mut profile: Profile = engine
        .profile(&cli.profile)
        .cloned()
        .with_context(|| format!("unknown profile `{}`", cli.profile))?;
    profile.mask_all_text |= cli.all_text;
    let map = MapOptions::default().with_padding_percent(cli.padding);

    match cli.cmd {
        Cmd::Text { input, output } => {
            let text = if input.as_os_str() == "-" {
                let mut s = String::new();
                std::io::stdin().read_to_string(&mut s)?;
                s
            } else {
                std::fs::read_to_string(&input)
                    .with_context(|| format!("reading {}", input.display()))?
            };
            let (masked, findings) = veilmask_core::mask_text(&engine, &profile, &text);
            match (input.as_os_str() == "-", output) {
                (_, Some(o)) => std::fs::write(&o, masked)?,
                (true, None) => std::io::stdout().write_all(masked.as_bytes())?,
                (false, None) => std::fs::write(default_output(&input, None), masked)?,
            }
            eprintln!("{} 件をマスクしました", findings.len());
        }
        Cmd::Image {
            input,
            output,
            rects,
            no_ocr,
        } => {
            let out = output.unwrap_or_else(|| default_output(&input, None));
            let img = imaging::load_oriented(&input)?;
            let mut ops: Vec<MaskOp> = Vec::new();
            for r in &rects {
                ops.push(MaskOp {
                    rect: parse_rect(r)?,
                    class: veilmask_core::Class::Secret,
                    style: veilmask_core::ImageStyle::Solid,
                });
            }
            if !no_ocr {
                let ocr = load_ocr()?;
                let lines = ocr
                    .locate(&img.to_rgb8())
                    .map_err(|e| anyhow::anyhow!("{e}"))?;
                let dets = detect_in_lines(&engine.scanner(&profile), &lines, map);
                for d in &dets {
                    eprintln!("  [{}] {} {:?}", d.class.tag(), d.rule_name, d.rect);
                    ops.push(MaskOp {
                        rect: d.rect,
                        class: d.class,
                        style: profile.image_style_for(d.class),
                    });
                }
            }
            let mut rgba = img.to_rgba8();
            imaging::apply_masks_rgba(&mut rgba, &ops);
            imaging::save_clean(&image::DynamicImage::ImageRgba8(rgba), &out)?;
            eprintln!(
                "{} 件をマスクし、メタデータを除去して保存しました: {}",
                ops.len(),
                out.display()
            );
        }
        Cmd::Video {
            input,
            output,
            strict,
            no_verify,
            check_only,
            analyze_every,
            verify_every,
            verify_file,
            drop_audio,
            pad_frames,
            rects,
            no_ocr,
            json,
        } => {
            let out = output.unwrap_or_else(|| default_output(&input, Some("mp4")));
            let ffmpeg =
                veilmask_video::ffmpeg::find_ffmpeg().context("ffmpeg が見つかりません")?;
            let ocr = if no_ocr { None } else { Some(load_ocr()?) };
            let mut options = VideoOptions {
                temporal_pad: pad_frames,
                keep_audio: !drop_audio,
                auto_detect: !no_ocr,
                verify: !no_verify && !no_ocr,
                analyze_every,
                verify_step: verify_every,
                verify_output_file: verify_file,
                check_only,
                ..Default::default()
            };
            options.analyzer.full_ocr_on_change = strict;
            options.analyzer.map = map;
            // A second engine lets verification run alongside analysis.
            let verify_ocr = if options.verify && !check_only {
                Some(load_ocr()?)
            } else {
                None
            };
            let media = FfmpegMedia::open(ffmpeg, input, out.clone())?;
            let job = VideoJob {
                profile: &profile,
                scanner: engine.scanner(&profile),
                locator: ocr.as_ref().map(|o| o as &dyn TextLocator),
                verify_locator: verify_ocr.as_ref().map(|o| o as &dyn TextLocator),
                manual: rects
                    .iter()
                    .map(|r| parse_manual(r))
                    .collect::<Result<_>>()?,
                options,
            };
            let mut last = std::time::Instant::now();
            let report = veilmask_video::process(&job, &media, &mut |p| {
                if last.elapsed().as_millis() > 500 {
                    eprint!("\r{:?} {}/{}      ", p.stage, p.frame, p.total);
                    last = std::time::Instant::now();
                }
                true
            })?;
            eprintln!();
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else if check_only {
                if report.leaks_found.is_empty() {
                    eprintln!(
                        "検証OK: {} フレームに隠すべき文字は見つかりませんでした",
                        report.frames
                    );
                } else {
                    let secs: Vec<String> = report
                        .leaks_found
                        .iter()
                        .map(|f| format!("{:.2}s", *f as f64 / report.fps.max(1.0)))
                        .collect();
                    eprintln!(
                        "要確認: {} フレームで隠すべき文字が見えています: {}",
                        report.leaks_found.len(),
                        secs.join(", ")
                    );
                    std::process::exit(2);
                }
            } else {
                eprintln!(
                    "完了: {} フレーム (全体OCR {}, 部分OCR {}, 再利用 {}) / 検証 {} 回 / 修正 {} フレーム / 全面マスク {} フレーム → {}",
                    report.frames,
                    report.full_ocr_frames,
                    report.partial_ocr_frames,
                    report.reused_frames,
                    report.verify_rounds,
                    report.leak_frames_fixed.len(),
                    report.full_frame_masked.len(),
                    out.display()
                );
            }
        }
        Cmd::Strip { input, output } => {
            let out = output.unwrap_or_else(|| default_output(&input, None));
            let img = imaging::load_oriented(&input)?;
            imaging::save_clean(&img, &out)?;
            eprintln!("メタデータを除去しました: {}", out.display());
        }
        Cmd::Rules => {
            for c in veilmask_core::Class::ALL {
                println!("== {} ({})", c.label_ja(), c.tag());
                for r in engine.rules.iter().filter(|r| r.class == c) {
                    let mark = if r.default_enabled { " " } else { "*" };
                    println!(" {mark} {:<24} {}", r.id, r.name);
                }
            }
            println!("\n(* = 既定で無効。プロファイルで有効化)\n\n== プロファイル");
            for p in &engine.profiles {
                println!("  {:<20} {}  {}", p.id, p.name, p.description);
            }
        }
        Cmd::Spec => {
            let caps = Capabilities::detect();
            println!("{}", serde_json::to_string_pretty(&caps)?);
            println!(
                "ffmpeg: {}",
                veilmask_video::ffmpeg::find_ffmpeg()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "見つかりません".into())
            );
            println!(
                "OCR models: {}",
                veilmask_ocr::find_models()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "見つかりません".into())
            );
        }
    }
    Ok(())
}
