//! The capture loop: grab, read, mask, publish.

use crate::masker::{LiveMasker, MaskerOptions, Pass};
use crate::source::{self, DesktopRect, FrameSource, SourceError, TargetId};
use image::{Rgb, RgbImage};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use veilmask_core::ocr::{MapOptions, TextLocator};
use veilmask_core::{Profile, Rect, Scanner};

/// The last safe frame is taken down when the target could not be captured
/// for this long.
const STALE_AFTER: Duration = Duration::from_secs(3);

#[derive(Debug, Clone)]
pub struct LiveOptions {
    /// Upper limit of captures per second.
    pub fps: u32,
    pub masker: MaskerOptions,
}

impl Default for LiveOptions {
    fn default() -> Self {
        LiveOptions {
            fps: 10,
            masker: MaskerOptions::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// The first frame is being read.
    Starting,
    Running,
    /// The target cannot be captured right now (e.g. it is minimised).
    Waiting(String),
    /// The session has ended.
    Ended(String),
}

/// What the session shows at the moment.
#[derive(Debug, Clone)]
pub struct Snapshot {
    /// The last safe frame. `None` while there is nothing safe to show.
    pub frame: Option<Arc<RgbImage>>,
    /// Changes with every new `frame`.
    pub serial: u64,
    pub state: State,
    /// Where the captured picture is on the desktop.
    pub area: Option<DesktopRect>,
    /// Masked areas in `frame`.
    pub masks: usize,
    /// Time from capture to publication of the last frame.
    pub delay: Duration,
    pub pass: Option<Pass>,
}

struct Control {
    /// New rules to use.
    rules: Option<(Scanner, Profile, MapOptions)>,
    /// Areas that are always covered, as fractions of the frame at the time
    /// they were drawn, with that frame's size.
    fixed: Vec<FixedMask>,
    /// Area of the desktop to leave out: the window showing the result.
    hide: Option<DesktopRect>,
}

/// An area the user always wants covered.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FixedMask {
    pub rect: Rect,
    /// Size of the frame it was drawn on.
    pub frame: (u32, u32),
}

impl FixedMask {
    /// The area on a frame of another size. Content can keep its place or
    /// move along when a window is resized: both places are covered.
    pub fn on(&self, w: u32, h: u32) -> Rect {
        let (fw, fh) = (
            w as f32 / self.frame.0.max(1) as f32,
            h as f32 / self.frame.1.max(1) as f32,
        );
        let r = self.rect;
        let scaled = Rect::from_corners(
            r.x as f32 * fw,
            r.y as f32 * fh,
            r.right() as f32 * fw,
            r.bottom() as f32 * fh,
        );
        r.union(&scaled)
    }
}

struct Shared {
    snapshot: Mutex<Snapshot>,
    control: Mutex<Control>,
    stop: AtomicBool,
}

/// A running live session. Dropping it stops the capture.
pub struct LiveSession {
    shared: Arc<Shared>,
}

impl LiveSession {
    /// Capture `target` on a new thread. `notify` is called after every
    /// change of the snapshot.
    pub fn start(
        target: TargetId,
        locator: Arc<dyn TextLocator>,
        scanner: Scanner,
        profile: Profile,
        opt: LiveOptions,
        notify: impl Fn() + Send + 'static,
    ) -> LiveSession {
        // Some capture handles must stay on the thread that opened them.
        LiveSession::start_with(
            move || source::open(target),
            locator,
            scanner,
            profile,
            opt,
            notify,
        )
    }

