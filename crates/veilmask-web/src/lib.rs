//! veilmask for the browser.
//!
//! Detection, masking, the video pipeline and the live masker are the same
//! code as in the desktop app. This crate gives them an interface JavaScript
//! can call, from a worker (`site/app/js/engine-worker.js`). Structures cross
//! it as JSON, pixels as RGBA bytes.

mod host;

use host::{OrtWeb, WebMedia, to_rgb, to_rgba};
use image::{DynamicImage, RgbaImage};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use veilmask_core::hints::{self, HintInfo};
use veilmask_core::imaging::{self, MaskOp};
use veilmask_core::ocr::{MapOptions, OcrLine, TextLocator, detect_text_in_lines};
use veilmask_core::{
    AlwaysMask, Class, Engine, ImageStyle, Profile, Rect, Scanner, TextMasker, UserConfig,
};
use veilmask_live::{FixedMask, LiveMasker, MaskerOptions, Pass};
use veilmask_ppocr::{Options, PpOcr};
use veilmask_video::ffmpeg::VideoInfo;
use veilmask_video::{ManualMask, Stage, VideoJob, VideoOptions};
use wasm_bindgen::prelude::*;

type Result<T, E = JsError> = std::result::Result<T, E>;

fn parse<'a, T: Deserialize<'a>>(json: &'a str) -> Result<T> {
    Ok(serde_json::from_str(json)?)
}

fn json(value: &impl Serialize) -> Result<String> {
    Ok(serde_json::to_string(value)?)
}

fn map_options(padding: u32) -> MapOptions {
    MapOptions::default().with_padding_percent(padding)
}

/// An image, or a frame of a video, the page is working on.
#[derive(Default)]
struct Picture {
    /// Empty for frames: only their text is needed.
    image: Option<RgbaImage>,
    /// Kept so that other settings can be tried without reading again.
    lines: Vec<OcrLine>,
}

#[wasm_bindgen]
pub struct Veilmask {
    engine: Engine,
    ocr: PpOcr<OrtWeb>,
    pictures: HashMap<u32, Picture>,
    live: Option<LiveMasker>,
}

#[derive(Serialize)]
struct ClassInfo {
    id: Class,
    name: &'static str,
    color: [u8; 4],
}

#[derive(Serialize)]
struct RuleInfo<'a> {
    id: &'a str,
    name: &'a str,
    class: Class,
    default_enabled: bool,
}

#[derive(Serialize)]
struct Catalog<'a> {
    version: &'static str,
    classes: Vec<ClassInfo>,
    profiles: &'a [Profile],
    rules: Vec<RuleInfo<'a>>,
}

/// Why a place is masked, or which modes would mask it.
#[derive(Serialize)]
struct Info {
    class: Class,
    label: Arc<str>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    rules: BTreeSet<Arc<str>>,
    /// Indices into the profiles of the catalogue.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    modes: BTreeSet<usize>,
}

impl Info {
    fn new(class: Class, label: Arc<str>) -> Info {
        Info {
            class,
            label,
            rules: BTreeSet::new(),
            modes: BTreeSet::new(),
        }
    }
}

impl From<HintInfo> for Info {
    fn from(h: HintInfo) -> Info {
        Info {
            class: h.class,
            label: h.label,
            rules: h.rules,
            modes: h.modes,
        }
    }
}

/// A part of a text, in UTF-16 units as JavaScript counts them.
#[derive(Serialize)]
struct Span {
    start: usize,
    end: usize,
    #[serde(flatten)]
    info: Info,
}

#[derive(Serialize)]
struct MaskedText {
    masked: String,
    findings: Vec<Span>,
    hints: Vec<Span>,
}

#[derive(Serialize)]
struct Place {
    /// With the margin.
    rect: Rect,
    /// The text itself, and the height of its line.
    text: Rect,
    line_h: u32,
    #[serde(flatten)]
    info: Info,
}

#[derive(Serialize)]
struct Places {
    masks: Vec<Place>,
    hints: Vec<Place>,
    /// All text.
    lines: Vec<Rect>,
}

#[derive(Deserialize)]
struct Op {
    rect: Rect,
    class: Class,
    style: ImageStyle,
}

#[derive(Deserialize)]
struct VideoRequest {
    width: u32,
    height: u32,
    fps: f64,
    frames: u64,
    has_audio: bool,
    padding: u32,
    manual: Vec<Manual>,
    auto_detect: bool,
    analyze_every: u32,
    full_ocr: bool,
    verify: bool,
    keep_audio: bool,
    temporal_pad: u32,
    check_only: bool,
}

/// [`ManualMask`], with an open end that JSON can hold.
#[derive(Deserialize)]
struct Manual {
    rect: Rect,
    class: Class,
    start: u64,
    end: Option<u64>,
    track: bool,
}

