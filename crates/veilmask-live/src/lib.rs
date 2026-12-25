//! Live masking of a window or monitor, for screen sharing in meetings.
//!
//! The captured screen is never shown as it is. A frame is published only
//! after all of its text was read and masked; until then the last safe frame
//! stays. The app shows the published frames in a window of its own, and the
//! meeting shares that window instead of the real screen.
//!
//! * [`source`]: capture of windows and monitors
//! * [`masker`]: reading and masking of one frame, using what is already
//!   known about the previous one
//! * [`session`]: the capture loop
//!
//! Capture and session are left out in the browser, which has its own.

mod cut;
mod fixed;
pub mod masker;
#[cfg(not(target_family = "wasm"))]
pub mod session;
#[cfg(not(target_family = "wasm"))]
pub mod source;
#[cfg(test)]
mod testing;

pub use fixed::FixedMask;
pub use masker::{LiveMasker, MaskedFrame, MaskerOptions, Pass};
#[cfg(not(target_family = "wasm"))]
pub use session::{LiveOptions, LiveSession, Snapshot, State};
#[cfg(not(target_family = "wasm"))]
pub use source::{
    Capture, CaptureTarget, DesktopRect, FrameSource, SourceError, TargetId, list_targets,
};
