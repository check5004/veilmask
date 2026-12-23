//! Capture of windows and monitors (through the `xcap` crate).

use image::{RgbImage, RgbaImage};
use std::time::Duration;
use xcap::{Monitor, Window};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetId {
    Monitor(u32),
    Window(u32),
}

/// Something that can be captured.
#[derive(Debug, Clone, PartialEq)]
pub struct CaptureTarget {
    pub id: TargetId,
    /// Name for the user.
    pub name: String,
    /// Size reported by the system; the captured image can be larger on
    /// high-density displays.
    pub size: (u32, u32),
}

/// A rectangle on the desktop, in the units of the mouse position (physical
/// pixels on Windows and X11, points on macOS).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DesktopRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl DesktopRect {
    /// Position of a desktop point inside the rectangle, as fractions of its
    /// size, or `None` if it lies outside.
    pub fn locate(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        let (fx, fy) = ((x - self.x) / self.w, (y - self.y) / self.h);
        ((0.0..1.0).contains(&fx) && (0.0..1.0).contains(&fy)).then_some((fx, fy))
    }
}

pub struct Capture {
    pub image: RgbImage,
    /// Where the image is on the desktop, if the system tells.
    pub area: Option<DesktopRect>,
}

#[derive(Debug, thiserror::Error)]
pub enum SourceError {
    /// The window or monitor no longer exists.
    #[error("対象が見つかりません")]
    Gone,
    #[error("対象のウィンドウが最小化されています")]
    Minimized,
    #[error("画面を取り込めません: {0}")]
    Capture(String),
}

impl From<xcap::XCapError> for SourceError {
    fn from(e: xcap::XCapError) -> SourceError {
        SourceError::Capture(e.to_string())
    }
}

/// Where the frames come from.
pub trait FrameSource {
    /// The current picture, or `None` if there is no new one.
    fn grab(&mut self) -> Result<Option<Capture>, SourceError>;
}

/// Windows and monitors that can be captured, without the windows of this
/// process.
pub fn list_targets() -> Result<Vec<CaptureTarget>, SourceError> {
    let mut out = Vec::new();
    for (i, m) in Monitor::all()?.iter().enumerate() {
        let (Ok(id), Ok(w), Ok(h)) = (m.id(), m.width(), m.height()) else {
            continue;
        };
        let name = m
            .friendly_name()
            .or_else(|_| m.name())
            .ok()
            .filter(|n| !n.is_empty());
        out.push(CaptureTarget {
            id: TargetId::Monitor(id),
            name: match name {
                Some(n) => format!("画面 {} ({n})", i + 1),
                None => format!("画面 {}", i + 1),
            },
            size: (w, h),
        });
    }
    let windows = Window::all().unwrap_or_else(|e| {
        log::warn!("cannot list windows: {e}");
        Vec::new()
    });
    let own = std::process::id();
    for w in windows {
        if w.pid().is_ok_and(|p| p == own) || w.is_minimized().unwrap_or(false) {
            continue;
        }
        let Ok(id) = w.id() else { continue };
        let size = (w.width().unwrap_or(0), w.height().unwrap_or(0));
        let title = w.title().unwrap_or_default();
        let app = w.app_name().unwrap_or_default();
        // Tool tips, tray helpers and the like. Without a size (some Wayland
        // desktops do not tell) a title is enough.
        if (title.is_empty() && app.is_empty()) || (size != (0, 0) && (size.0 < 80 || size.1 < 60))
        {
            continue;
        }
        out.push(CaptureTarget {
            id: TargetId::Window(id),
            name: match (title.is_empty(), app.is_empty()) {
                (true, _) => app,
                (_, true) => title,
                _ => format!("{title} — {app}"),
            },
            size,
        });
    }
    Ok(out)
}

/// Open a target for capture.
pub fn open(id: TargetId) -> Result<Box<dyn FrameSource>, SourceError> {
    match id {
        TargetId::Window(id) => {
            let window = Window::all()?
                .into_iter()
                .find(|w| w.id().is_ok_and(|i| i == id))
                .ok_or(SourceError::Gone)?;
            Ok(Box::new(WindowSource { window, id }))
        }
        TargetId::Monitor(id) => {
            let monitor = Monitor::all()?
                .into_iter()
                .find(|m| m.id().is_ok_and(|i| i == id))
                .ok_or(SourceError::Gone)?;
            if is_wayland() {
                // A screenshot can open a permission dialog every time on
                // Wayland; a recording asks once.
                let (recorder, frames) = monitor.video_recorder()?;
                recorder.start()?;
                return Ok(Box::new(RecorderSource { recorder, frames }));
            }
            Ok(Box::new(MonitorSource { monitor }))
        }
    }
}