#[derive(Deserialize)]
struct Fixed {
    rect: Rect,
    /// Size of the frame it was drawn on.
    frame: (u32, u32),
}

/// A frame that is safe to show.
#[wasm_bindgen]
pub struct LiveFrame {
    rgba: Vec<u8>,
    #[wasm_bindgen(readonly)]
    pub masks: u32,
    pass: Pass,
}

#[wasm_bindgen]
impl LiveFrame {
    pub fn rgba(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.rgba)
    }

    #[wasm_bindgen(getter)]
    pub fn pass(&self) -> String {
        format!("{:?}", self.pass)
    }
}

#[wasm_bindgen]
impl Veilmask {
    /// `dict` is the text of `ppocrv5_dict.txt`.
    #[wasm_bindgen(constructor)]
    pub fn new(dict: &str) -> Veilmask {
        Veilmask {
            engine: Engine::builtin(),
            ocr: PpOcr::new(OrtWeb, dict, Options::default()),
            pictures: HashMap::new(),
            live: None,
        }
    }

    /// Use the user's rules (TOML, as in `config.toml`) and words that are
    /// always hidden. Nothing changes if the rules are wrong.
    pub fn configure(&mut self, config: &str, always_mask: &str) -> Result<String> {
        let config: UserConfig = toml::from_str(config)?;
        let mut engine = Engine::with_config(&config)?;
        engine.set_always_mask(&AlwaysMask::parse(always_mask));
        self.engine = engine;
        self.catalog()
    }

    /// Classes, profiles and rules as JSON.
    pub fn catalog(&self) -> Result<String> {
        json(&Catalog {
            version: env!("CARGO_PKG_VERSION"),
            classes: Class::ALL
                .into_iter()
                .map(|c| ClassInfo {
                    id: c,
                    name: c.label_ja(),
                    color: c.outline_color(),
                })
                .collect(),
            profiles: &self.engine.profiles,
            rules: self
                .engine
                .rules
                .iter()
                .map(|r| RuleInfo {
                    id: &r.id,
                    name: &r.name,
                    class: r.class,
                    default_enabled: r.default_enabled,
                })
                .collect(),
        })
    }

    fn scanner(&self, profile: &Profile) -> Scanner {
        self.engine.scanner(profile)
    }

    /// The profile with a class and its rules turned on, or nothing if they
    /// were on already (see [`hints::enable`]).
    pub fn enable(&self, profile: &str, class: &str, rules: &str) -> Result<Option<String>> {
        let mut profile: Profile = parse(profile)?;
        let class: Class = parse(class)?;
        let rules: BTreeSet<Arc<str>> = parse::<Vec<String>>(rules)?
            .into_iter()
            .map(Arc::from)
            .collect();
        hints::enable(&mut profile, &self.engine, class, &rules)
            .then(|| json(&profile))
            .transpose()
    }

    pub fn scan_text(&self, profile: &str, text: &str) -> Result<String> {
        let profile: Profile = parse(profile)?;
        let findings = self.scanner(&profile).scan(text);
        let masked = TextMasker::new(profile.text_style).mask(text, &findings);
        let hints = hints::text_hints(&self.engine, &profile, text, &findings);
        let units = Utf16::new(text);
        json(&MaskedText {
            masked,
            findings: findings
                .into_iter()
                .map(|f| Span {
                    start: units.at(f.start),
                    end: units.at(f.end),
                    info: Info::new(f.class, f.rule_name),
                })
                .collect(),
            hints: hints
                .into_iter()
                .map(|h| Span {
                    start: units.at(h.start),
                    end: units.at(h.end),
                    info: h.info.into(),
                })
                .collect(),
        })
    }

    /// Decode an image file. Returns `[width, height]`.
    pub fn open_image(&mut self, id: u32, file: &[u8]) -> Result<Vec<u32>> {
        let image = imaging::load_oriented_bytes(file)?.to_rgba8();
        let size = vec![image.width(), image.height()];
        self.pictures.insert(id, Picture::of(image));
        Ok(size)
    }

    /// An image the browser has decoded.
    pub fn open_pixels(&mut self, id: u32, rgba: Vec<u8>, w: u32, h: u32) -> Result<()> {
        let image = RgbaImage::from_raw(w, h, rgba).ok_or(JsError::new("wrong size"))?;
        self.pictures.insert(id, Picture::of(image));
        Ok(())
    }

    pub fn close_image(&mut self, id: u32) {
        self.pictures.remove(&id);
    }

