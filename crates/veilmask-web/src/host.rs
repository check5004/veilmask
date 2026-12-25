//! What the page provides: the OCR models (onnxruntime-web) and the video
//! files (WebCodecs).
//!
//! Both only have asynchronous interfaces and run in workers of their own.
//! The functions here block until the other worker has answered; see
//! `site/app/js/sync.js`. They are properties of the global `veilmaskHost`.

use image::RgbImage;
use serde::Deserialize;
use std::borrow::Cow;
use veilmask_ppocr::{Batch, Decoded, Runtime};
use veilmask_video::ffmpeg::VideoInfo;
use veilmask_video::pipeline::VideoError;
use veilmask_video::{FrameRead, FrameWrite, Media};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = veilmaskHost, catch)]
    fn detect(input: &[f32], w: u32, h: u32, out: &mut [f32]) -> Result<(), JsValue>;
    /// `inputs` holds one batch after the other. `shapes` has four numbers
    /// for each: lines, width, room in `ids` and `conf`, and the number of
    /// time steps, which is filled in.
    #[wasm_bindgen(js_namespace = veilmaskHost, catch)]
    fn recognize(
        inputs: &[f32],
        shapes: &mut [u32],
        ids: &mut [u32],
        conf: &mut [f32],
    ) -> Result<(), JsValue>;

    /// Start reading the input or the output from its first frame. Returns
    /// the size of its frames as JSON.
    #[wasm_bindgen(js_namespace = veilmaskHost, catch, js_name = openReader)]
    fn open_reader(output: bool) -> Result<String, JsValue>;
    /// False at the end of the video.
    #[wasm_bindgen(js_namespace = veilmaskHost, catch, js_name = readFrame)]
    fn read_frame(rgba: &mut [u8]) -> Result<bool, JsValue>;
    /// Start the output again. Returns the name of the encoder.
    #[wasm_bindgen(js_namespace = veilmaskHost, catch, js_name = openWriter)]
    fn open_writer(keep_audio: bool) -> Result<(), JsValue>;
    #[wasm_bindgen(js_namespace = veilmaskHost, catch, js_name = writeFrame)]
    fn write_frame(rgba: &[u8]) -> Result<(), JsValue>;
    #[wasm_bindgen(js_namespace = veilmaskHost, catch, js_name = closeWriter)]
    fn close_writer() -> Result<(), JsValue>;
    #[wasm_bindgen(js_namespace = veilmaskHost, catch, js_name = encoderName)]
    fn encoder_name() -> Result<String, JsValue>;

    /// False to cancel the job.
    #[wasm_bindgen(js_namespace = veilmaskHost)]
    pub fn progress(stage: &str, round: u32, frame: f64, total: f64) -> bool;
}

fn text(e: JsValue) -> String {
    e.as_string().unwrap_or_else(|| format!("{e:?}"))
}

/// The recognition model halves the width three times.
const WIDTH_PER_STEP: usize = 8;

pub struct OrtWeb;

impl Runtime for OrtWeb {
    fn detect(&self, input: &[f32], w: usize, h: usize) -> Result<Vec<f32>, String> {
        let mut out = vec![0.0; w * h];
        detect(input, w as u32, h as u32, &mut out).map_err(text)?;
        Ok(out)
    }

    fn recognize(&self, batches: &[Batch]) -> Result<Vec<Decoded>, String> {
        let inputs = match batches {
            [one] => Cow::Borrowed(&one.input),
            _ => Cow::Owned(batches.iter().flat_map(|b| &b.input).copied().collect()),
        };
        let room = |b: &Batch| b.n * (b.w / WIDTH_PER_STEP + 2);
        let mut shapes: Vec<u32> = batches
            .iter()
            .flat_map(|b| [b.n as u32, b.w as u32, room(b) as u32, 0])
            .collect();
        let most = batches.iter().map(room).sum();
        let (mut ids, mut conf) = (vec![0; most], vec![0.0; most]);
        recognize(&inputs, &mut shapes, &mut ids, &mut conf).map_err(text)?;
        let mut at = 0;
        let mut out = Vec::with_capacity(batches.len());
        for (b, shape) in batches.iter().zip(shapes.as_chunks::<4>().0) {
            let steps = shape[3] as usize;
            let used = at..at + b.n * steps;
            if used.end > at + room(b) {
                return Err(format!("{steps} steps for a width of {}", b.w));
            }
            out.push(Decoded {
                steps,
                ids: ids[used.clone()].to_vec(),
                conf: conf[used].to_vec(),
            });
            at += room(b);
        }
        Ok(out)
    }

