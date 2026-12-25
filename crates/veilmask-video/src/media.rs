//! Where the frames of a video come from and where the masked ones go.
//!
//! The pipeline only sees these traits, so that it runs the same on FFmpeg
//! ([`FfmpegMedia`], the desktop app) and on WebCodecs (the browser).

use crate::ffmpeg::{self, EncoderChoice, FrameReader, FrameWriter, VideoInfo, WriterOptions};
use crate::pipeline::VideoError;
use image::RgbImage;
use std::cell::OnceCell;
use std::path::{Path, PathBuf};

pub trait FrameRead {
    /// Next frame, or `None` at the end of the video.
    fn next_frame(&mut self) -> Result<Option<RgbImage>, VideoError>;
}

pub trait FrameWrite {
    fn write(&mut self, frame: &RgbImage) -> Result<(), VideoError>;
    /// Complete the output. A writer that is dropped without this has
    /// written nothing of use.
    fn finish(self: Box<Self>) -> Result<(), VideoError>;
}

/// One video and its masked copy. Frames come in order, at the constant rate
/// `info().fps`.
pub trait Media {
    fn info(&self) -> &VideoInfo;
    /// Read the input from the start.
    fn read_input(&self) -> Result<Box<dyn FrameRead>, VideoError>;
    /// Name of the encoder [`Media::write_output`] uses.
    fn encoder(&self) -> Result<String, VideoError>;
    /// Write the output, replacing what was written before.
    fn write_output(&self, keep_audio: bool) -> Result<Box<dyn FrameWrite>, VideoError>;
    /// Read what was written last.
    fn read_output(&self) -> Result<Box<dyn FrameRead>, VideoError>;
    /// The output is good: put it in its place. Until then nobody sees it.
    fn commit(&self) -> Result<(), VideoError>;
}

/// Files, read and written by an FFmpeg process.
pub struct FfmpegMedia {
    ffmpeg: PathBuf,
    input: PathBuf,
    output: PathBuf,
    partial: PathBuf,
    info: VideoInfo,
    encoder: OnceCell<EncoderChoice>,
}

impl FfmpegMedia {
    pub fn open(
        ffmpeg: PathBuf,
        input: PathBuf,
        output: PathBuf,
    ) -> Result<FfmpegMedia, VideoError> {
        Ok(FfmpegMedia {
            info: ffmpeg::probe(&ffmpeg, &input)?,
            partial: partial_path(&output),
            encoder: OnceCell::new(),
            ffmpeg,
            input,
            output,
        })
    }

    fn choice(&self) -> Result<&EncoderChoice, VideoError> {
        if self.encoder.get().is_none() {
            let _ = self
                .encoder
                .set(ffmpeg::pick_encoder(&self.ffmpeg, &self.output)?);
        }
        Ok(self.encoder.get().expect("just set"))
    }
}

fn partial_path(output: &Path) -> PathBuf {
    let ext = output.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
    let stem = output.file_stem().and_then(|s| s.to_str()).unwrap_or("out");
    output.with_file_name(format!(".{stem}.veilmask-partial.{ext}"))
}

impl Media for FfmpegMedia {
    fn info(&self) -> &VideoInfo {
        &self.info
    }

    fn read_input(&self) -> Result<Box<dyn FrameRead>, VideoError> {
        let r = FrameReader::open(&self.ffmpeg, &self.input, &self.info)?;
        Ok(Box::new(r))
    }

    fn encoder(&self) -> Result<String, VideoError> {
        Ok(self.choice()?.name.clone())
    }

    fn write_output(&self, keep_audio: bool) -> Result<Box<dyn FrameWrite>, VideoError> {
        let w = FrameWriter::create(
            &self.ffmpeg,
            &self.input,
            &self.partial,
            &self.info,
            self.choice()?,
            &WriterOptions { keep_audio },
        )?;
        Ok(Box::new(w))
    }

    fn read_output(&self) -> Result<Box<dyn FrameRead>, VideoError> {
        // The size can differ from the input's: encoders want even sides.
        let info = VideoInfo {
            fps: self.info.fps,
            ..ffmpeg::probe(&self.ffmpeg, &self.partial)?
        };
        let r = FrameReader::open(&self.ffmpeg, &self.partial, &info)?;
        Ok(Box::new(r))
    }

    fn commit(&self) -> Result<(), VideoError> {
        std::fs::rename(&self.partial, &self.output).or_else(|_| {
            std::fs::copy(&self.partial, &self.output)?;
            std::fs::remove_file(&self.partial)
        })?;
        Ok(())
    }
}

impl FrameRead for FrameReader {
    fn next_frame(&mut self) -> Result<Option<RgbImage>, VideoError> {
        Ok(FrameReader::next_frame(self)?)
    }
}

impl FrameWrite for FrameWriter {
    fn write(&mut self, frame: &RgbImage) -> Result<(), VideoError> {
        Ok(FrameWriter::write(self, frame)?)
    }

    fn finish(self: Box<Self>) -> Result<(), VideoError> {
        Ok(FrameWriter::finish(*self)?)
    }
}
