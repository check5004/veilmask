//! The files the user is working on.

use crate::hints::{self, ImageHint, Summary, TextHint};
use image::{DynamicImage, RgbaImage};
use std::path::{Path, PathBuf};
use veilmask_core::ocr::{MapOptions, OcrLine, detect_in_lines};
use veilmask_core::{Class, Detection, Engine, Finding, Profile, Rect, TextMasker};
use veilmask_video::ffmpeg::VideoInfo;
use veilmask_video::{ManualMask, VideoReport};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Image,
    Video,
}

pub fn kind_of(path: &Path) -> Option<Kind> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "tif" | "tiff" => Kind::Image,
        "mp4" | "mov" | "m4v" | "mkv" | "webm" | "avi" | "wmv" | "flv" | "ts" => Kind::Video,
        _ => Kind::Text,
    })
}

/// A rectangle on an image, found automatically or drawn by hand.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageMask {
    pub rect: Rect,
    pub class: Class,
    pub label: String,
    pub auto: bool,
    pub enabled: bool,
}

impl ImageMask {
    /// Hide the place of a hint. Not automatic: it stays when the mode changes.
    pub fn from_hint(h: &ImageHint) -> ImageMask {
        ImageMask {
            rect: h.rect,
            class: h.info.class,
            label: h.info.label.to_string(),
            auto: false,
            enabled: true,
        }
    }
}

pub struct TextItem {
    pub original: String,
    pub masked: String,
    pub findings: Vec<Finding>,
    /// Places another mode would hide.
    pub hints: Vec<TextHint>,
    pub summary: Summary,
}

impl TextItem {
    pub fn new(original: String) -> TextItem {
        TextItem {
            original,
            masked: String::new(),
            findings: Vec::new(),
            hints: Vec::new(),
            summary: Summary::default(),
        }
    }

    pub fn refresh(&mut self, engine: &Engine, profile: &Profile) {
        let scanner = engine.scanner(profile);
        self.findings = scanner.scan(&self.original);
        self.masked = TextMasker::new(profile.text_style).mask(&self.original, &self.findings);
        self.hints = hints::text_hints(engine, profile, &self.original, &self.findings);
        self.summary = Summary::new(self.findings.len(), self.hints.iter().map(|h| &h.info));
    }
}

pub struct ImageItem {
    pub image: RgbaImage,
    /// OCR lines, kept so that profile changes re-scan without OCR.
    pub lines: Option<Vec<OcrLine>>,
    pub masks: Vec<ImageMask>,
    /// Places any mode would hide, masked now or not.
    pub hints: Vec<ImageHint>,
    pub texture: Option<egui::TextureHandle>,
    pub detecting: bool,
}

impl ImageItem {
    pub fn new(image: DynamicImage) -> ImageItem {
        ImageItem {
            image: image.to_rgba8(),
            lines: None,
            masks: Vec::new(),
            hints: Vec::new(),
            texture: None,
            detecting: false,
        }
    }

    /// Recompute automatic masks from the stored OCR lines.
    pub fn rescan(&mut self, engine: &Engine, profile: &Profile) {
        let Some(lines) = &self.lines else { return };
        let disabled: Vec<Rect> = self
            .masks
            .iter()
            .filter(|m| m.auto && !m.enabled)
            .map(|m| m.rect)
            .collect();
        self.masks.retain(|m| !m.auto);
        let opt = MapOptions::default();
        for d in detect_in_lines(&engine.scanner(profile), lines, opt) {
            self.masks.push(ImageMask {
                rect: d.rect,
                class: d.class,
                label: d.rule_name.to_string(),
                auto: true,
                // Keep masks the user switched off switched off.
                enabled: !disabled.contains(&d.rect),
            });
        }
    }

    /// Recompute the hints. They depend on the OCR lines and the rules, not
    /// on the current profile.
    pub fn refresh_hints(&mut self, engine: &Engine) {
        if let Some(lines) = &self.lines {
            self.hints = hints::image_hints(engine, lines, MapOptions::default());
        }
    }

    /// Hints that no mask covers. Masks the user switched off count as
    /// covering: they have an outline of their own.
    pub fn open_hints(&self) -> impl Iterator<Item = &ImageHint> {
        self.hints
            .iter()
            .filter(|h| hints::visible(h.rect, self.masks.iter().map(|m| m.rect)))
    }

