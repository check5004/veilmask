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

mod cut;
pub mod masker;
pub mod session;
pub mod source;
#[cfg(test)]
mod testing;

pub use masker::{LiveMasker, MaskedFrame, MaskerOptions, Pass};
pub use session::{FixedMask, LiveOptions, LiveSession, Snapshot, State};
pub use source::{
    Capture, CaptureTarget, DesktopRect, FrameSource, SourceError, TargetId, list_targets,
};
