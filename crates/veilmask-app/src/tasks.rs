//! Background work: loading OCR, image detection, video jobs.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use veilmask_core::ocr::{OcrLine, TextLocator};
use veilmask_core::{Profile, Scanner};
use veilmask_ocr::{OcrOptions, PaddleOcr};
use veilmask_video::{FfmpegMedia, ManualMask, Progress, VideoJob, VideoOptions, VideoReport};

pub enum TaskResult {
    OcrLoaded(Result<Arc<PaddleOcr>, String>),
    ImageLines {
        item_id: u64,
        lines: Result<Vec<OcrLine>, String>,
    },
    FrameLines {
        item_id: u64,
        frame: u64,
        lines: Result<Vec<OcrLine>, String>,
    },
    VideoDone {
        item_id: u64,
        output: PathBuf,
        check_only: bool,
        result: Result<Box<VideoReport>, String>,
    },
}

pub struct Tasks {
    pub tx: Sender<TaskResult>,
    pub rx: Receiver<TaskResult>,
}

impl Tasks {
    pub fn new() -> Tasks {
        let (tx, rx) = channel();
        Tasks { tx, rx }
    }

    pub fn load_ocr(&self, ctx: egui::Context) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let r = PaddleOcr::load_default(&OcrOptions::default())
                .map(Arc::new)
                .map_err(|e| e.to_string());
            let _ = tx.send(TaskResult::OcrLoaded(r));
            ctx.request_repaint();
        });
    }

    pub fn detect_image(
        &self,
        ctx: egui::Context,
        ocr: Arc<PaddleOcr>,
        item_id: u64,
        image: image::RgbImage,
    ) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let lines = ocr.locate(&image).map_err(|e| e.to_string());
            let _ = tx.send(TaskResult::ImageLines { item_id, lines });
            ctx.request_repaint();
        });
    }

    pub fn detect_frame(
        &self,
        ctx: egui::Context,
        ocr: Arc<PaddleOcr>,
        item_id: u64,
        frame: u64,
        image: image::RgbImage,
    ) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let lines = ocr.locate(&image).map_err(|e| e.to_string());
            let _ = tx.send(TaskResult::FrameLines {
                item_id,
                frame,
                lines,
            });
            ctx.request_repaint();
        });
    }
}

/// A running video job, shared with the UI.
pub struct VideoRun {
    pub item_id: u64,
    pub progress: Arc<Mutex<Option<Progress>>>,
    pub cancel: Arc<AtomicBool>,
}

#[allow(clippy::too_many_arguments)]
pub fn start_video(
    tasks: &Tasks,
    ctx: egui::Context,
    item_id: u64,
    input: PathBuf,
    output: PathBuf,
    ffmpeg: PathBuf,
    profile: Profile,
    scanner: Scanner,
    ocr: Option<Arc<PaddleOcr>>,
    manual: Vec<ManualMask>,
    options: VideoOptions,
) -> VideoRun {
    let progress = Arc::new(Mutex::new(None));
    let cancel = Arc::new(AtomicBool::new(false));
    let (p2, c2, tx) = (progress.clone(), cancel.clone(), tasks.tx.clone());
    let check_only = options.check_only;
    std::thread::spawn(move || {
        // A second engine lets verification run alongside analysis. If it
        // cannot be loaded, both share the first one.
        let verify_ocr = if ocr.is_some() && (options.verify || options.check_only) {
            PaddleOcr::load_default(&OcrOptions::default()).ok()
        } else {
            None
        };
        let job = VideoJob {
            profile: &profile,
            scanner,
            locator: ocr.as_deref().map(|o| o as &dyn TextLocator),
            verify_locator: verify_ocr.as_ref().map(|o| o as &dyn TextLocator),
            manual,
            options,
        };
        let mut last = std::time::Instant::now();
        let mut run = |media: FfmpegMedia| {
            veilmask_video::process(&job, &media, &mut |p| {
                *p2.lock().unwrap() = Some(p);
                if last.elapsed().as_millis() > 100 {
                    ctx.request_repaint();
                    last = std::time::Instant::now();
                }
                !c2.load(Ordering::Relaxed)
            })
        };
        let result = FfmpegMedia::open(ffmpeg, input, output.clone())
            .and_then(&mut run)
            .map(Box::new)
            .map_err(|e| e.to_string());
        let _ = tx.send(TaskResult::VideoDone {
            item_id,
            output,
            check_only,
            result,
        });
        ctx.request_repaint();
    });
    VideoRun {
        item_id,
        progress,
        cancel,
    }
}
