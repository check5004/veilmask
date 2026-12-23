//! Live masking for screen sharing: choosing what to capture, and the window
//! that is shared in the meeting instead of the real screen.

use crate::app::status_color;
use egui::{Color32, Pos2, Sense, Stroke, StrokeKind, Vec2, ViewportBuilder, ViewportId};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use veilmask_core::ocr::{MapOptions, TextLocator};
use veilmask_core::{Engine, Profile, Rect};
use veilmask_live::{
    CaptureTarget, DesktopRect, FixedMask, LiveOptions, LiveSession, MaskerOptions, Snapshot,
    State, TargetId, list_targets, source,
};

const SHARE_TITLE: &str = "veilmask 共有用";
const POINTER_INTERVAL: Duration = Duration::from_millis(33);

fn share_id() -> ViewportId {
    ViewportId::from_hash_of("veilmask-share")
}

/// What the share window needs; it is painted independently of the main
/// window.
struct Share {
    session: LiveSession,
    target: TargetId,
    /// Show a blank page instead of the picture.
    paused: AtomicBool,
    closed: AtomicBool,
    pointer: AtomicBool,
    /// Where the mouse is on the desktop.
    pointer_at: Mutex<Option<(f32, f32)>>,
    texture: Mutex<Option<(u64, egui::TextureHandle)>>,
}

struct Running {
    share: Arc<Share>,
    size: Vec2,
    /// The settings the session works with.
    profile: Profile,
    map: MapOptions,
}

pub struct LiveView {
    targets: Vec<CaptureTarget>,
    listing: Option<Receiver<Result<Vec<CaptureTarget>, String>>>,
    listed: bool,
    error: Option<String>,
    selected: Option<TargetId>,
    running: Option<Running>,
    fixed: Vec<FixedMask>,
    /// The chosen margin around the text, as of the last `update`.
    map: MapOptions,
    show_pointer: bool,
    preview: Option<(u64, egui::TextureHandle)>,
    /// What the page shows of the session.
    shown: Option<Snapshot>,
    drag_start: Option<Pos2>,
}