    /// The boxes of text with a margin. `texts` is a list of pairs: the box
    /// of the text, and the height of its line.
    pub fn repad(&self, texts: &str, padding: u32) -> Result<String> {
        let map = map_options(padding);
        let texts: Vec<(Rect, u32)> = parse(texts)?;
        let padded: Vec<Rect> = texts.into_iter().map(|(r, h)| map.pad(r, h)).collect();
        json(&padded)
    }

    fn picture(&self, id: u32) -> Result<&Picture> {
        self.pictures.get(&id).ok_or(JsError::new("no such image"))
    }

    fn image(&self, id: u32) -> Result<&RgbaImage> {
        let image = self.picture(id)?.image.as_ref();
        image.ok_or(JsError::new("no such image"))
    }

    /// Read the text in a picture. Returns the lines as JSON, for
    /// [`Veilmask::set_lines`] of any other engine.
    pub fn read_text(&self, rgba: &[u8], w: u32, h: u32) -> Result<String> {
        if rgba.len() != w as usize * h as usize * 4 {
            return Err(JsError::new("wrong size"));
        }
        json(&self.ocr.locate(&to_rgb(rgba, w, h))?)
    }

    /// The text of an image, or of a video frame that is not open here.
    pub fn set_lines(&mut self, id: u32, lines: &str) -> Result<()> {
        self.pictures.entry(id).or_default().lines = parse(lines)?;
        Ok(())
    }

    /// What `profile` masks in an image, and what the other profiles would.
    pub fn places(&self, id: u32, profile: &str, padding: u32) -> Result<String> {
        let profile: Profile = parse(profile)?;
        let map = map_options(padding);
        let lines = &self.picture(id)?.lines;
        let masks = detect_text_in_lines(&self.scanner(&profile), lines, map)
            .into_iter()
            .map(|t| Place {
                rect: map.pad(t.detection.rect, t.line_h),
                text: t.detection.rect,
                line_h: t.line_h,
                info: Info::new(t.detection.class, t.detection.rule_name),
            })
            .collect();
        let hints = hints::image_hints(&self.engine, lines, map)
            .into_iter()
            .map(|h| Place {
                rect: h.rect,
                text: h.text.0,
                line_h: h.text.1,
                info: h.info.into(),
            })
            .collect();
        let lines = lines.iter().map(|l| l.bbox).collect();
        json(&Places {
            masks,
            hints,
            lines,
        })
    }

    fn painted(&self, id: u32, ops: &str) -> Result<RgbaImage> {
        let ops: Vec<MaskOp> = parse::<Vec<Op>>(ops)?
            .into_iter()
            .map(|o| MaskOp {
                rect: o.rect,
                class: o.class,
                style: o.style,
            })
            .collect();
        let mut image = self.image(id)?.clone();
        if !ops.is_empty() {
            imaging::apply_masks_rgba(&mut image, &ops);
        }
        Ok(image)
    }

    /// The image with masks, as RGBA.
    pub fn paint(&self, id: u32, ops: &str) -> Result<Vec<u8>> {
        Ok(self.painted(id, ops)?.into_raw())
    }

    /// The image with masks, as a file without metadata.
    pub fn export_image(&self, id: u32, ops: &str, ext: &str) -> Result<Vec<u8>> {
        let image = DynamicImage::ImageRgba8(self.painted(id, ops)?);
        Ok(imaging::encode_clean(&image, ext)?)
    }

    /// Mask the video the media worker has opened. Blocks until it is done
    /// and returns the report.
    pub fn run_video(&self, profile: &str, request: &str) -> Result<String> {
        let profile: Profile = parse(profile)?;
        let r: VideoRequest = parse(request)?;
        let mut options = VideoOptions {
            temporal_pad: r.temporal_pad,
            keep_audio: r.keep_audio,
            auto_detect: r.auto_detect,
            verify: r.verify,
            analyze_every: r.analyze_every,
            verify_output_file: r.full_ocr,
            verify_step: if r.full_ocr { 1 } else { 4 },
            check_only: r.check_only,
            ..Default::default()
        };
        options.analyzer.full_ocr_on_change = r.full_ocr;
        options.analyzer.map = map_options(r.padding);
        let media = WebMedia {
            info: VideoInfo {
                width: r.width,
                height: r.height,
                fps: r.fps,
                // Rounded up to whole frames where it is used.
                duration_secs: (r.frames as f64 - 0.5) / r.fps,
                has_audio: r.has_audio,
            },
        };
        let job = VideoJob {
            scanner: self.scanner(&profile),
            profile: &profile,
            locator: Some(&self.ocr),
            verify_locator: None,
            manual: r.manual.into_iter().map(ManualMask::from).collect(),
            options,
        };
        let report = veilmask_video::process(&job, &media, &mut |p| {
            let (stage, round) = match p.stage {
                Stage::Analyze => ("analyze", 0),
                Stage::Render(r) => ("render", r),
                Stage::Verify(r) => ("verify", r),
            };
            host::progress(stage, round, p.frame as f64, p.total as f64)
        })?;
        json(&report)
    }