    pub fn summary(&self) -> Summary {
        let masked = self.masks.iter().filter(|m| m.enabled).count();
        Summary::new(masked, self.open_hints().map(|h| &h.info))
    }
}

/// What detection finds in one still frame of a video. Only a guide for the
/// preview: writing the video analyses every frame again.
pub struct FrameScan {
    pub frame: u64,
    pub lines: Vec<OcrLine>,
    pub masks: Vec<Detection>,
    pub hints: Vec<ImageHint>,
}

impl FrameScan {
    pub fn new(frame: u64, lines: Vec<OcrLine>, engine: &Engine, profile: &Profile) -> FrameScan {
        let mut s = FrameScan {
            frame,
            lines,
            masks: Vec::new(),
            hints: Vec::new(),
        };
        s.rescan(engine, profile);
        s.refresh_hints(engine);
        s
    }

    pub fn rescan(&mut self, engine: &Engine, profile: &Profile) {
        let opt = MapOptions::default();
        self.masks = detect_in_lines(&engine.scanner(profile), &self.lines, opt);
    }

    pub fn refresh_hints(&mut self, engine: &Engine) {
        self.hints = hints::image_hints(engine, &self.lines, MapOptions::default());
    }
}

pub struct VideoItem {
    pub path: PathBuf,
    pub info: VideoInfo,
    pub frame: u64,
    pub preview: Option<(u64, RgbaImage)>,
    pub texture: Option<egui::TextureHandle>,
    pub manual: Vec<ManualMask>,
    /// Detections in the frame on display, once it has been read.
    pub scan: Option<FrameScan>,
    /// A frame is being read in the background.
    pub scanning: bool,
    /// When the frame on display was last changed.
    pub settled: std::time::Instant,
    pub report: Option<VideoReport>,
    /// Result of the last check-only run on this video.
    pub checked: Option<VideoReport>,
    pub output: Option<PathBuf>,
    pub error: Option<String>,
}

impl VideoItem {
    pub fn frame_count(&self) -> u64 {
        self.info.estimated_frames()
    }

    /// The scan of the frame on display.
    pub fn current_scan(&self) -> Option<&FrameScan> {
        self.scan.as_ref().filter(|s| s.frame == self.frame)
    }

    /// Rectangles masked in the frame on display.
    pub fn masked_rects(&self) -> Vec<Rect> {
        let manual = self
            .manual
            .iter()
            .filter(|m| m.start <= self.frame && self.frame <= m.end)
            .map(|m| m.rect);
        let auto = self.current_scan().into_iter().flat_map(|s| &s.masks);
        manual.chain(auto.map(|d| d.rect)).collect()
    }

    /// Hints of the frame on display that no mask covers.
    pub fn open_hints(&self) -> Vec<&ImageHint> {
        let masks = self.masked_rects();
        self.current_scan()
            .into_iter()
            .flat_map(|s| &s.hints)
            .filter(|h| hints::visible(h.rect, masks.iter().copied()))
            .collect()
    }

    pub fn summary(&self) -> Summary {
        let open = self.open_hints();
        Summary::new(self.masked_rects().len(), open.into_iter().map(|h| &h.info))
    }
}

pub enum Content {
    Text(TextItem),
    Image(ImageItem),
    Video(Box<VideoItem>),
}

pub struct Item {
    pub id: u64,
    pub name: String,
    pub source: Option<PathBuf>,
    pub content: Content,
}

impl Item {
    pub fn summary(&self) -> Summary {
        match &self.content {
            Content::Text(t) => t.summary.clone(),
            Content::Image(im) => im.summary(),
            Content::Video(v) => v.summary(),
        }
    }

    pub fn kind(&self) -> Kind {
        match self.content {
            Content::Text(_) => Kind::Text,
            Content::Image(_) => Kind::Image,
            Content::Video(_) => Kind::Video,
        }
    }

    pub fn default_output(&self, ext: &str) -> String {
        let stem = self
            .source
            .as_ref()
            .and_then(|p| p.file_stem())
            .and_then(|s| s.to_str())
            .unwrap_or(&self.name)
            .to_string();
        format!("{stem}.masked.{ext}")
    }
}
