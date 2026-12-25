//! Local OCR for veilmask, using PaddleOCR PP-OCRv5 mobile models
//! (Apache-2.0) through the `oar-ocr` crate and ONNX Runtime.
//!
//! Models are never downloaded at run time. They are looked up in:
//! 1. `$VEILMASK_MODELS`
//! 2. `<executable dir>/models`
//! 3. `<executable dir>/../Resources/models` (macOS app bundle)
//! 4. `<data dir>/veilmask/models`

use oar_ocr::domain::tasks::{TextDetectionConfig, TextRecognitionConfig};
use oar_ocr::oarocr::{OAROCR, OAROCRBuilder};
use oar_ocr::processors::LimitType;
use std::path::{Path, PathBuf};
use veilmask_core::Rect;
use veilmask_core::glyphs::fit_char_boxes;
use veilmask_core::ocr::{OcrError, OcrLine, TextLocator};

pub const DET_MODEL: &str = "pp-ocrv5_mobile_det.onnx";
pub const REC_MODEL: &str = "pp-ocrv5_mobile_rec.onnx";
pub const DICT: &str = "ppocrv5_dict.txt";

/// Candidate model directories, in search order.
pub fn model_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(p) = std::env::var("VEILMASK_MODELS") {
        v.push(PathBuf::from(p));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        v.push(dir.join("models"));
        v.push(dir.join("../Resources/models"));
    }
    if let Some(d) = dirs::data_dir() {
        v.push(d.join("veilmask").join("models"));
    }
    v
}

/// First directory that contains all model files.
pub fn find_models() -> Option<PathBuf> {
    model_dirs().into_iter().find(|d| has_models(d))
}

pub fn has_models(dir: &Path) -> bool {
    [DET_MODEL, REC_MODEL, DICT]
        .iter()
        .all(|f| dir.join(f).is_file())
}

#[derive(Debug, Clone)]
pub struct OcrOptions {
    /// Longest image side used for text detection. Screens have small text,
    /// so the default keeps full HD frames at full resolution.
    pub max_side: u32,
    /// ONNX Runtime intra-op threads (None = library default).
    pub threads: Option<usize>,
    /// Use the GPU (DirectML on Windows, Core ML on macOS) when available.
    /// Falls back to the CPU if the GPU session cannot be created.
    pub gpu: bool,
}

impl Default for OcrOptions {
    fn default() -> Self {
        OcrOptions {
            max_side: 2560,
            threads: None,
            gpu: std::env::var_os("VEILMASK_NO_GPU").is_none(),
        }
    }
}

pub struct PaddleOcr {
    inner: OAROCR,
    dir: PathBuf,
    backend: &'static str,
}

/// The GPU execution provider compiled into this build, if any.
fn gpu_provider() -> Option<(oar_ocr::core::config::OrtExecutionProvider, &'static str)> {
    #[cfg(windows)]
    {
        return Some((
            oar_ocr::core::config::OrtExecutionProvider::DirectML { device_id: Some(0) },
            "GPU (DirectML)",
        ));
    }
    #[cfg(target_os = "macos")]
    {
        return Some((
            oar_ocr::core::config::OrtExecutionProvider::CoreML {
                ane_only: None,
                subgraphs: Some(true),
            },
            "GPU (Core ML)",
        ));
    }
    #[allow(unreachable_code)]
    None
}

impl PaddleOcr {
    pub fn load(dir: &Path, opt: &OcrOptions) -> Result<PaddleOcr, OcrError> {
        if !has_models(dir) {
            return Err(OcrError::ModelMissing(dir.display().to_string()));
        }
        // Tuned for recall: masking a little too much is fine, missing text
        // is not.
        let det = TextDetectionConfig {
            score_threshold: 0.25,
            box_threshold: 0.45,
            unclip_ratio: 1.8,
            max_candidates: 3000,
            limit_side_len: Some(opt.max_side),
            limit_type: Some(LimitType::Max),
            max_side_len: Some(opt.max_side.max(4000)),
        };
        let rec = TextRecognitionConfig {
            score_threshold: 0.0,
        };
        let build = |providers: Option<Vec<oar_ocr::core::config::OrtExecutionProvider>>| {
            let mut b =
                OAROCRBuilder::new(dir.join(DET_MODEL), dir.join(REC_MODEL), dir.join(DICT))
                    .text_detection_config(det.clone())
                    .text_recognition_config(rec.clone())
                    .return_word_box(true);
            let mut cfg = oar_ocr::core::config::OrtSessionConfig::default();
            let mut custom = false;
            if let Some(t) = opt.threads {
                cfg = cfg.with_intra_threads(t);
                custom = true;
            }
            if let Some(p) = providers {
                cfg = cfg.with_execution_providers(p);
                custom = true;
            }
            if custom {
                b = b.ort_session(cfg);
            }
            b.build().map_err(|e| OcrError::Engine(e.to_string()))
        };
        if opt.gpu
            && let Some((ep, name)) = gpu_provider()
        {
            match build(Some(vec![
                ep,
                oar_ocr::core::config::OrtExecutionProvider::CPU,
            ])) {
                Ok(inner) => {
                    return Ok(PaddleOcr {
                        inner,
                        dir: dir.to_owned(),
                        backend: name,
                    });
                }
                Err(e) => log::warn!("GPU OCR unavailable, using the CPU: {e}"),
            }
        }
        Ok(PaddleOcr {
            inner: build(None)?,
            dir: dir.to_owned(),
            backend: "CPU",
        })
    }

    /// Load from the first model directory that has the files.
    pub fn load_default(opt: &OcrOptions) -> Result<PaddleOcr, OcrError> {
        let dir = find_models().ok_or_else(|| {
            OcrError::ModelMissing(
                model_dirs()
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
            )
        })?;
        PaddleOcr::load(&dir, opt)
    }
}

fn bbox_rect(b: &oar_ocr::processors::BoundingBox) -> Rect {
    Rect::from_corners(b.x_min(), b.y_min(), b.x_max(), b.y_max())
}

impl TextLocator for PaddleOcr {
    fn locate(&self, image: &image::RgbImage) -> Result<Vec<OcrLine>, OcrError> {
        let mut results = self
            .inner
            .predict(vec![image.clone()])
            .map_err(|e| OcrError::Engine(e.to_string()))?;
        let Some(page) = results.pop() else {
            return Ok(Vec::new());
        };
        let mut lines = Vec::with_capacity(page.text_regions.len());
        for region in &page.text_regions {
            let bbox = bbox_rect(&region.bounding_box);
            // Text that was detected but not recognised is still kept with
            // empty text: callers in strict mode may mask it anyway.
            let text = region.text.as_deref().unwrap_or("").to_string();
            let char_boxes = region
                .word_boxes
                .as_ref()
                .map(|v| v.iter().map(bbox_rect).collect::<Vec<_>>());
            let mut line = OcrLine {
                text,
                bbox,
                char_boxes,
                confidence: region.confidence.unwrap_or(0.0),
            };
            fit_char_boxes(image, &mut line);
            lines.push(line);
        }
        Ok(lines)
    }

    fn name(&self) -> String {
        format!(
            "PaddleOCR PP-OCRv5 mobile, {} ({})",
            self.backend,
            self.dir.display()
        )
    }
}