    /// Start masking a live picture, or go on with other settings.
    pub fn live_rules(&mut self, profile: &str, padding: u32) -> Result<()> {
        let profile: Profile = parse(profile)?;
        let scanner = self.scanner(&profile);
        let map = map_options(padding);
        match &mut self.live {
            Some(l) => l.set_rules(scanner, profile, map),
            None => {
                let opt = MaskerOptions {
                    map,
                    ..Default::default()
                };
                self.live = Some(LiveMasker::new(scanner, profile, opt));
            }
        }
        Ok(())
    }

    /// Return a frame next time even if nothing changed.
    pub fn live_redraw(&mut self) {
        if let Some(l) = &mut self.live {
            l.redraw();
        }
    }

    pub fn live_stop(&mut self) {
        self.live = None;
    }

    /// Mask the current picture. `fixed` are areas that are always covered.
    /// Nothing is returned while the last frame is still right.
    pub fn live_frame(
        &mut self,
        rgba: &[u8],
        w: u32,
        h: u32,
        fixed: &str,
    ) -> Result<Option<LiveFrame>> {
        if rgba.len() != w as usize * h as usize * 4 {
            return Err(JsError::new("wrong size"));
        }
        let fixed: Vec<Rect> = parse::<Vec<Fixed>>(fixed)?
            .into_iter()
            .map(|f| {
                FixedMask {
                    rect: f.rect,
                    frame: f.frame,
                }
                .on(w, h)
            })
            .collect();
        let live = self.live.as_mut().ok_or(JsError::new("not started"))?;
        let out = live.process(&self.ocr, to_rgb(rgba, w, h), &fixed);
        Ok(out.map(|m| {
            let mut rgba = Vec::new();
            to_rgba(&m.image, &mut rgba);
            LiveFrame {
                rgba,
                masks: (m.detections.len() + fixed.len()) as u32,
                pass: m.pass,
            }
        }))
    }
}

impl Picture {
    fn of(image: RgbaImage) -> Picture {
        Picture {
            image: Some(image),
            lines: Vec::new(),
        }
    }
}

impl From<Manual> for ManualMask {
    fn from(m: Manual) -> ManualMask {
        ManualMask {
            rect: m.rect,
            class: m.class,
            start: m.start,
            end: m.end.unwrap_or(u64::MAX),
            track: m.track,
        }
    }
}

/// Converts byte offsets into a text to UTF-16 offsets.
struct Utf16 {
    /// `None` for ASCII, where both are the same.
    units: Option<Vec<u32>>,
}

impl Utf16 {
    fn new(text: &str) -> Utf16 {
        let units = (!text.is_ascii()).then(|| {
            let mut units = vec![0; text.len() + 1];
            let mut n = 0;
            for (i, c) in text.char_indices() {
                units[i] = n;
                n += c.len_utf16() as u32;
            }
            units[text.len()] = n;
            units
        });
        Utf16 { units }
    }

    /// `byte` must be the start of a character or the end of the text.
    fn at(&self, byte: usize) -> usize {
        self.units.as_ref().map_or(byte, |u| u[byte] as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_are_utf16() {
        let text = "a山🙂b";
        let u = Utf16::new(text);
        let at: Vec<usize> = text
            .char_indices()
            .map(|(i, _)| i)
            .chain([text.len()])
            .map(|i| u.at(i))
            .collect();
        assert_eq!(at, [0, 1, 2, 4, 5]);
        assert_eq!(Utf16::new("abc").at(2), 2);
    }

    #[test]
    fn text_is_masked_like_in_the_app() {
        let v = Veilmask::new("");
        let profile = json(v.engine.profile("customer_delivery").unwrap())
            .ok()
            .unwrap();
        let text = "担当 🙂 taro@example.com まで";
        let out = v.scan_text(&profile, text).ok().unwrap();
        let out: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(out["masked"], "担当 🙂 [PERSONAL:email] まで");
        assert_eq!(out["findings"][0]["start"], 6);
        assert_eq!(out["findings"][0]["end"], 22);
    }

    #[test]
    fn channels_are_added_and_removed() {
        let rgba = [1, 2, 3, 9, 4, 5, 6, 9];
        let rgb = to_rgb(&rgba, 2, 1);
        assert_eq!(rgb.as_raw(), &[1, 2, 3, 4, 5, 6]);
        let mut back = Vec::new();
        to_rgba(&rgb, &mut back);
        assert_eq!(back, [1, 2, 3, 255, 4, 5, 6, 255]);
    }
}