    /// Like [`LiveSession::start`], with any source of frames.
    pub fn start_with(
        open: impl FnOnce() -> Result<Box<dyn FrameSource>, SourceError> + Send + 'static,
        locator: Arc<dyn TextLocator>,
        scanner: Scanner,
        profile: Profile,
        opt: LiveOptions,
        notify: impl Fn() + Send + 'static,
    ) -> LiveSession {
        let shared = Arc::new(Shared {
            snapshot: Mutex::new(Snapshot {
                frame: None,
                serial: 0,
                state: State::Starting,
                area: None,
                masks: 0,
                delay: Duration::ZERO,
                pass: None,
            }),
            control: Mutex::new(Control {
                rules: None,
                fixed: Vec::new(),
                hide: None,
            }),
            stop: AtomicBool::new(false),
        });
        let s = shared.clone();
        std::thread::spawn(move || {
            // Whatever happens in the loop, a dead session shows nothing.
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let source = open()?;
                run(
                    &s,
                    source,
                    locator.as_ref(),
                    scanner,
                    profile,
                    &opt,
                    &notify,
                )
            }));
            let reason = match result {
                Ok(Ok(())) => "停止しました".to_string(),
                Ok(Err(e)) => e.to_string(),
                Err(_) => "内部エラーで停止しました".to_string(),
            };
            {
                let mut snap = lock(&s.snapshot);
                snap.frame = None;
                snap.serial += 1;
                snap.masks = 0;
                snap.state = State::Ended(reason);
            }
            notify();
        });
        LiveSession { shared }
    }

    pub fn snapshot(&self) -> Snapshot {
        lock(&self.shared.snapshot).clone()
    }

    /// Switch to other rules or another margin around the text. Frames masked with the old rules are taken
    /// down at once.
    pub fn set_rules(&self, scanner: Scanner, profile: Profile, map: MapOptions) {
        // Same lock order as in `run`: control first, then snapshot.
        let mut control = lock(&self.shared.control);
        control.rules = Some((scanner, profile, map));
        self.take_down();
    }

    /// Replace the areas that are always covered.
    pub fn set_fixed(&self, fixed: Vec<FixedMask>) {
        let mut control = lock(&self.shared.control);
        if control.fixed != fixed {
            control.fixed = fixed;
            self.take_down();
        }
    }

    /// Leave out this area of the desktop (the window showing the result, so
    /// that it does not appear inside itself).
    pub fn set_hidden_area(&self, area: Option<DesktopRect>) {
        lock(&self.shared.control).hide = area;
    }

    fn take_down(&self) {
        let mut snap = lock(&self.shared.snapshot);
        snap.frame = None;
        snap.serial += 1;
    }

    pub fn stop(&self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for LiveSession {
    fn drop(&mut self) {
        self.stop();
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

fn run(
    shared: &Shared,
    mut source: Box<dyn FrameSource>,
    locator: &dyn TextLocator,
    scanner: Scanner,
    profile: Profile,
    opt: &LiveOptions,
    notify: &dyn Fn(),
) -> Result<(), SourceError> {
    let period = Duration::from_secs_f64(1.0 / opt.fps.max(1) as f64);
    let mut masker = LiveMasker::new(scanner, profile, opt.masker.clone());
    let mut failing_since: Option<Instant> = None;
    // Kept for sources that deliver only changes.
    let mut last: Option<(RgbImage, Option<DesktopRect>)> = None;
    while !shared.stop.load(Ordering::Relaxed) {
        let started = Instant::now();
        match source.grab() {
            Ok(new) => {
                failing_since = None;
                if let Some(c) = new {
                    last = Some((c.image, c.area));
                }
            }
            Err(SourceError::Gone) => return Err(SourceError::Gone),
            Err(e) => {
                let since = *failing_since.get_or_insert(started);
                let mut snap = lock(&shared.snapshot);
                snap.state = State::Waiting(e.to_string());
                if since.elapsed() >= STALE_AFTER && snap.frame.take().is_some() {
                    snap.serial += 1;
                }
                drop(snap);
                notify();
                std::thread::sleep(Duration::from_millis(300));
                continue;
            }
        }
        let Some((image, area)) = &last else {
            continue;
        };
        let (mut image, area) = (image.clone(), *area);
        let (w, h) = image.dimensions();
        let (fixed, hide) = {
            let mut control = lock(&shared.control);
            if let Some((scanner, profile, map)) = control.rules.take() {
                masker.set_rules(scanner, profile, map);
            }
            let fixed: Vec<Rect> = control.fixed.iter().map(|f| f.on(w, h)).collect();
            (fixed, control.hide)
        };
        if let (Some(area), Some(hide)) = (area, hide) {
            blank(&mut image, area, hide);
        }
        let masked = masker.process(locator, image, &fixed);

        // Settings may have changed while the frame was being read: a frame
        // masked with the old ones must not be shown any more.
        let control = lock(&shared.control);
        let outdated = control.rules.is_some()
            || control.fixed.len() != fixed.len()
            || control
                .fixed
                .iter()
                .zip(&fixed)
                .any(|(f, r)| f.on(w, h) != *r);
        if !outdated {
            let mut snap = lock(&shared.snapshot);
            let was = (snap.serial, snap.state.clone());
            snap.area = area;
            snap.state = State::Running;
            match masked {
                Some(m) => {
                    log::debug!("{:?} in {:?}", m.pass, started.elapsed());
                    snap.masks = m.detections.len() + fixed.len();
                    snap.frame = Some(Arc::new(m.image));
                    snap.serial += 1;
                    snap.pass = Some(m.pass);
                    snap.delay = started.elapsed();
                }
                // Taken down in the meantime although nothing changed.
                None if snap.frame.is_none() => masker.redraw(),
                None => {}
            }
            let news = was != (snap.serial, snap.state.clone());
            drop(snap);
            drop(control);
            if news {
                notify();
            }
        } else {
            masker.redraw();
        }
        if let Some(rest) = period.checked_sub(started.elapsed()) {
            std::thread::sleep(rest);
        }
    }
    Ok(())
}

/// Paint over the part of `image` (showing `area` of the desktop) that lies
/// under `hide`.
fn blank(image: &mut RgbImage, area: DesktopRect, hide: DesktopRect) {
    if area.w <= 0.0 || area.h <= 0.0 {
        return;
    }
    let (w, h) = image.dimensions();
    let (sx, sy) = (w as f32 / area.w, h as f32 / area.h);
    let r = Rect::from_corners(
        (hide.x - area.x) * sx,
        (hide.y - area.y) * sy,
        (hide.x + hide.w - area.x) * sx,
        (hide.y + hide.h - area.y) * sy,
    );
    let Some(r) = r.clip(w, h) else { return };
    for y in r.y as u32..r.bottom() as u32 {
        for x in r.x as u32..r.right() as u32 {
            image.put_pixel(x, y, Rgb([64, 64, 72]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::Capture;
    use crate::testing::{ToyOcr, page, read, write};
    use std::sync::mpsc::{Receiver, channel};
    use veilmask_core::Engine;

    /// Plays what the test sends; repeats nothing by itself.
    struct Script(Receiver<Result<RgbImage, SourceError>>);

    impl FrameSource for Script {
        fn grab(&mut self) -> Result<Option<Capture>, SourceError> {
            match self.0.recv_timeout(Duration::from_millis(5)) {
                Ok(Ok(image)) => Ok(Some(Capture {
                    image,
                    area: Some(DesktopRect {
                        x: 1000.0,
                        y: 0.0,
                        w: 350.0,
                        h: 100.0,
                    }),
                })),
                Ok(Err(e)) => Err(e),
                Err(_) => Ok(None),
            }
        }
    }

    fn wait(s: &LiveSession, what: impl Fn(&Snapshot) -> bool) -> Snapshot {
        let t = Instant::now();
        loop {
            let snap = s.snapshot();
            if what(&snap) {
                return snap;
            }
            assert!(t.elapsed() < Duration::from_secs(20), "{:?}", snap.state);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn publishes_masked_frames_and_ends_empty() {
        let e = Engine::builtin();
        let p = e.profile("log_analysis").unwrap().clone();
        let (tx, rx) = channel();
        let opt = LiveOptions {
            fps: 200,
            ..Default::default()
        };
        let s = LiveSession::start_with(
            move || Ok(Box::new(Script(rx)) as Box<dyn FrameSource>),
            Arc::new(ToyOcr::default()),
            e.scanner(&p),
            p,
            opt,
            || {},
        );
        let mut img = page(700, 200);
        write(&mut img, 10, 10, "taro@example.com");
        write(&mut img, 10, 60, "AKIAIOSFODNN7EXAMPLE");
        write(&mut img, 10, 150, "bottom");
        tx.send(Ok(img)).unwrap();
        let snap = wait(&s, |s| s.frame.is_some());
        assert_eq!(snap.state, State::Running);
        assert_eq!(
            read(&snap.frame.unwrap()),
            ["taro@example.com", "bottom"],
            "only the key is hidden"
        );

        // New rules: the old picture must be gone at once.
        let p = e.profile("ai_upload").unwrap().clone();
        s.set_rules(e.scanner(&p), p, MapOptions::default());
        if let Some(f) = s.snapshot().frame {
            assert_eq!(read(&f), ["bottom"]);
        }
        let snap = wait(&s, |s| s.frame.is_some());
        assert_eq!(read(&snap.frame.unwrap()), ["bottom"]);

        // Fixed mask and the area of the output window.
        s.set_fixed(vec![FixedMask {
            rect: Rect::new(0, 140, 200, 40),
            frame: (700, 200),
        }]);
        let snap = wait(&s, |s| s.frame.is_some());
        assert!(read(&snap.frame.unwrap()).is_empty());
        s.set_hidden_area(Some(DesktopRect {
            x: 1300.0,
            y: 0.0,
            w: 500.0,
            h: 50.0,
        }));
        let snap = wait(&s, |s| {
            s.frame
                .as_ref()
                .is_some_and(|f| f.get_pixel(650, 50).0 == [64, 64, 72])
        });
        let f = snap.frame.unwrap();
        assert_eq!(f.get_pixel(590, 50).0, [255; 3]);
        assert_eq!(f.get_pixel(650, 110).0, [255; 3]);

        // The target disappears: nothing is shown any more.
        tx.send(Err(SourceError::Gone)).unwrap();
        let snap = wait(&s, |s| matches!(s.state, State::Ended(_)));
        assert!(snap.frame.is_none());
    }

    #[test]
    fn fixed_masks_follow_a_resized_window() {
        let f = FixedMask {
            rect: Rect::new(100, 10, 50, 20),
            frame: (200, 100),
        };
        assert_eq!(f.on(200, 100), f.rect);
        assert_eq!(f.on(400, 100), Rect::new(100, 10, 200, 20));
    }
}