/// Whether this is a Wayland session, where neither the position of windows
/// nor that of the mouse pointer is known.
pub fn is_wayland() -> bool {
    cfg!(target_os = "linux")
        && match std::env::var("XDG_SESSION_TYPE") {
            Ok(t) if t.eq_ignore_ascii_case("wayland") => true,
            Ok(t) if t.eq_ignore_ascii_case("x11") => false,
            _ => std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty()),
        }
}

/// Mouse position on the desktop, if the system tells.
pub fn pointer() -> Option<(f32, f32)> {
    if is_wayland() {
        return None;
    }
    match mouse_position::mouse_position::Mouse::get_mouse_position() {
        mouse_position::mouse_position::Mouse::Position { x, y } => Some((x as f32, y as f32)),
        mouse_position::mouse_position::Mouse::Error => None,
    }
}

struct WindowSource {
    window: Window,
    id: u32,
}

impl WindowSource {
    fn area(&self) -> xcap::XCapResult<DesktopRect> {
        let w = &self.window;
        Ok(DesktopRect {
            x: w.x()? as f32,
            y: w.y()? as f32,
            w: w.width()? as f32,
            h: w.height()? as f32,
        })
    }
}

impl FrameSource for WindowSource {
    fn grab(&mut self) -> Result<Option<Capture>, SourceError> {
        if self.window.is_minimized().unwrap_or(false) {
            return Err(SourceError::Minimized);
        }
        match self.window.capture_image() {
            Ok(image) => Ok(Some(Capture {
                image: to_rgb(image),
                area: self.area().ok(),
            })),
            Err(e) => {
                let exists = Window::all()?
                    .iter()
                    .any(|w| w.id().is_ok_and(|i| i == self.id));
                Err(if exists { e.into() } else { SourceError::Gone })
            }
        }
    }
}

struct MonitorSource {
    monitor: Monitor,
}

impl FrameSource for MonitorSource {
    fn grab(&mut self) -> Result<Option<Capture>, SourceError> {
        let m = &self.monitor;
        let image = to_rgb(m.capture_image()?);
        // On X11 xcap divides monitor (not window) sizes by the desktop's
        // scale factor.
        let u = if cfg!(target_os = "linux") {
            m.scale_factor().unwrap_or(1.0)
        } else {
            1.0
        };
        let area = || -> xcap::XCapResult<DesktopRect> {
            Ok(DesktopRect {
                x: m.x()? as f32 * u,
                y: m.y()? as f32 * u,
                w: m.width()? as f32 * u,
                h: m.height()? as f32 * u,
            })
        };
        Ok(Some(Capture {
            image,
            area: area().ok(),
        }))
    }
}

struct RecorderSource {
    recorder: xcap::VideoRecorder,
    frames: xcap::FrameReceiver,
}

impl FrameSource for RecorderSource {
    fn grab(&mut self) -> Result<Option<Capture>, SourceError> {
        use std::sync::mpsc::RecvTimeoutError;
        let mut frame = match self.frames.recv_timeout(Duration::from_millis(500)) {
            Ok(f) => f,
            // The compositor sends frames only when something changes.
            Err(RecvTimeoutError::Timeout) => return Ok(None),
            Err(RecvTimeoutError::Disconnected) => return Err(SourceError::Gone),
        };
        while let Ok(newer) = self.frames.try_recv() {
            frame = newer;
        }
        let image = RgbaImage::from_raw(frame.width, frame.height, frame.raw)
            .ok_or_else(|| SourceError::Capture("invalid frame".into()))?;
        Ok(Some(Capture {
            image: to_rgb(image),
            area: None,
        }))
    }
}

impl Drop for RecorderSource {
    fn drop(&mut self) {
        let _ = self.recorder.stop();
    }
}

fn to_rgb(image: RgbaImage) -> RgbImage {
    image::DynamicImage::ImageRgba8(image).into_rgb8()
}
