//! Main window.

use crate::hints::{self, Highlight};
use crate::history::{History, Snapshot};
use crate::items::{
    Content, FrameScan, ImageItem, ImageMask, Item, Kind, TextItem, VideoItem, kind_of,
};
use crate::live::LiveView;
use crate::settings::Settings;
use crate::tasks::{self, TaskResult, Tasks, VideoRun};
use egui::{Color32, Pos2, Sense, Stroke, StrokeKind, Vec2};
use image::{DynamicImage, RgbaImage};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use veilmask_core::imaging::{self, MaskOp};
use veilmask_core::ocr::TextLocator;
use veilmask_core::ocr::{DEFAULT_PADDING_PERCENT, MAX_PADDING_PERCENT, MapOptions};
use veilmask_core::spec::Capabilities;
use veilmask_core::{AlwaysMask, Class, Engine, ImageStyle, Profile, Rect, TextStyle, UserConfig};
use veilmask_ocr::PaddleOcr;
use veilmask_video::{ManualMask, Stage, VideoOptions, ffmpeg};

enum OcrState {
    Loading,
    Ready(Arc<PaddleOcr>),
    Failed(String),
}

pub struct App {
    engine: Engine,
    config_path: Option<PathBuf>,
    config_error: Option<String>,
    profile: Profile,
    items: Vec<Item>,
    selected: Option<usize>,
    next_id: u64,
    ocr: OcrState,
    ffmpeg: Option<PathBuf>,
    caps: Capabilities,
    tasks: Tasks,
    video_run: Option<VideoRun>,
    video_options: VideoOptions,
    // Image editor state.
    drag_start: Option<Pos2>,
    selected_mask: Option<usize>,
    preview_masked: bool,
    manual_class: Class,
    status: String,
    history: History,
    /// Set by Ctrl+S / Ctrl+C and consumed by the current editor.
    shortcut_save: bool,
    shortcut_copy: bool,
    /// Editable contents of the always-mask word list.
    always_mask_text: String,
    live: LiveView,
    /// The live page is shown instead of a file.
    live_open: bool,
    /// Hints to emphasise in this frame.
    highlight: Highlight,
    /// Remembered between runs.
    settings: Settings,
    /// What the settings file holds, to write it only after a change.
    saved_settings: Settings,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> App {
        let config_path = UserConfig::default_path();
        let (engine, config_error) = match Engine::load(None) {
            Ok(e) => (e, None),
            Err(e) => (Engine::builtin(), Some(e.to_string())),
        };
        let profile = engine
            .profile("ai_upload")
            .cloned()
            .unwrap_or_else(Profile::all_classes);
        let tasks = Tasks::new();
        tasks.load_ocr(cc.egui_ctx.clone());
        let caps = Capabilities::detect();
        let mut video_options = VideoOptions {
            // OCR every 2nd frame; the verification pass checks every frame.
            analyze_every: 2,
            ..Default::default()
        };
        // Weak machines: OCR every 4th frame.
        if caps.tier == veilmask_core::spec::Tier::Low {
            video_options.analyze_every = 4;
        }
        let settings = Settings::default_path()
            .map(|p| Settings::load(&p))
            .unwrap_or_default();
        let mut app = App {
            engine,
            config_path,
            config_error,
            profile,
            items: Vec::new(),
            selected: None,
            next_id: 1,
            ocr: OcrState::Loading,
            ffmpeg: ffmpeg::find_ffmpeg(),
            caps,
            tasks,
            video_run: None,
            video_options,
            drag_start: None,
            selected_mask: None,
            preview_masked: false,
            manual_class: Class::Secret,
            status: "ファイルをドロップするか、Ctrl+V で貼り付けてください".into(),
            history: History::default(),
            shortcut_save: false,
            shortcut_copy: false,
            always_mask_text: AlwaysMask::default_path()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .unwrap_or_default(),
            live: LiveView::new(),
            live_open: false,
            highlight: Highlight::None,
            saved_settings: settings.clone(),
            settings,
        };
        // Files given on the command line (also "Open with" from the OS).
        for arg in std::env::args_os().skip(1) {
            let p = PathBuf::from(arg);
            if p.is_file() {
                app.add_path(&cc.egui_ctx, &p);
            }
        }
        app
    }

    fn ocr(&self) -> Option<Arc<PaddleOcr>> {
        match &self.ocr {
            OcrState::Ready(o) => Some(o.clone()),
            _ => None,
        }
    }

    /// How detected text becomes mask rectangles, with the chosen margin.
    fn map_options(&self) -> MapOptions {
        MapOptions::default().with_padding_percent(self.settings.mask_padding_percent)
    }

    /// Write the settings file when a value differs from what it holds.
    fn save_settings(&mut self) {
        if self.settings == self.saved_settings {
            return;
        }
        // Also after a failure: do not try again on every frame.
        self.saved_settings = self.settings.clone();
        if let Some(path) = Settings::default_path()
            && let Err(e) = self.settings.save(&path)
        {
            self.status = format!("設定を保存できませんでした: {e}");
        }
    }

    // ------------------------------------------------------------- adding

    fn push_item(
        &mut self,
        ctx: &egui::Context,
        name: String,
        source: Option<PathBuf>,
        content: Content,
    ) {
        let id = self.next_id;
        self.next_id += 1;
        let mut item = Item {
            id,
            name,
            source,
            content,
        };
        if let Content::Text(t) = &mut item.content {
            t.refresh(&self.engine, &self.profile);
        }
        self.items.push(item);
        self.history.rebase();
        let idx = self.items.len() - 1;
        self.select(idx);
        if self.items[idx].kind() == Kind::Image {
            self.detect_image(ctx, idx);
        }
    }

    fn add_path(&mut self, ctx: &egui::Context, path: &Path) {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("file")
            .to_string();
        match kind_of(path) {
            Some(Kind::Image) => match imaging::load_oriented(path) {
                Ok(img) => self.push_item(
                    ctx,
                    name,
                    Some(path.to_owned()),
                    Content::Image(ImageItem::new(img)),
                ),
                Err(e) => self.status = format!("{name}: 画像を開けません: {e}"),
            },
            Some(Kind::Video) => {
                let Some(ff) = self.ffmpeg.clone() else {
                    self.status =
                        "動画には ffmpeg が必要です (同梱版を使うか PATH に追加してください)"
                            .into();
                    return;
                };
                match ffmpeg::probe(&ff, path) {
                    Ok(info) => {
                        let item = VideoItem {
                            path: path.to_owned(),
                            info,
                            frame: 0,
                            preview: None,
                            texture: None,
                            manual: Vec::new(),
                            scan: None,
                            scanning: false,
                            settled: std::time::Instant::now(),
                            report: None,
                            checked: None,
                            output: None,
                            error: None,
                        };
                        self.push_item(
                            ctx,
                            name,
                            Some(path.to_owned()),
                            Content::Video(Box::new(item)),
                        );
                    }
                    Err(e) => self.status = format!("{name}: {e}"),
                }
            }
            _ => match std::fs::read(path) {
                Ok(bytes) => match String::from_utf8(bytes) {
                    Ok(text) => self.push_item(
                        ctx,
                        name,
                        Some(path.to_owned()),
                        Content::Text(TextItem::new(text)),
                    ),
                    Err(_) => self.status = format!("{name}: 対応していない形式です"),
                },
                Err(e) => self.status = format!("{name}: {e}"),
            },
        }
    }

