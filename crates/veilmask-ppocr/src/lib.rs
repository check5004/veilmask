//! PP-OCRv5 text detection and recognition without ONNX Runtime.
//!
//! The desktop app runs the models through the `oar-ocr` crate, which links
//! ONNX Runtime and cannot be built for the browser. This crate does the same
//! work around the models (resizing, box extraction, cropping, CTC decoding)
//! in portable Rust and leaves running them to a [`Runtime`], which in the
//! browser is onnxruntime-web. `tests/parity.rs` checks that both read the
//! same text at the same places.
//!
//! The algorithms follow `oar-ocr` 0.11 (Apache-2.0,
//! <https://github.com/greatv/oar-ocr>), which follows PaddleOCR
//! (Apache-2.0).

mod crop;
mod det;
mod rec;
mod resize;

use image::RgbImage;
use veilmask_core::glyphs::fit_char_boxes;
use veilmask_core::ocr::{OcrError, OcrLine, TextLocator};

/// Most likely class and its probability for every time step of a batch of
/// lines, `n * steps` values each.
#[derive(Debug, Clone, Default)]
pub struct Decoded {
    pub steps: usize,
    pub ids: Vec<u32>,
    pub conf: Vec<f32>,
}

/// Pictures of `n` lines, `n x 3 x 48 x w`.
#[derive(Debug, Clone)]
pub struct Batch {
    pub input: Vec<f32>,
    pub n: usize,
    pub w: usize,
}

/// Runs the two models.
pub trait Runtime {
    /// Text probability of every pixel (`w * h`) for a `1 x 3 x h x w` input.
    fn detect(&self, input: &[f32], w: usize, h: usize) -> Result<Vec<f32>, String>;
    /// Read lines. The batches, and the lines in them, can be worked on at
    /// the same time.
    fn recognize(&self, batches: &[Batch]) -> Result<Vec<Decoded>, String>;
    fn name(&self) -> String;
}

#[derive(Debug, Clone)]
pub struct Options {
    /// Longest image side used for text detection.
    pub max_side: u32,
}

impl Default for Options {
    /// The value the desktop app uses (`veilmask_ocr::OcrOptions`).
    fn default() -> Self {
        Options { max_side: 2560 }
    }
}

pub struct PpOcr<R> {
    runtime: R,
    dict: Vec<char>,
    opt: Options,
}

impl<R: Runtime> PpOcr<R> {
    /// `dict` is the text of `ppocrv5_dict.txt`: one character per line.
    pub fn new(runtime: R, dict: &str, opt: Options) -> PpOcr<R> {
        PpOcr {
            runtime,
            dict: rec::characters(dict),
            opt,
        }
    }

    pub fn runtime(&self) -> &R {
        &self.runtime
    }

    fn read(&self, image: &RgbImage) -> Result<Vec<OcrLine>, String> {
        let (w, h) = image.dimensions();
        if w == 0 || h == 0 {
            return Ok(Vec::new());
        }
        let input = det::prepare(image, self.opt.max_side);
        let map = self.runtime.detect(&input.data, input.w, input.h)?;
        if map.len() != input.w * input.h {
            return Err(format!("text map has {} values", map.len()));
        }
        let mut quads = det::boxes(&map, input.w, input.h, w, h);
        det::sort_reading_order(&mut quads);
        rec::read_lines(&self.runtime, &self.dict, image, &quads)
    }
}

impl<R: Runtime + Send + Sync> TextLocator for PpOcr<R> {
    fn locate(&self, image: &RgbImage) -> Result<Vec<OcrLine>, OcrError> {
        let mut lines = self.read(image).map_err(OcrError::Engine)?;
        for line in &mut lines {
            fit_char_boxes(image, line);
        }
        Ok(lines)
    }

    fn name(&self) -> String {
        format!("PaddleOCR PP-OCRv5 mobile, {}", self.runtime.name())
    }
}