impl LiveView {
    pub fn new() -> LiveView {
        LiveView {
            targets: Vec::new(),
            listing: None,
            listed: false,
            error: None,
            selected: None,
            running: None,
            fixed: Vec::new(),
            map: MapOptions::default(),
            show_pointer: true,
            preview: None,
            shown: None,
            drag_start: None,
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// The rules themselves changed (word list, config file).
    pub fn rules_changed(&mut self, engine: &Engine, profile: &Profile, map: MapOptions) {
        if let Some(r) = &mut self.running {
            r.profile = profile.clone();
            r.map = map;
            r.share
                .session
                .set_rules(engine.scanner(profile), profile.clone(), map);
        }
    }

    /// Keep the share window alive; call in every pass, whatever is shown in
    /// the main window.
    pub fn update(
        &mut self,
        ctx: &egui::Context,
        engine: &Engine,
        profile: &Profile,
        map: MapOptions,
    ) {
        self.map = map;
        let Some(r) = &self.running else { return };
        if r.share.closed.load(Ordering::Relaxed) {
            self.stop();
            return;
        }
        if r.profile != *profile || r.map != map {
            self.rules_changed(engine, profile, map);
        }
        let Some(r) = &self.running else { return };
        let builder = ViewportBuilder::default()
            .with_title(SHARE_TITLE)
            .with_inner_size(r.size)
            .with_min_inner_size([320.0, 200.0]);
        let share = r.share.clone();
        ctx.show_viewport_deferred(share_id(), builder, move |ui, _| share_window(ui, &share));
    }

    fn stop(&mut self) {
        // Dropping the session (the share window may hold it a moment longer)
        // ends the capture.
        if let Some(r) = self.running.take() {
            r.share.session.stop();
        }
        self.preview = None;
        self.shown = None;
    }

    fn start(
        &mut self,
        ctx: &egui::Context,
        ocr: Arc<dyn TextLocator>,
        engine: &Engine,
        profile: &Profile,
        fps: u32,
    ) {
        let Some(target) = self
            .targets
            .iter()
            .find(|t| Some(t.id) == self.selected)
            .cloned()
        else {
            return;
        };
        let options = LiveOptions {
            fps,
            masker: MaskerOptions {
                map: self.map,
                ..Default::default()
            },
        };
        let c = ctx.clone();
        let session = LiveSession::start(
            target.id,
            ocr,
            engine.scanner(profile),
            profile.clone(),
            options,
            move || {
                if cfg!(target_os = "macos") {
                    // macOS tells when a window is completely covered, and it
                    // is not painted then; the meeting still shows it.
                    c.send_viewport_cmd_to(
                        share_id(),
                        egui::ViewportCommand::RequestPaintWhileHidden,
                    );
                }
                c.request_repaint_of(share_id());
                c.request_repaint_of(ViewportId::ROOT);
            },
        );
        session.set_fixed(self.fixed.clone());
        // One captured pixel per screen pixel, if there is room.
        let ppp = desktop_units_per_point(ctx);
        let (w, h) = match target.size {
            (0, _) | (_, 0) => (1280.0, 720.0),
            (w, h) => (w as f32 / ppp, h as f32 / ppp),
        };
        let fit = (1600.0 / w).min(900.0 / h).min(1.0);
        let share = Arc::new(Share {
            session,
            target: target.id,
            paused: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            pointer: AtomicBool::new(self.show_pointer),
            pointer_at: Mutex::new(None),
            texture: Mutex::new(None),
        });
        follow_pointer(ctx.clone(), Arc::downgrade(&share));
        self.running = Some(Running {
            share,
            size: Vec2::new(w * fit, h * fit),
            profile: profile.clone(),
            map: self.map,
        });
    }

    fn refresh_targets(&mut self, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(list_targets().map_err(|e| e.to_string()));
            ctx.request_repaint();
        });
        self.listing = Some(rx);
        self.listed = true;
    }

