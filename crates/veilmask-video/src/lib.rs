//! Video masking for veilmask.
//!
//! The pipeline is designed so that a mask never disappears for a single
//! frame: see [`pipeline`] for the list of guarantees.

pub mod analyzer;
pub mod ffmpeg;
pub mod motion;
pub mod pipeline;
pub mod track;

pub use analyzer::{Analyzer, AnalyzerOptions, FrameKind};
pub use pipeline::{Progress, Stage, VideoJob, VideoOptions, VideoReport, process};
pub use track::ManualMask;
