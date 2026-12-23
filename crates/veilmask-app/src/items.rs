//! The files the user is working on.

use image::{DynamicImage, RgbaImage};
use std::path::{Path, PathBuf};
use veilmask_core::ocr::{MapOptions, OcrLine, detect_in_lines};
use veilmask_core::{Class, Engine, Finding, Profile, Rect, TextMasker};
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

pub struct TextItem {
    pub original: String,
    pub masked: String,
    pub findings: Vec<Finding>,
}

impl TextItem {
    pub fn new(original: String) -> TextItem {
        TextItem {
            original,
            masked: String::new(),
            findings: Vec::new(),
        }
    }

    pub fn refresh(&mut self, engine: &Engine, profile: &Profile) {
        let scanner = engine.scanner(profile);
        self.findings = scanner.scan(&self.original);
        self.masked = TextMasker::new(profile.text_style).mask(&self.original, &self.findings);
    }
}

pub struct ImageItem {
    pub image: RgbaImage,
    /// OCR lines, kept so that profile changes re-scan without OCR.
    pub lines: Option<Vec<OcrLine>>,
    pub masks: Vec<ImageMask>,
    pub texture: Option<egui::TextureHandle>,
    pub detecting: bool,
}

impl ImageItem {
    pub fn new(image: DynamicImage) -> ImageItem {
        ImageItem {
            image: image.to_rgba8(),
            lines: None,
            masks: Vec::new(),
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
        for d in detect_in_lines(&engine.scanner(profile), lines, MapOptions::default()) {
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
}

pub struct VideoItem {
    pub path: PathBuf,
    pub info: VideoInfo,
    pub frame: u64,
    pub preview: Option<(u64, RgbaImage)>,
    pub texture: Option<egui::TextureHandle>,
    pub manual: Vec<ManualMask>,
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
