//! The files the user is working on.

use crate::hints::{self, ImageHint, Summary, TextHint};
use image::{DynamicImage, RgbaImage};
use std::path::{Path, PathBuf};
use veilmask_core::imaging::MaskOp;
use veilmask_core::ocr::{MapOptions, OcrLine, detect_in_lines, detect_text_in_lines};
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
    /// Masks on detected text: its box without the margin, and the height
    /// of its line. `rect` is computed from these.
    pub text: Option<(Rect, u32)>,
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
            text: Some(h.text),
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
    /// What the editor shows, and the masks painted into it: `None` for the
    /// original.
    pub texture: Option<(Option<Vec<MaskOp>>, egui::TextureHandle)>,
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
        hints::repad(&mut self.hints, map);
    }

    /// Recompute the hints. They depend on the OCR lines and the rules, not
    /// on the current profile.
    pub fn refresh_hints(&mut self, engine: &Engine, map: MapOptions) {
        if let Some(lines) = &self.lines {
            self.hints = hints::image_hints(engine, lines, map);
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
    pub fn new(
        frame: u64,
        lines: Vec<OcrLine>,
        engine: &Engine,
        profile: &Profile,
        map: MapOptions,
    ) -> FrameScan {
        let mut s = FrameScan {
            frame,
            lines,
            masks: Vec::new(),
            hints: Vec::new(),
        };
        s.rescan(engine, profile, map);
        s.refresh_hints(engine, map);
        s
    }

    pub fn rescan(&mut self, engine: &Engine, profile: &Profile, map: MapOptions) {
        self.masks = detect_in_lines(&engine.scanner(profile), &self.lines, map);
    }

    pub fn refresh_hints(&mut self, engine: &Engine, map: MapOptions) {
        self.hints = hints::image_hints(engine, &self.lines, map);
    }
}

pub struct VideoItem {
    pub path: PathBuf,
    pub info: VideoInfo,
    pub frame: u64,
    pub preview: Option<(u64, RgbaImage)>,
    /// Holds `preview`.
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