    fn undo(&mut self) {
        if let Some(s) = self.history.undo() {
            self.restore(s);
            self.status = "元に戻しました".into();
        }
    }

    fn redo(&mut self) {
        if let Some(s) = self.history.redo() {
            self.restore(s);
            self.status = "やり直しました".into();
        }
    }

    fn restore(&mut self, s: Snapshot) {
        s.apply(
            &mut self.profile,
            &mut self.settings.mask_padding_percent,
            &mut self.items,
        );
        for item in &mut self.items {
            match &mut item.content {
                Content::Text(t) => t.refresh(&self.engine, &self.profile),
                Content::Image(_) | Content::Video(_) => {}
            }
        }
        // Images added after the snapshot was taken, hints and video frames.
        self.padding_changed();
        self.selected_mask = None;
        self.drag_start = None;
    }

    /// Keyboard shortcuts. Ctrl is Cmd on macOS.
    /// While a text field has focus, Ctrl+Z / Ctrl+C / Delete belong to the
    /// text field (it has its own undo), so only Ctrl+S / Ctrl+O apply.
    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, KeyboardShortcut, Modifiers};
        let sc = |m: Modifiers, k: Key| KeyboardShortcut::new(m, k);
        let text_focused = ctx.memory(|m| m.focused().is_some());
        let (open, save) = ctx.input_mut(|i| {
            (
                i.consume_shortcut(&sc(Modifiers::COMMAND, Key::O)),
                i.consume_shortcut(&sc(Modifiers::COMMAND, Key::S)),
            )
        });
        if open && let Some(files) = rfd::FileDialog::new().pick_files() {
            for f in files {
                self.add_path(ctx, &f);
            }
        }
        if save {
            self.shortcut_save = true;
        }
        if text_focused {
            return;
        }
        let (redo, undo, copy, escape, next, prev) = ctx.input_mut(|i| {
            // Redo first: Ctrl+Z would also match Ctrl+Shift+Z.
            let redo = i.consume_shortcut(&sc(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z))
                || i.consume_shortcut(&sc(Modifiers::COMMAND, Key::Y));
            let undo = i.consume_shortcut(&sc(Modifiers::COMMAND, Key::Z));
            let copy = i.consume_shortcut(&sc(Modifiers::COMMAND, Key::C));
            let escape = i.key_pressed(Key::Escape);
            let next = i.consume_shortcut(&sc(Modifiers::COMMAND, Key::ArrowDown));
            let prev = i.consume_shortcut(&sc(Modifiers::COMMAND, Key::ArrowUp));
            (redo, undo, copy, escape, next, prev)
        });
        if redo {
            self.redo();
        } else if undo {
            self.undo();
        }
        if copy {
            self.shortcut_copy = true;
        }
        if escape {
            self.selected_mask = None;
            self.drag_start = None;
        }
        if !self.items.is_empty() {
            let n = self.items.len();
            let cur = self.selected.unwrap_or(0).min(n - 1);
            if next {
                self.select((cur + 1).min(n - 1));
            } else if prev {
                self.select(cur.saturating_sub(1));
            }
        }
    }

    fn handle_input(&mut self, ctx: &egui::Context) {
        let (dropped, events, paste_key) = ctx.input(|i| {
            (
                i.raw.dropped_files.clone(),
                i.events.clone(),
                i.events.iter().any(|e| {
                    matches!(e, egui::Event::Key { key: egui::Key::V, pressed: true, modifiers, .. } if modifiers.command)
                }),
            )
        });
        for f in dropped {
            let p = f.path().to_path_buf();
            if !p.as_os_str().is_empty() {
                self.add_path(ctx, &p);
            }
        }
        let text_focused = ctx.memory(|m| m.focused().is_some());
        let mut wants_paste = paste_key
            || events
                .iter()
                .any(|e| matches!(e, egui::Event::Paste(_) | egui::Event::PasteImage(_)));
        if text_focused {
            // A text field consumes the paste itself.
            wants_paste = false;
        }
        if !wants_paste {
            return;
        }
        // 1. Files copied in Explorer / Finder.
        if let Ok(mut cb) = arboard::Clipboard::new()
            && let Ok(files) = cb.get().file_list()
            && !files.is_empty()
        {
            for f in files {
                self.add_path(ctx, &f);
            }
            return;
        }
        // 2. Image or text pasted.
        for e in &events {
            match e {
                egui::Event::PasteImage(img) => {
                    let [w, h] = img.resolution();
                    let mut rgba = RgbaImage::new(w as u32, h as u32);
                    for (p, c) in rgba.pixels_mut().zip(img.pixels().iter()) {
                        let [r, g, b, a] = c.to_srgba_unmultiplied();
                        *p = image::Rgba([r, g, b, a]);
                    }
                    let name = format!("clipboard-{}.png", self.next_id);
                    self.push_item(
                        ctx,
                        name,
                        None,
                        Content::Image(ImageItem::new(DynamicImage::ImageRgba8(rgba))),
                    );
                    return;
                }
                egui::Event::Paste(text) => {
                    let name = format!("clipboard-{}.txt", self.next_id);
                    self.push_item(ctx, name, None, Content::Text(TextItem::new(text.clone())));
                    return;
                }
                _ => {}
            }
        }
        // 3. Some platforms do not send PasteImage: ask arboard directly.
        if let Ok(mut cb) = arboard::Clipboard::new()
            && let Ok(img) = cb.get_image()
            && let Some(rgba) =
                RgbaImage::from_raw(img.width as u32, img.height as u32, img.bytes.into_owned())
        {
            let name = format!("clipboard-{}.png", self.next_id);
            self.push_item(
                ctx,
                name,
                None,
                Content::Image(ImageItem::new(DynamicImage::ImageRgba8(rgba))),
            );
        }
    }

    fn select(&mut self, idx: usize) {
        self.selected = Some(idx);
        self.selected_mask = None;
        self.drag_start = None;
        self.live_open = false;
    }

    // ---------------------------------------------------------- background

    fn poll_tasks(&mut self, ctx: &egui::Context) {
        while let Ok(r) = self.tasks.rx.try_recv() {
            match r {
                TaskResult::OcrLoaded(Ok(o)) => {
                    self.ocr = OcrState::Ready(o);
                    // Detect images that were added while loading.
                    for i in 0..self.items.len() {
                        if let Content::Image(im) = &self.items[i].content
                            && im.lines.is_none()
                            && !im.detecting
                        {
                            self.detect_image(ctx, i);
                        }
                    }
                }
                TaskResult::OcrLoaded(Err(e)) => self.ocr = OcrState::Failed(e),
                TaskResult::ImageLines { item_id, lines } => {
                    let map = self.map_options();
                    let (engine, profile) = (&self.engine, &self.profile);
                    if let Some(item) = self.items.iter_mut().find(|i| i.id == item_id)
                        && let Content::Image(im) = &mut item.content
                    {
                        im.detecting = false;
                        match lines {
                            Ok(l) => {
                                im.lines = Some(l);
                                im.rescan(engine, profile, map);
                                im.refresh_hints(engine, map);
                                self.history.rebase();
                                let n = im.masks.iter().filter(|m| m.auto).count();
                                self.status =
                                    format!("{}: {} 箇所を自動検出しました", item.name, n);
                            }
                            Err(e) => self.status = format!("OCR に失敗しました: {e}"),
                        }
                    }
                }
                TaskResult::FrameLines {
                    item_id,
                    frame,
                    lines,
                } => {
                    let map = self.map_options();
                    if let Some(item) = self.items.iter_mut().find(|i| i.id == item_id)
                        && let Content::Video(v) = &mut item.content
                    {
                        v.scanning = false;
                        // A frame that cannot be read is shown without
                        // detections; do not try it again and again.
                        let lines = lines.unwrap_or_else(|e| {
                            self.status = format!("OCR に失敗しました: {e}");
                            Vec::new()
                        });
                        v.scan = Some(FrameScan::new(
                            frame,
                            lines,
                            &self.engine,
                            &self.profile,
                            map,
                        ));
                    }
                }
                TaskResult::VideoDone {
                    item_id,
                    output,
                    check_only,
                    result,
                } => {
                    self.video_run = None;
                    if let Some(item) = self.items.iter_mut().find(|i| i.id == item_id)
                        && let Content::Video(v) = &mut item.content
                    {
                        match result {
                            Ok(rep) if check_only => {
                                self.status = if rep.leaks_found.is_empty() {
                                    format!("{}: 検証OK", item.name)
                                } else {
                                    format!(
                                        "{}: {} フレームで隠すべき文字が見えています",
                                        item.name,
                                        rep.leaks_found.len()
                                    )
                                };
                                v.checked = Some(*rep);
                                v.error = None;
                            }
                            Ok(rep) => {
                                self.status = format!("動画を書き出しました: {}", output.display());
                                v.report = Some(*rep);
                                v.output = Some(output);
                                v.error = None;
                            }
                            Err(e) => {
                                self.status = format!("動画の処理に失敗しました: {e}");
                                v.error = Some(e);
                            }
                        }
                    }
                }
            }
        }
    }

    fn detect_image(&mut self, ctx: &egui::Context, idx: usize) {
        let Some(ocr) = self.ocr() else { return };
        let id = self.items[idx].id;
        if let Content::Image(im) = &mut self.items[idx].content {
            im.detecting = true;
            let rgb = DynamicImage::ImageRgba8(im.image.clone()).to_rgb8();
            self.tasks.detect_image(ctx.clone(), ocr, id, rgb);
        }
    }

    /// The rules or profiles themselves changed.
    fn engine_changed(&mut self) {
        let map = self.map_options();
        for item in &mut self.items {
            match &mut item.content {
                Content::Image(im) => im.refresh_hints(&self.engine, map),
                Content::Video(v) => {
                    if let Some(s) = &mut v.scan {
                        s.refresh_hints(&self.engine, map);
                    }
                }
                Content::Text(_) => {}
            }
        }
        self.profile_changed();
    }

    fn profile_changed(&mut self) {
        let map = self.map_options();
        self.live.rules_changed(&self.engine, &self.profile, map);
        for item in &mut self.items {
            match &mut item.content {
                Content::Text(t) => t.refresh(&self.engine, &self.profile),
                Content::Image(im) => im.rescan(&self.engine, &self.profile, map),
                Content::Video(v) => {
                    if let Some(s) = &mut v.scan {
                        s.rescan(&self.engine, &self.profile, map);
                    }
                }
            }
        }
    }

    fn padding_changed(&mut self) {
        let map = self.map_options();
        for item in &mut self.items {
            match &mut item.content {
                Content::Image(im) => im.repad(map),
                Content::Video(v) => {
                    if let Some(s) = &mut v.scan {
                        s.rescan(&self.engine, &self.profile, map);
                        hints::repad(&mut s.hints, map);
                    }
                }
                Content::Text(_) => {}
            }
        }
    }

    // ------------------------------------------------------------------ UI

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(self.history.can_undo(), egui::Button::new("↶"))
                .on_hover_text("元に戻す (Ctrl+Z)")
                .clicked()
            {
                self.undo();
            }
            if ui
                .add_enabled(self.history.can_redo(), egui::Button::new("↷"))
                .on_hover_text("やり直す (Ctrl+Y / Ctrl+Shift+Z)")
                .clicked()
            {
                self.redo();
            }
            ui.separator();
            ui.strong("プロファイル");
            let mut changed = false;
            let current = self.profile.id.clone();
            let open = self
                .selected
                .and_then(|i| self.items.get(i))
                .map(|i| i.summary())
                .unwrap_or_default();
            egui::ComboBox::from_id_salt("profile")
                .selected_text(&self.profile.name)
                .width(240.0)
                .show_ui(ui, |ui| {
                    for (i, p) in self.engine.profiles.clone().into_iter().enumerate() {
                        let name = match open.by_mode.get(&i) {
                            Some(n) => format!("{}  (+{n} 箇所)", p.name),
                            None => p.name.clone(),
                        };
                        let resp = ui
                            .selectable_label(p.id == current, name)
                            .on_hover_text(&p.description);
                        if resp.hovered() {
                            self.highlight = Highlight::Mode(i);
                        }
                        if resp.clicked() {
                            self.profile = p;
                            changed = true;
                        }
                    }
                });
            ui.separator();
            ui.strong("隠す種類");
            for c in Class::ALL {
                let mut on = self.profile.classes.contains(&c);
                let color = Color32::from_rgb(
                    c.outline_color()[0],
                    c.outline_color()[1],
                    c.outline_color()[2],
                );
                let resp = ui.checkbox(&mut on, egui::RichText::new(c.label_ja()).color(color));
                if resp.hovered() {
                    self.highlight = Highlight::Class(c);
                }
                if resp.changed() {
                    if on {
                        self.profile.classes.insert(c);
                    } else {
                        self.profile.classes.remove(&c);
                    }
                    changed = true;
                }
            }
            let all_text = ui
                .checkbox(
                    &mut self.profile.mask_all_text,
                    egui::RichText::new("すべての文字を隠す").strong(),
                )
                .on_hover_text(
                    "OCR で見つかった文字をすべて隠します。チャットやメール一覧のように、\n\
                     名前やメッセージをルールでは見分けられない画面向けです。",
                );
            if all_text.hovered() {
                self.highlight = Highlight::AllText;
            }
            changed |= all_text.changed();
            ui.separator();
            egui::ComboBox::from_id_salt("text_style")
                .selected_text(match self.profile.text_style {
                    TextStyle::Label => "テキスト: ラベル",
                    TextStyle::Fill => "テキスト: ****",
                    TextStyle::Pseudonym => "テキスト: 仮名",
                })
                .show_ui(ui, |ui| {
                    for (s, l) in [
                        (TextStyle::Label, "ラベル [SECRET:種類]"),
                        (TextStyle::Fill, "伏せ字 ****"),
                        (TextStyle::Pseudonym, "仮名 <PERSONAL:email#1>"),
                    ] {
                        changed |= ui
                            .selectable_value(&mut self.profile.text_style, s, l)
                            .changed();
                    }
                });
            egui::ComboBox::from_id_salt("image_style")
                .selected_text(match self.profile.image_style {
                    ImageStyle::Solid => "画像: 塗りつぶし",
                    ImageStyle::Mosaic => "画像: モザイク",
                })
                .show_ui(ui, |ui| {
                    changed |= ui
                        .selectable_value(
                            &mut self.profile.image_style,
                            ImageStyle::Solid,
                            "塗りつぶし (推奨)",
                        )
                        .changed();
                    changed |= ui
                        .selectable_value(
                            &mut self.profile.image_style,
                            ImageStyle::Mosaic,
                            "粗いモザイク (シークレットは常に塗りつぶし)",
                        )
                        .changed();
                });
            if changed {
                self.profile_changed();
            }
            ui.separator();
            ui.label("余白");
            if ui
                .add(
                    egui::Slider::new(
                        &mut self.settings.mask_padding_percent,
                        0..=MAX_PADDING_PERCENT,
                    )
                    .suffix("%"),
                )
                .on_hover_text(format!(
                    "自動検出した文字とマスクの縁の間隔です。\n\
                     文字の高さに対する割合で、既定は {DEFAULT_PADDING_PERCENT}% です。\n\
                     動画には次の書き出しから、ライブ共有にはすぐに反映されます。\n\
                     小さくすると文字の端が見えることがあります。\n\
                     値は次回の起動時にも引き継ぎます。",
                ))
                .changed()
            {
                self.padding_changed();
            }
        });
    }

    fn rules_panel(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        egui::CollapsingHeader::new("検出ルール")
            .default_open(false)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(260.0)
                    .show(ui, |ui| {
                        for c in Class::ALL {
                            ui.label(egui::RichText::new(c.label_ja()).strong());
                            for r in self.engine.rules.iter().filter(|r| r.class == c) {
                                let mut on = self.profile.is_active(r);
                                if ui
                                    .checkbox(&mut on, r.name.as_ref())
                                    .on_hover_text(r.id.as_ref())
                                    .changed()
                                {
                                    let id = r.id.to_string();
                                    if on {
                                        self.profile.disable_rules.remove(&id);
                                        if !(r.default_enabled
                                            && self.profile.classes.contains(&r.class))
                                        {
                                            self.profile.enable_rules.insert(id);
                                        }
                                    } else {
                                        self.profile.enable_rules.remove(&id);
                                        self.profile.disable_rules.insert(id);
                                    }
                                    changed = true;
                                }
                            }
                        }
                    });
                ui.separator();
                ui.label(egui::RichText::new("常に隠す語句").strong())
                    .on_hover_text("自分や家族の名前・ふりがな・住所・会社名など。どのプロファイルでも必ず隠します。");
                ui.small("1行に1つ (自分の名前・フリガナ・住所・会社名など)");
                ui.add(
                    egui::TextEdit::multiline(&mut self.always_mask_text)
                        .desired_rows(4)
                        .hint_text("山田 太郎\nヤマダ タロウ\n○○市△△町"),
                );
                if ui.button("保存して反映").clicked() {
                    self.save_always_mask();
                }
                ui.separator();
                if let Some(p) = &self.config_path {
                    ui.small(format!(
                        "独自ルール (会員IDなど) は設定ファイルに追加できます:\n{}",
                        p.display()
                    ));
                    if ui.small_button("設定ファイルを作成/再読み込み").clicked() {
                        self.reload_config();
                    }
                }
                if let Some(e) = &self.config_error {
                    ui.colored_label(Color32::RED, e);
                }
            });
        if changed {
            self.profile_changed();
        }
    }

    fn save_always_mask(&mut self) {
        let words = AlwaysMask::parse(&self.always_mask_text);
        if let Some(path) = AlwaysMask::default_path()
            && let Err(e) = AlwaysMask::save(&path, &self.always_mask_text)
        {
            self.config_error = Some(format!("保存できませんでした: {e}"));
            return;
        }
        self.engine.set_always_mask(&words);
        self.status = format!("常に隠す語句を {} 件反映しました", words.len());
        self.engine_changed();
    }

    fn reload_config(&mut self) {
        let Some(path) = self.config_path.clone() else {
            return;
        };
        if !path.exists() {
            let _ = UserConfig::default().save(&path);
            let example = include_str!("../../../examples/config.toml");
            let _ = std::fs::write(&path, example);
        }
        match Engine::load(Some(&path)) {
            Ok(e) => {
                self.engine = e;
                self.config_error = None;
                self.status = format!("設定を読み込みました: {}", path.display());
                self.engine_changed();
            }
            Err(e) => self.config_error = Some(e.to_string()),
        }
    }

    fn file_list(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("＋ ファイルを追加").clicked()
                && let Some(files) = rfd::FileDialog::new().pick_files()
            {
                for f in files {
                    self.add_path(ui.ctx(), &f);
                }
            }
        });
        ui.small("ドラッグ＆ドロップ / Ctrl+V でも追加できます");
        let live = if self.live.is_running() {
            "🖥 ライブマスク (表示中)"
        } else {
            "🖥 画面共有のライブマスク"
        };
        if ui
            .selectable_label(self.live_open, live)
            .on_hover_text("会議で共有する画面の機密を、その場で隠します")
            .clicked()
        {
            self.live_open = true;
        }
        ui.separator();
        let mut remove = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (i, item) in self.items.iter().enumerate() {
                let icon = match item.kind() {
                    Kind::Text => "📄",
                    Kind::Image => "🖼",
                    Kind::Video => "🎞",
                };
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(
                            self.selected == Some(i) && !self.live_open,
                            format!("{icon} {}", item.name),
                        )
                        .clicked()
                    {
                        self.selected = Some(i);
                        self.selected_mask = None;
                        self.live_open = false;
                    }
                    if ui.small_button("✖").on_hover_text("一覧から外す").clicked() {
                        remove = Some(i);
                    }
                });
            }
        });
        if let Some(i) = remove {
            if self
                .video_run
                .as_ref()
                .is_some_and(|r| r.item_id == self.items[i].id)
            {
                self.status = "処理中の動画は外せません".into();
            } else {
                self.items.remove(i);
                self.selected = None;
                self.history.rebase();
            }
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            match &self.ocr {
                OcrState::Loading => ui.label("OCR: 読み込み中…"),
                OcrState::Ready(_) => ui.label("OCR: 準備完了"),
                OcrState::Failed(e) => ui
                    .colored_label(Color32::from_rgb(200, 80, 0), "OCR: モデルなし")
                    .on_hover_text(e),
            };
            ui.separator();
            match &self.ffmpeg {
                Some(p) => ui
                    .label("ffmpeg: OK")
                    .on_hover_text(p.display().to_string()),
                None => ui.colored_label(
                    Color32::from_rgb(200, 80, 0),
                    "ffmpeg: なし (動画は使えません)",
                ),
            };
            ui.separator();
            ui.label(format!(
                "性能: {:?} ({} コア / {} GB)",
                self.caps.tier, self.caps.logical_cores, self.caps.total_memory_gb
            ));
            ui.separator();
            ui.label(&self.status);
        });
    }

    fn editor(&mut self, ui: &mut egui::Ui) {
        if self.live_open {
            let ocr = self.ocr().map(|o| o as Arc<dyn TextLocator>);
            self.live.ui(
                ui,
                ocr,
                &self.engine,
                &mut self.profile,
                self.caps.live_mode,
                self.caps.live_fps,
            );
            return;
        }
        let Some(idx) = self.selected.filter(|&i| i < self.items.len()) else {
            ui.centered_and_justified(|ui| {
                ui.heading(
                    "ここにファイルをドロップ、または Ctrl+V で画像・ファイル・テキストを貼り付け",
                );
            });
            return;
        };
        match self.items[idx].kind() {
            Kind::Text => self.text_editor(ui, idx),
            Kind::Image => self.image_editor(ui, idx),
            Kind::Video => self.video_editor(ui, idx),
        }
    }

    fn text_editor(&mut self, ui: &mut egui::Ui, idx: usize) {
        let sc_save = std::mem::take(&mut self.shortcut_save);
        let sc_copy = std::mem::take(&mut self.shortcut_copy);
        let item = &mut self.items[idx];
        let out_name = item.default_output("txt");
        let Content::Text(t) = &mut item.content else {
            return;
        };
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label(format!("{} 件検出", t.findings.len()));
            if ui.button("マスク後をコピー").clicked() || sc_copy {
                ui.ctx().copy_text(t.masked.clone());
                self.status = "マスク後のテキストをコピーしました".into();
            }
            if (ui.button("保存…").clicked() || sc_save)
                && let Some(p) = rfd::FileDialog::new().set_file_name(&out_name).save_file()
            {
                self.status = match std::fs::write(&p, &t.masked) {
                    Ok(()) => format!("保存しました: {}", p.display()),
                    Err(e) => format!("保存できません: {e}"),
                };
            }
        });
        let clicked = hints::legend(
            ui,
            &t.summary,
            &mut self.settings.show_hints,
            &mut self.highlight,
        );
        ui.columns(2, |cols| {
            cols[0].label("元のテキスト (編集可)");
            egui::ScrollArea::vertical()
                .id_salt("orig")
                .show(&mut cols[0], |ui| {
                    let out = egui::TextEdit::multiline(&mut t.original)
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .show(ui);
                    let resp = out.response.response;
                    changed = resp.changed();
                    if changed {
                        t.refresh(&self.engine, &self.profile);
                    }
                    let open: &[_] = if self.settings.show_hints {
                        &t.hints
                    } else {
                        &[]
                    };
                    hints::paint_text(
                        &ui.painter().with_clip_rect(out.text_clip_rect),
                        &out.galley,
                        out.galley_pos,
                        &t.original,
                        &t.findings,
                        open,
                        self.highlight,
                    );
                    if let Some(p) = resp.hover_pos()
                        && let Some(h) = hints::text_hint_at(&out.galley, out.galley_pos, open, p)
                    {
                        resp.on_hover_ui_at_pointer(|ui| {
                            hints::tooltip(ui, &h.info, &self.engine, None)
                        });
                    }
                });
            cols[1].label("マスク後");
            egui::ScrollArea::vertical()
                .id_salt("masked")
                .show(&mut cols[1], |ui| {
                    let mut m = t.masked.as_str();
                    ui.add(
                        egui::TextEdit::multiline(&mut m)
                            .code_editor()
                            .desired_width(f32::INFINITY),
                    );
                });
        });
        if let Some(c) = clicked {
            let ids = t.summary.by_class[&c].1.clone();
            self.enable_hinted(idx, c, &ids);
        }
    }

    /// Also hide the hints of one class (a click on its legend entry).
    fn enable_hinted(&mut self, idx: usize, class: Class, rules: &BTreeSet<Arc<str>>) {
        let label = hints::short_label(class);
        if hints::enable(&mut self.profile, &self.engine, class, rules) {
            self.profile_changed();
            self.status = format!("{label}も隠すようにしました (Ctrl+Z で戻せます)");
            return;
        }
        // The class is on already: hide the remaining places one by one.
        if let Content::Image(im) = &mut self.items[idx].content {
            let add: Vec<ImageMask> = im
                .open_hints()
                .filter(|h| h.info.class == class)
                .map(ImageMask::from_hint)
                .collect();
            self.status = format!("{} 箇所を個別に隠しました (Ctrl+Z で戻せます)", add.len());
            im.masks.extend(add);
        } else {
            self.status = format!(
                "{label}はすでに隠す設定です。残りは破線の上で右クリックするか、\
                 「とにかく全部隠す」を選ぶと隠せます"
            );
        }
    }

    fn mask_ops(&self, im: &ImageItem) -> Vec<MaskOp> {
        im.masks
            .iter()
            .filter(|m| m.enabled)
            .map(|m| MaskOp {
                rect: m.rect,
                class: m.class,
                style: self.profile.image_style_for(m.class),
            })
            .collect()
    }

    fn masked_image(&self, im: &ImageItem) -> RgbaImage {
        let mut out = im.image.clone();
        imaging::apply_masks_rgba(&mut out, &self.mask_ops(im));
        out
    }

    fn image_editor(&mut self, ui: &mut egui::Ui, idx: usize) {
        let ctx = ui.ctx().clone();
        let out_name = self.items[idx].default_output("png");
        let ocr_ready = self.ocr().is_some();
        // Toolbar.
        let mut redetect = false;
        let mut save = false;
        let mut copy = false;
        ui.horizontal(|ui| {
            let Content::Image(im) = &self.items[idx].content else {
                return;
            };
            if im.detecting {
                ui.spinner();
                ui.label("自動検出中…");
            } else if ui
                .add_enabled(ocr_ready, egui::Button::new("自動検出をやり直す"))
                .clicked()
            {
                redetect = true;
            }
            ui.separator();
            ui.checkbox(&mut self.preview_masked, "仕上がりを表示");
            ui.separator();
            ui.label("手動マスクの種類:");
            egui::ComboBox::from_id_salt("manual_class")
                .selected_text(self.manual_class.label_ja())
                .show_ui(ui, |ui| {
                    for c in Class::ALL {
                        ui.selectable_value(&mut self.manual_class, c, c.label_ja());
                    }
                });
            ui.separator();
            save = ui.button("保存 (メタデータ除去)…").clicked();
            copy = ui.button("コピー").clicked();
        });
        ui.small("ドラッグで手動マスクを追加 / クリックで選択 / Delete で削除 / 右クリックで有効・無効 (破線の上ならそこだけ隠す) / Ctrl+Z 元に戻す / Ctrl+Y やり直す / Ctrl+S 保存 / Ctrl+C コピー");
        save |= std::mem::take(&mut self.shortcut_save);
        copy |= std::mem::take(&mut self.shortcut_copy);
        if redetect {
            self.detect_image(&ctx, idx);
        }
        let summary = self.items[idx].summary();
        if let Some(c) = hints::legend(
            ui,
            &summary,
            &mut self.settings.show_hints,
            &mut self.highlight,
        ) {
            self.enable_hinted(idx, c, &summary.by_class[&c].1);
        }
        if save || copy {
            let Content::Image(im) = &self.items[idx].content else {
                return;
            };
            let out = self.masked_image(im);
            if save {
                if let Some(p) = rfd::FileDialog::new()
                    .set_file_name(&out_name)
                    .add_filter("PNG", &["png"])
                    .add_filter("JPEG", &["jpg", "jpeg"])
                    .add_filter("WebP", &["webp"])
                    .save_file()
                {
                    self.status = match imaging::save_clean(&DynamicImage::ImageRgba8(out), &p) {
                        Ok(()) => format!("保存しました (メタデータなし): {}", p.display()),
                        Err(e) => format!("保存できません: {e}"),
                    };
                }
            } else {
                ctx.copy_image(color_image(&out));
                self.status = "マスク後の画像をコピーしました".into();
            }
        }

        // Texture of the current view. This runs on every mouse move, so the
        // picture is only sent to the GPU when it is another one.
        let shown = {
            let Content::Image(im) = &self.items[idx].content else {
                return;
            };
            self.preview_masked.then(|| self.mask_ops(im))
        };
        let Content::Image(im) = &mut self.items[idx].content else {
            return;
        };
        if im.texture.as_ref().is_none_or(|(of, _)| *of != shown) {
            let color = match &shown {
                Some(ops) => {
                    let mut masked = im.image.clone();
                    imaging::apply_masks_rgba(&mut masked, ops);
                    color_image(&masked)
                }
                None => color_image(&im.image),
            };
            let tex = match im.texture.take() {
                Some((_, mut t)) => {
                    t.set(color, egui::TextureOptions::LINEAR);
                    t
                }
                None => ctx.load_texture("image", color, egui::TextureOptions::LINEAR),
            };
            im.texture = Some((shown, tex));
        }
        let tex = im.texture.as_ref().expect("texture").1.clone();
        let (img_w, img_h) = (im.image.width() as f32, im.image.height() as f32);

        let avail = ui.available_size();
        let scale = (avail.x / img_w).min(avail.y / img_h).min(4.0);
        let (resp, painter) = ui.allocate_painter(
            Vec2::new(img_w * scale, img_h * scale),
            Sense::click_and_drag(),
        );
        let origin = resp.rect.min;
        painter.image(
            tex.id(),
            resp.rect,
            egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
        let to_screen = |r: Rect| {
            egui::Rect::from_min_size(
                origin + Vec2::new(r.x as f32 * scale, r.y as f32 * scale),
                Vec2::new(r.w as f32 * scale, r.h as f32 * scale),
            )
        };
        let to_image = |p: Pos2| ((p.x - origin.x) / scale, (p.y - origin.y) / scale);

        let show_hints = self.settings.show_hints && !self.preview_masked;
        if show_hints {
            if self.highlight == Highlight::AllText {
                let col = hints::class_color(Class::Context);
                for l in im.lines.iter().flatten() {
                    hints::paint_dashed(&painter, to_screen(l.bbox), col, true, true);
                }
            } else {
                for h in im.open_hints() {
                    hints::paint_hint(&painter, to_screen(h.rect), &h.info, self.highlight);
                }
            }
        }
        if !self.preview_masked {
            for (i, m) in im.masks.iter().enumerate() {
                let col = hints::class_color(m.class);
                let r = to_screen(m.rect);
                let width = if self.selected_mask == Some(i) {
                    3.0
                } else {
                    1.5
                };
                if m.enabled {
                    hints::paint_masked(&painter, r, m.class, width);
                } else {
                    painter.rect_stroke(r, 0.0, Stroke::new(width, col), StrokeKind::Outside);
                }
            }
        }

        // Interaction.
        if resp.drag_started()
            && let Some(p) = resp.interact_pointer_pos()
        {
            self.drag_start = Some(p);
        }
        if let (Some(start), Some(cur)) = (self.drag_start, resp.interact_pointer_pos())
            && resp.dragged()
        {
            painter.rect_stroke(
                egui::Rect::from_two_pos(start, cur),
                0.0,
                Stroke::new(2.0, Color32::YELLOW),
                StrokeKind::Outside,
            );
        }
        if resp.drag_stopped()
            && let (Some(start), Some(end)) = (self.drag_start.take(), resp.interact_pointer_pos())
        {
            let (x0, y0) = to_image(start);
            let (x1, y1) = to_image(end);
            let r = Rect::from_corners(x0, y0, x1, y1);
            if r.w >= 3 && r.h >= 3 {
                im.masks.push(ImageMask {
                    rect: r,
                    text: None,
                    class: self.manual_class,
                    label: "手動".into(),
                    auto: false,
                    enabled: true,
                });
                self.selected_mask = Some(im.masks.len() - 1);
            }
        }
        let hit = |p: Pos2, masks: &[ImageMask]| {
            let (x, y) = to_image(p);
            masks
                .iter()
                .rposition(|m| m.rect.contains(x as i32, y as i32))
        };
        let hint_at = |p: Pos2, im: &ImageItem| {
            let (x, y) = to_image(p);
            im.open_hints()
                .filter(|h| h.rect.contains(x as i32, y as i32))
                .last()
                .cloned()
        };
        if resp.clicked()
            && let Some(p) = resp.interact_pointer_pos()
        {
            self.selected_mask = hit(p, &im.masks);
        }
        if resp.secondary_clicked()
            && let Some(p) = resp.interact_pointer_pos()
        {
            if let Some(i) = hit(p, &im.masks) {
                im.masks[i].enabled = !im.masks[i].enabled;
            } else if let Some(h) = hint_at(p, im).filter(|_| show_hints) {
                im.masks.push(ImageMask::from_hint(&h));
            }
        }
        if show_hints
            && let Some(p) = resp.hover_pos()
            && hit(p, &im.masks).is_none()
            && let Some(h) = hint_at(p, im)
        {
            resp.clone().on_hover_ui_at_pointer(|ui| {
                hints::tooltip(ui, &h.info, &self.engine, Some("右クリックでここだけ隠す"))
            });
        }
        if let Some(i) = self.selected_mask
            && i < im.masks.len()
        {
            let m = &im.masks[i];
            resp.clone()
                .on_hover_text(format!("{} / {}", m.class.label_ja(), m.label));
            // Not while typing a number or words into a field.
            let typing = ctx.memory(|m| m.focused().is_some());
            if !typing
                && ctx.input(|inp| {
                    inp.key_pressed(egui::Key::Delete) || inp.key_pressed(egui::Key::Backspace)
                })
            {
                im.masks.remove(i);
                self.selected_mask = None;
            }
        }
    }

    fn video_editor(&mut self, ui: &mut egui::Ui, idx: usize) {
        let ctx = ui.ctx().clone();
        let sc_save = std::mem::take(&mut self.shortcut_save);
        let ffmpeg = self.ffmpeg.clone();
        let running_here = self
            .video_run
            .as_ref()
            .is_some_and(|r| r.item_id == self.items[idx].id);
        let any_running = self.video_run.is_some();
        let item_id = self.items[idx].id;
        let out_name = self.items[idx].default_output("mp4");
        let Content::Video(v) = &mut self.items[idx].content else {
            return;
        };

        ui.horizontal(|ui| {
            ui.label(format!(
                "{}x{}  {:.2} fps  {:.1} 秒  約 {} フレーム",
                v.info.width,
                v.info.height,
                v.info.fps,
                v.info.duration_secs,
                v.frame_count()
            ));
        });

        // Options.
        let mut start = false;
        let mut check = false;
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(!running_here, |ui| {
                ui.checkbox(&mut self.video_options.auto_detect, "OCR で自動検出");
                egui::ComboBox::from_id_salt("video_speed")
                    .selected_text(speed_label(&self.video_options))
                    .show_ui(ui, |ui| {
                        for (every, full, label) in SPEEDS {
                            if ui
                                .selectable_label(speed_label(&self.video_options) == label, label)
                                .clicked()
                            {
                                self.video_options.analyze_every = every;
                                self.video_options.analyzer.full_ocr_on_change = full;
                                // The most careful setting also checks the
                                // encoded file, every frame fully.
                                self.video_options.verify_output_file = full;
                                self.video_options.verify_step = if full { 1 } else { 4 };
                            }
                        }
                    })
                    .response
                    .on_hover_text(
                        "数フレームおきに解析すると速くなります。間のフレームは前後のマスクを\n\
                         引き継いで広めに隠し、書き出し後の再検証で全フレームを確認します。",
                    );
                ui.checkbox(&mut self.video_options.verify, "書き出し後に再検証")
                    .on_hover_text(
                        "切ると速く書き出せます。あとで書き出した動画を追加して\n\
                         「検証だけ実行」すれば、剥がれがないか確認できます。",
                    );
                ui.checkbox(&mut self.video_options.keep_audio, "音声を残す");
                ui.add(
                    egui::DragValue::new(&mut self.video_options.temporal_pad)
                        .range(0..=30)
                        .prefix("前後 ")
                        .suffix(" フレームも隠す"),
                );
            });
            start = ui
                .add_enabled(
                    !any_running && ffmpeg.is_some(),
                    egui::Button::new("▶ 書き出し…"),
                )
                .on_hover_text("Ctrl+S")
                .clicked()
                || (sc_save && !any_running && ffmpeg.is_some());
            check = ui
                .add_enabled(
                    !any_running && ffmpeg.is_some(),
                    egui::Button::new("🔍 検証だけ実行"),
                )
                .on_hover_text(
                    "この動画 (書き出し済みのものなど) を書き換えずに調べて、\n\
                     隠すべき文字が見えているフレームを一覧にします。",
                )
                .clicked();
        });

        // Progress.
        if let Some(run) = &self.video_run
            && run.item_id == item_id
        {
            let p = *run.progress.lock().unwrap();
            ui.horizontal(|ui| {
                if let Some(p) = p {
                    let stage = match p.stage {
                        Stage::Analyze => "解析".to_string(),
                        Stage::Render(r) => format!("書き出し ({} 回目)", r + 1),
                        Stage::Verify(r) => format!("再検証 ({} 回目)", r + 1),
                    };
                    let f = p.frame as f32 / p.total.max(1) as f32;
                    ui.add(
                        egui::ProgressBar::new(f)
                            .text(format!("{stage} {}/{}", p.frame, p.total))
                            .desired_width(400.0),
                    );
                } else {
                    ui.spinner();
                }
                if ui.button("中止").clicked() {
                    run.cancel.store(true, Ordering::Relaxed);
                }
            });
        }
        if let Some(rep) = &v.checked {
            if rep.leaks_found.is_empty() {
                ui.colored_label(
                    Color32::from_rgb(42, 157, 143),
                    format!(
                        "検証OK: {} フレームに隠すべき文字は見つかりませんでした",
                        rep.frames
                    ),
                );
            } else {
                ui.colored_label(
                    Color32::RED,
                    format!(
                        "要確認: {} フレームで隠すべき文字が見えています。クリックでそのフレームへ移動:",
                        rep.leaks_found.len()
                    ),
                );
                ui.horizontal_wrapped(|ui| {
                    for &f in rep.leaks_found.iter().take(200) {
                        let t = f as f64 / rep.fps.max(1.0);
                        if ui.small_button(format!("{t:.2}s")).clicked() {
                            v.frame = f;
                        }
                    }
                });
            }
        }
        if let Some(rep) = &v.report {
            let fixed = rep.leak_frames_fixed.len();
            ui.label(format!(
                "結果: {} フレーム / 全体OCR {}・部分OCR {}・再利用 {} / 再検証 {} 回{} / 追従ロスト {} / 全面マスク {}",
                rep.frames,
                rep.full_ocr_frames,
                rep.partial_ocr_frames,
                rep.reused_frames,
                rep.verify_rounds,
                if fixed > 0 { format!(" (取りこぼし {fixed} フレームを自動修正)") } else { String::new() },
                rep.lost_track_frames.len(),
                rep.full_frame_masked.len()
            ));
        }
        if let Some(e) = &v.error {
            ui.colored_label(Color32::RED, e);
        }
        ui.separator();

        // Frame slider and preview.
        let total = v.frame_count().max(1);
        ui.horizontal(|ui| {
            ui.label("フレーム");
            ui.add(egui::Slider::new(&mut v.frame, 0..=total - 1));
        });
        if v.preview.as_ref().map(|(f, _)| *f) != Some(v.frame)
            && let Some(ff) = &ffmpeg
        {
            let t = v.frame as f64 / v.info.fps.max(1.0);
            if let Ok(img) = ffmpeg::grab_frame(ff, &v.path, &v.info, t) {
                let img = DynamicImage::ImageRgb8(img).to_rgba8();
                let color = color_image(&img);
                match &mut v.texture {
                    Some(t) => t.set(color, egui::TextureOptions::LINEAR),
                    None => {
                        v.texture =
                            Some(ctx.load_texture("video", color, egui::TextureOptions::LINEAR))
                    }
                }
                v.preview = Some((v.frame, img));
                v.settled = std::time::Instant::now();
            }
        }
        // Read the frame on display once the slider has rested for a moment.
        // Not while a job runs: it needs the CPU / GPU itself.
        if self.video_options.auto_detect
            && !any_running
            && !v.scanning
            && v.current_scan().is_none()
            && let OcrState::Ready(ocr) = &self.ocr
            && let Some((frame, img)) = &v.preview
        {
            let rest = std::time::Duration::from_millis(400);
            let waited = v.settled.elapsed();
            if waited < rest {
                ctx.request_repaint_after(rest - waited);
            } else {
                let rgb = DynamicImage::ImageRgba8(img.clone()).to_rgb8();
                self.tasks
                    .detect_frame(ctx.clone(), ocr.clone(), item_id, *frame, rgb);
                v.scanning = true;
            }
        }
        let summary = v.summary();
        let clicked = hints::legend(
            ui,
            &summary,
            &mut self.settings.show_hints,
            &mut self.highlight,
        );
        ui.horizontal(|ui| {
            if v.scanning {
                ui.spinner();
                ui.small("表示中のフレームを読み取り中…");
            } else if v.current_scan().is_some() {
                ui.small("枠は表示中のフレームでの目安です。書き出し時に全体を解析し直します");
            }
        });
        ui.horizontal(|ui| {
            ui.label(format!("手動マスク {} 件", v.manual.len()));
            ui.small("プレビュー上をドラッグすると、このフレームから最後まで追従する手動マスクを追加します (破線の上で右クリックすると、そこを追加)");
        });
        let mut remove = None;
        for (i, m) in v.manual.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.label(format!("#{}  {:?}", i + 1, m.rect));
                ui.add(egui::DragValue::new(&mut m.start).prefix("開始 "));
                let mut end = if m.end == u64::MAX { total - 1 } else { m.end };
                if ui
                    .add(egui::DragValue::new(&mut end).prefix("終了 "))
                    .changed()
                {
                    m.end = end;
                }
                if ui.small_button("終了=現在").clicked() {
                    m.end = v.frame;
                }
                ui.checkbox(&mut m.track, "追従");
                if ui.small_button("✖").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            v.manual.remove(i);
        }
        if let (Some(tex), Some((_, img))) = (&v.texture, &v.preview) {
            let (iw, ih) = (img.width() as f32, img.height() as f32);
            let avail = ui.available_size();
            let scale = (avail.x / iw).min(avail.y / ih).clamp(0.05, 2.0);
            let (resp, painter) =
                ui.allocate_painter(Vec2::new(iw * scale, ih * scale), Sense::click_and_drag());
            let origin = resp.rect.min;
            painter.image(
                tex.id(),
                resp.rect,
                egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
            let to_screen = |r: Rect| {
                egui::Rect::from_min_size(
                    origin + Vec2::new(r.x as f32 * scale, r.y as f32 * scale),
                    Vec2::new(r.w as f32 * scale, r.h as f32 * scale),
                )
            };
            let mut add = None;
            if self.settings.show_hints {
                let open = v.open_hints();
                if self.highlight == Highlight::AllText {
                    let col = hints::class_color(Class::Context);
                    for l in v.current_scan().into_iter().flat_map(|s| &s.lines) {
                        hints::paint_dashed(&painter, to_screen(l.bbox), col, true, true);
                    }
                } else {
                    for h in &open {
                        hints::paint_hint(&painter, to_screen(h.rect), &h.info, self.highlight);
                    }
                }
                let at = |p: Pos2| open.iter().rfind(|h| to_screen(h.rect).contains(p));
                if let Some(h) = resp.hover_pos().and_then(at) {
                    resp.clone().on_hover_ui_at_pointer(|ui| {
                        let action = "右クリックで、このフレームから最後まで隠す";
                        hints::tooltip(ui, &h.info, &self.engine, Some(action))
                    });
                }
                if resp.secondary_clicked()
                    && let Some(h) = resp.interact_pointer_pos().and_then(at)
                {
                    add = Some(ManualMask {
                        rect: h.rect,
                        class: h.info.class,
                        start: v.frame,
                        end: u64::MAX,
                        track: true,
                    });
                }
            }
            for d in v.current_scan().into_iter().flat_map(|s| &s.masks) {
                hints::paint_masked(&painter, to_screen(d.rect), d.class, 1.5);
            }
            v.manual.extend(add);
            for m in &v.manual {
                if v.frame >= m.start && v.frame <= m.end {
                    hints::paint_masked(&painter, to_screen(m.rect), m.class, 2.0);
                }
            }
            if resp.drag_started() {
                self.drag_start = resp.interact_pointer_pos();
            }
            if let (Some(s), Some(c)) = (self.drag_start, resp.interact_pointer_pos())
                && resp.dragged()
            {
                painter.rect_stroke(
                    egui::Rect::from_two_pos(s, c),
                    0.0,
                    Stroke::new(2.0, Color32::YELLOW),
                    StrokeKind::Outside,
                );
            }
            if resp.drag_stopped()
                && let (Some(s), Some(e)) = (self.drag_start.take(), resp.interact_pointer_pos())
            {
                let to_img = |p: Pos2| ((p.x - origin.x) / scale, (p.y - origin.y) / scale);
                let (x0, y0) = to_img(s);
                let (x1, y1) = to_img(e);
                let r = Rect::from_corners(x0, y0, x1, y1);
                if r.w >= 3 && r.h >= 3 {
                    v.manual.push(ManualMask {
                        rect: r,
                        class: self.manual_class,
                        start: v.frame,
                        end: u64::MAX,
                        track: true,
                    });
                }
            }
        }

        if let Some(c) = clicked {
            self.enable_hinted(idx, c, &summary.by_class[&c].1);
        }
        if check && let Some(ff) = ffmpeg.clone() {
            if self.ocr().is_none() {
                self.status = "OCR モデルが読み込まれていないため検証できません".into();
                return;
            }
            let Content::Video(v) = &self.items[idx].content else {
                return;
            };
            let mut options = self.video_options.clone();
            options.check_only = true;
            options.analyzer.map = self.map_options();
            let run = tasks::start_video(
                &self.tasks,
                ctx.clone(),
                item_id,
                v.path.clone(),
                v.path.clone(),
                ff,
                self.profile.clone(),
                self.engine.scanner(&self.profile),
                self.ocr(),
                Vec::new(),
                options,
            );
            self.video_run = Some(run);
            return;
        }
        if start
            && let Some(ff) = ffmpeg
            && let Some(out) = rfd::FileDialog::new()
                .set_file_name(&out_name)
                .add_filter("MP4", &["mp4"])
                .add_filter("WebM", &["webm"])
                .save_file()
        {
            if self.video_options.auto_detect && self.ocr().is_none() {
                self.status = "OCR モデルが読み込まれていないため自動検出できません".into();
                return;
            }
            let Content::Video(v) = &self.items[idx].content else {
                return;
            };
            let mut options = self.video_options.clone();
            options.analyzer.map = self.map_options();
            let run = tasks::start_video(
                &self.tasks,
                ctx,
                item_id,
                v.path.clone(),
                out,
                ff,
                self.profile.clone(),
                self.engine.scanner(&self.profile),
                self.ocr(),
                v.manual.clone(),
                options,
            );
            self.video_run = Some(run);
        }
    }
}