    /// The page in the main window.
    #[allow(clippy::too_many_arguments)]
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        ocr: Option<Arc<dyn TextLocator>>,
        engine: &Engine,
        profile: &mut Profile,
        supported: bool,
        fps: u32,
    ) {
        let ctx = ui.ctx().clone();
        if !self.listed {
            self.refresh_targets(&ctx);
        }
        if let Some(rx) = &self.listing
            && let Ok(r) = rx.try_recv()
        {
            self.listing = None;
            match r {
                Ok(t) => {
                    self.targets = t;
                    self.error = None;
                }
                Err(e) => self.error = Some(e),
            }
            if !self.targets.iter().any(|t| Some(t.id) == self.selected) {
                self.selected = None;
            }
        }

        ui.heading("画面共有のライブマスク");
        ui.label(
            "選んだ画面を取り込み、機密を隠した映像だけを「veilmask 共有用」ウィンドウに出します。",
        );
        if !supported {
            ui.colored_label(
                status_color(false),
                "この PC では使えません (4 コア・メモリ 6 GB 以上が必要です)",
            );
            return;
        }
        ui.add_space(6.0);
        let running = self.running.as_ref().map(|r| r.share.clone());

        ui.horizontal_wrapped(|ui| {
            ui.strong("1.");
            ui.add_enabled_ui(running.is_none(), |ui| {
                let name = self
                    .targets
                    .iter()
                    .find(|t| Some(t.id) == self.selected)
                    .map_or("取り込む画面・ウィンドウを選ぶ", |t| {
                        t.name.as_str()
                    })
                    .to_string();
                egui::ComboBox::from_id_salt("live_target")
                    .selected_text(name)
                    .width(420.0)
                    .truncate()
                    .show_ui(ui, |ui| {
                        for t in &self.targets {
                            ui.selectable_value(&mut self.selected, Some(t.id), &t.name);
                        }
                    });
                if ui
                    .add_enabled(self.listing.is_none(), egui::Button::new("一覧を更新"))
                    .clicked()
                {
                    self.refresh_targets(&ctx);
                }
            });
            ui.strong("2.");
            if let Some(share) = &running {
                if ui.button("■ 終了").clicked() {
                    self.stop();
                }
                let mut paused = share.paused.load(Ordering::Relaxed);
                if ui
                    .toggle_value(&mut paused, "すぐに隠す")
                    .on_hover_text("共有用ウィンドウを無地にします。もう一度押すと戻ります。")
                    .changed()
                {
                    share.paused.store(paused, Ordering::Relaxed);
                    ctx.request_repaint_of(share_id());
                }
            } else {
                let ready = self.selected.is_some() && ocr.is_some();
                let start = ui.add_enabled(ready, egui::Button::new("▶ 開始"));
                let start = if ocr.is_none() {
                    start.on_disabled_hover_text("OCR の準備ができるまでお待ちください")
                } else {
                    start.on_disabled_hover_text("先に取り込む画面を選んでください")
                };
                if start.clicked()
                    && let Some(ocr) = ocr
                {
                    self.start(&ctx, ocr, engine, profile, fps);
                }
            }
            if !source::is_wayland()
                && ui
                    .checkbox(&mut self.show_pointer, "マウスポインターを表示")
                    .changed()
                && let Some(share) = &running
            {
                share.pointer.store(self.show_pointer, Ordering::Relaxed);
                ctx.request_repaint_of(share_id());
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.strong("3.");
            ui.label("会議アプリの「画面を共有」で、ウィンドウの一覧から");
            ui.strong(SHARE_TITLE);
            ui.label("を選びます。元の画面やデスクトップ全体は共有しないでください。");
        });
        if let Some(e) = &self.error {
            ui.colored_label(status_color(false), format!("一覧を取得できません: {e}"));
        }
        if cfg!(target_os = "macos") {
            ui.small(
                "初回は「システム設定 → プライバシーとセキュリティ → 画面収録」で veilmask を許可し、起動し直してください。",
            );
        }
        if profile.id != "screen_share"
            && let Some(p) = engine.profile("screen_share")
        {
            ui.horizontal(|ui| {
                ui.label(format!("プロファイル: {}", profile.name));
                if ui.small_button(format!("「{}」にする", p.name)).clicked() {
                    *profile = p.clone();
                }
            });
        }
        ui.separator();

        let Some(share) = self.running.as_ref().map(|r| r.share.clone()) else {
            ui.small(
                "文字を読み終えて隠した画面だけを表示するので、元の画面より少し遅れます。\n\
                 OCR が読めない文字は隠せません。必ず隠したい場所は、開始後にプレビューの上をドラッグして指定してください。",
            );
            return;
        };
        // This page is part of a captured monitor. If it followed every
        // change, it would be a change itself, without end: it stands still
        // while the user works in other windows.
        let whole_screen = matches!(share.target, TargetId::Monitor(_));
        let snap = match self.shown.take() {
            Some(s) if whole_screen && !ctx.input(|i| i.focused) => s,
            _ => share.session.snapshot(),
        };
        if whole_screen {
            ui.small(
                "画面全体を取り込んでいます。共有用ウィンドウは別の画面に置いてください (同じ画面に置くと、その部分は灰色になります)。",
            );
        }
        self.status(ui, &snap);
        self.preview(ui, &share, &snap);
        self.shown = Some(snap);
    }

    fn status(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        ui.horizontal_wrapped(|ui| {
            match &snap.state {
                State::Starting => {
                    ui.spinner();
                    ui.label("最初の画面を読んでいます…");
                }
                State::Running => {
                    ui.colored_label(status_color(true), "● 表示中");
                    ui.label(format!(
                        "隠している箇所 {}  /  直近の更新にかかった時間 {:.1} 秒",
                        snap.masks,
                        snap.delay.as_secs_f32()
                    ));
                }
                State::Waiting(why) => {
                    ui.colored_label(status_color(false), format!("待機中: {why}"));
                }
                State::Ended(why) => {
                    ui.colored_label(status_color(false), format!("終了しました: {why}"));
                }
            }
            if !self.fixed.is_empty() {
                ui.separator();
                ui.label(format!("必ず隠す場所 {}", self.fixed.len()));
                if ui.small_button("すべて消す").clicked() {
                    self.fixed.clear();
                }
            }
        });
        ui.small("プレビュー: ドラッグで「必ず隠す場所」を追加 / 右クリックで削除");
    }

    fn preview(&mut self, ui: &mut egui::Ui, share: &Share, snap: &Snapshot) {
        if let Some(frame) = &snap.frame
            && self.preview.as_ref().is_none_or(|(s, _)| *s != snap.serial)
        {
            upload(ui.ctx(), &mut self.preview, snap.serial, frame);
        }
        // While new masks are applied there is no safe frame for a moment;
        // the old one is only shown here, never in the share window.
        if let Some((_, tex)) = &self.preview {
            let size = tex.resolution_vec2();
            let avail = ui.available_size();
            let scale = (avail.x / size.x).min(avail.y / size.y).clamp(0.05, 1.0);
            let (resp, painter) = ui.allocate_painter(size * scale, Sense::click_and_drag());
            let origin = resp.rect.min;
            painter.image(tex.id(), resp.rect, uv(), Color32::WHITE);
            let on = (size.x as u32, size.y as u32);
            let to_image = |p: Pos2| ((p - origin) / scale).to_pos2();
            for f in &self.fixed {
                let r = f.on(on.0, on.1);
                painter.rect_stroke(
                    egui::Rect::from_min_size(
                        origin + Vec2::new(r.x as f32, r.y as f32) * scale,
                        Vec2::new(r.w as f32, r.h as f32) * scale,
                    ),
                    0.0,
                    Stroke::new(1.5, Color32::YELLOW),
                    StrokeKind::Inside,
                );
            }
            let pos = resp.interact_pointer_pos();
            if resp.drag_started_by(egui::PointerButton::Primary) {
                self.drag_start = pos;
            }
            if let (Some(a), Some(b)) = (self.drag_start, pos)
                && resp.dragged()
            {
                painter.rect_stroke(
                    egui::Rect::from_two_pos(a, b),
                    0.0,
                    Stroke::new(2.0, Color32::YELLOW),
                    StrokeKind::Outside,
                );
            }
            if resp.drag_stopped()
                && let (Some(a), Some(b)) = (self.drag_start.take(), pos)
            {
                let (a, b) = (to_image(a), to_image(b));
                if let Some(rect) = Rect::from_corners(a.x, a.y, b.x, b.y).clip(on.0, on.1)
                    && rect.w >= 3
                    && rect.h >= 3
                {
                    self.fixed.push(FixedMask { rect, frame: on });
                }
            }
            if resp.secondary_clicked()
                && let Some(p) = pos.map(to_image)
                && let Some(i) = self
                    .fixed
                    .iter()
                    .rposition(|f| f.on(on.0, on.1).contains(p.x as i32, p.y as i32))
            {
                self.fixed.remove(i);
            }
        }
        share.session.set_fixed(self.fixed.clone());
    }
}

