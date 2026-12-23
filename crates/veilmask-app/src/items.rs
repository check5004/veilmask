//! The files the user is working on.

use image::{DynamicImage, RgbaImage};
use std::path::{Path, PathBuf};
use veilmask_core::ocr::{MapOptions, OcrLine, detect_text_in_lines};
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
    /// Automatic masks: box of the text without the margin, and the height
    /// of its line. `rect` is computed from these.
    pub text: Option<(Rect, u32)>,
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
    pub fn rescan(&mut self, engine: &Engine, profile: &Profile, map: MapOptions) {
        let Some(lines) = &self.lines else { return };
        let disabled: Vec<Option<(Rect, u32)>> = self
            .masks
            .iter()
            .filter(|m| m.auto && !m.enabled)
            .map(|m| m.text)
            .collect();
        self.masks.retain(|m| !m.auto);
        for t in detect_text_in_lines(&engine.scanner(profile), lines, map) {
            let d = t.detection;
            let text = Some((d.rect, t.line_h));
            self.masks.push(ImageMask {
                rect: map.pad(d.rect, t.line_h),
                text,
                class: d.class,
                label: d.rule_name.to_string(),
                auto: true,
                // Keep masks the user switched off switched off.
                enabled: !disabled.contains(&text),
            });
        }
    }

    /// Apply a new margin to the automatic masks. Nothing is scanned again,
    /// so masks the user removed or switched off stay that way.
    pub fn repad(&mut self, map: MapOptions) {
        for m in &mut self.masks {
            if let Some((rect, line_h)) = m.text {
                m.rect = map.pad(rect, line_h);
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn detected() -> (Engine, Profile, ImageItem) {
        let engine = Engine::builtin();
        let profile = Profile::all_classes();
        let mut im = ImageItem::new(DynamicImage::new_rgb8(400, 200));
        im.lines = Some(
            ["taro@example.com", "hanako@example.com"]
                .iter()
                .enumerate()
                .map(|(i, t)| OcrLine {
                    text: t.to_string(),
                    bbox: Rect::new(50, 50 + 80 * i as i32, 200, 20),
                    char_boxes: None,
                    confidence: 1.0,
                })
                .collect(),
        );
        im.rescan(&engine, &profile, MapOptions::default());
        assert!(im.masks.len() >= 2, "{:?}", im.masks);
        (engine, profile, im)
    }

    #[test]
    fn repad_changes_only_automatic_masks() {
        let (_, _, mut im) = detected();
        let manual = ImageMask {
            rect: Rect::new(1, 2, 30, 40),
            text: None,
            class: Class::Secret,
            label: "手動".into(),
            auto: false,
            enabled: true,
        };
        im.masks.push(manual.clone());
        im.repad(MapOptions::default().with_padding_percent(100));
        assert_eq!(im.masks[0].rect, im.masks[0].text.unwrap().0.pad(20));
        assert_eq!(*im.masks.last().unwrap(), manual);
        im.repad(MapOptions::default().with_padding_percent(0));
        assert_eq!(im.masks[0].rect, im.masks[0].text.unwrap().0);
    }

    #[test]
    fn switched_off_masks_survive_a_margin_change() {
        let (engine, profile, mut im) = detected();
        im.masks[0].enabled = false;
        let off = im.masks[0].text;
        let map = MapOptions::default().with_padding_percent(80);
        im.repad(map);
        assert!(!im.masks[0].enabled);
        // Also when the profile changes afterwards.
        im.rescan(&engine, &profile, map);
        assert!(im.masks.iter().all(|m| m.enabled == (m.text != off)));
    }
}