/// Analysis speed presets: (analyze every N frames, full OCR on change, label).
const SPEEDS: [(u32, bool, &str); 4] = [
    (1, true, "解析: 最も確実 (変化のたびに全体を読む)"),
    (1, false, "解析: 確実 (全フレーム)"),
    (2, false, "解析: 標準 (2フレームおき)"),
    (4, false, "解析: 速い (4フレームおき)"),
];

fn color_image(img: &RgbaImage) -> egui::ColorImage {
    let size = [img.width() as usize, img.height() as usize];
    egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw())
}

/// Colour of a good or bad status text.
pub fn status_color(good: bool) -> Color32 {
    if good {
        Color32::from_rgb(42, 157, 143)
    } else {
        Color32::from_rgb(200, 80, 0)
    }
}

fn speed_label(o: &VideoOptions) -> &'static str {
    SPEEDS
        .iter()
        .find(|(e, f, _)| *e == o.analyze_every.max(1) && *f == o.analyzer.full_ocr_on_change)
        .map(|(_, _, l)| *l)
        .unwrap_or("解析: カスタム")
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.highlight = Highlight::None;
        self.poll_tasks(&ctx);
        self.handle_shortcuts(&ctx);
        self.handle_input(&ctx);
        egui::Panel::top("top").show(ui, |ui| {
            ui.add_space(4.0);
            self.top_bar(ui);
            ui.add_space(4.0);
        });
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        egui::Panel::left("files")
            .default_size(240.0)
            .resizable(true)
            .show(ui, |ui| {
                self.file_list(ui);
                ui.separator();
                self.rules_panel(ui);
            });
        egui::CentralPanel::default().show(ui, |ui| self.editor(ui));
        let map = self.map_options();
        self.live.update(&ctx, &self.engine, &self.profile, map);
        // Flags not used by the current editor must not fire later.
        self.shortcut_save = false;
        self.shortcut_copy = false;
        let gesture = ctx.input(|i| i.pointer.any_down());
        self.history.observe(
            Snapshot::capture(
                &self.profile,
                self.settings.mask_padding_percent,
                &self.items,
            ),
            gesture,
        );
        // Once per drag, not on every step of it.
        if !gesture {
            self.save_settings();
        }
        if self.video_run.is_some() || matches!(self.ocr, OcrState::Loading) {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
}