fn uv() -> egui::Rect {
    egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))
}

/// Physical pixels (points on macOS) per egui point: the units in which
/// windows and the mouse are placed on the desktop.
fn desktop_units_per_point(ctx: &egui::Context) -> f32 {
    if cfg!(target_os = "macos") {
        ctx.zoom_factor()
    } else {
        ctx.pixels_per_point()
    }
}

fn upload(
    ctx: &egui::Context,
    slot: &mut Option<(u64, egui::TextureHandle)>,
    serial: u64,
    frame: &image::RgbImage,
) {
    let size = [frame.width() as usize, frame.height() as usize];
    let image = egui::ColorImage::from_rgb(size, frame.as_raw());
    match slot {
        Some((s, t)) => {
            t.set(image, egui::TextureOptions::LINEAR);
            *s = serial;
        }
        None => {
            let t = ctx.load_texture("live", image, egui::TextureOptions::LINEAR);
            *slot = Some((serial, t));
        }
    }
}

/// The window that is shared in the meeting.
fn share_window(ui: &mut egui::Ui, share: &Share) {
    let ctx = ui.ctx().clone();
    let (close, outer) = ctx.input(|i| (i.viewport().close_requested(), i.viewport().outer_rect));
    if close {
        share.closed.store(true, Ordering::Relaxed);
        share.session.stop();
        ctx.request_repaint_of(ViewportId::ROOT);
    }
    if matches!(share.target, TargetId::Monitor(_)) {
        let u = desktop_units_per_point(&ctx);
        share.session.set_hidden_area(outer.map(|r| DesktopRect {
            x: r.min.x * u,
            y: r.min.y * u,
            w: r.width() * u,
            h: r.height() * u,
        }));
    }
    let snap = share.session.snapshot();
    let paused = share.paused.load(Ordering::Relaxed);
    let rect = ui.max_rect().expand(16.0);
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 0.0, Color32::from_rgb(24, 24, 30));
    let frame = snap.frame.as_ref().filter(|_| !paused && !close);
    let Some(frame) = frame else {
        let text = match &snap.state {
            _ if paused => "一時的に隠しています",
            State::Ended(_) => "画面の取り込みは終了しました",
            State::Waiting(_) => "画面の取り込みを待っています",
            _ => "準備しています…",
        };
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(24.0),
            Color32::from_gray(200),
        );
        return;
    };
    let mut slot = share.texture.lock().unwrap_or_else(|p| p.into_inner());
    if slot.as_ref().is_none_or(|(s, _)| *s != snap.serial) {
        upload(&ctx, &mut slot, snap.serial, frame);
    }
    let Some((_, tex)) = &*slot else { return };
    let size = tex.resolution_vec2();
    let area = ctx.content_rect();
    let scale = (area.width() / size.x).min(area.height() / size.y);
    let shown = egui::Rect::from_center_size(area.center(), size * scale);
    painter.image(tex.id(), shown, uv(), Color32::WHITE);

    let pointer = *share.pointer_at.lock().unwrap_or_else(|p| p.into_inner());
    if share.pointer.load(Ordering::Relaxed)
        && let (Some(on), Some((x, y))) = (snap.area, pointer)
        && let Some((fx, fy)) = on.locate(x, y)
    {
        draw_pointer(&painter, shown.lerp_inside(Vec2::new(fx, fy)));
    }
}

/// Repaint the share window when the mouse moves, until `share` is gone.
fn follow_pointer(ctx: egui::Context, share: Weak<Share>) {
    if source::is_wayland() {
        return;
    }
    std::thread::spawn(move || {
        while let Some(share) = share.upgrade() {
            if share.pointer.load(Ordering::Relaxed) {
                let now = source::pointer();
                let mut at = share.pointer_at.lock().unwrap_or_else(|p| p.into_inner());
                if *at != now {
                    *at = now;
                    ctx.request_repaint_of(share_id());
                }
            }
            drop(share);
            std::thread::sleep(POINTER_INTERVAL);
        }
    });
}

fn draw_pointer(painter: &egui::Painter, tip: Pos2) {
    let at = |x: f32, y: f32| tip + Vec2::new(x, y);
    let outline = Stroke::new(1.5, Color32::BLACK);
    let tail = vec![at(3.4, 11.0), at(6.0, 10.0), at(9.0, 16.5), at(6.4, 17.6)];
    let head = vec![at(0.0, 0.0), at(11.5, 11.0), at(0.0, 15.5)];
    for shape in [tail, head] {
        painter.add(egui::Shape::convex_polygon(shape, Color32::WHITE, outline));
    }
}