    fn name(&self) -> String {
        "onnxruntime-web".into()
    }
}

/// The video the media worker has opened.
pub struct WebMedia {
    pub info: VideoInfo,
}

fn media_error(e: JsValue) -> VideoError {
    VideoError::Media(text(e))
}

#[derive(Deserialize)]
struct Size {
    width: u32,
    height: u32,
}

struct Reader {
    size: Size,
    rgba: Vec<u8>,
}

impl Reader {
    fn open(output: bool) -> Result<Box<dyn FrameRead>, VideoError> {
        let json = open_reader(output).map_err(media_error)?;
        let size: Size =
            serde_json::from_str(&json).map_err(|e| VideoError::Media(e.to_string()))?;
        Ok(Box::new(Reader {
            rgba: vec![0; size.width as usize * size.height as usize * 4],
            size,
        }))
    }
}

impl FrameRead for Reader {
    fn next_frame(&mut self) -> Result<Option<RgbImage>, VideoError> {
        if !read_frame(&mut self.rgba).map_err(media_error)? {
            return Ok(None);
        }
        Ok(Some(to_rgb(&self.rgba, self.size.width, self.size.height)))
    }
}

struct Writer {
    rgba: Vec<u8>,
}

impl FrameWrite for Writer {
    fn write(&mut self, frame: &RgbImage) -> Result<(), VideoError> {
        to_rgba(frame, &mut self.rgba);
        write_frame(&self.rgba).map_err(media_error)
    }

    fn finish(self: Box<Self>) -> Result<(), VideoError> {
        close_writer().map_err(media_error)
    }
}

impl Media for WebMedia {
    fn info(&self) -> &VideoInfo {
        &self.info
    }

    fn read_input(&self) -> Result<Box<dyn FrameRead>, VideoError> {
        Reader::open(false)
    }

    fn encoder(&self) -> Result<String, VideoError> {
        encoder_name().map_err(media_error)
    }

    fn write_output(&self, keep_audio: bool) -> Result<Box<dyn FrameWrite>, VideoError> {
        open_writer(keep_audio).map_err(media_error)?;
        Ok(Box::new(Writer { rgba: Vec::new() }))
    }

    fn read_output(&self) -> Result<Box<dyn FrameRead>, VideoError> {
        Reader::open(true)
    }

    fn commit(&self) -> Result<(), VideoError> {
        // The page takes the output once the job reports success.
        Ok(())
    }
}

/// Drop the alpha channel. `rgba` has four bytes for every pixel.
pub fn to_rgb(rgba: &[u8], w: u32, h: u32) -> RgbImage {
    let n = w as usize * h as usize;
    let mut rgb = vec![0; n * 3];
    for (d, s) in rgb
        .as_chunks_mut::<3>()
        .0
        .iter_mut()
        .zip(rgba.as_chunks::<4>().0)
    {
        *d = [s[0], s[1], s[2]];
    }
    RgbImage::from_raw(w, h, rgb).expect("three bytes for every pixel")
}

/// Add an opaque alpha channel.
pub fn to_rgba(image: &RgbImage, rgba: &mut Vec<u8>) {
    rgba.resize(image.width() as usize * image.height() as usize * 4, 0);
    for (d, s) in rgba
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(image.as_chunks::<3>().0)
    {
        *d = [s[0], s[1], s[2], 255];
    }
}
