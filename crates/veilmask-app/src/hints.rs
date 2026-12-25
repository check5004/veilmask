//! Drawing of hints (see [`veilmask_core::hints`]): thin dashed outlines that
//! never reach the masked output.

use egui::{Color32, Pos2, Shape, Stroke, StrokeKind};
pub use veilmask_core::hints::*;
use veilmask_core::{Class, Engine, Finding};

/// What the pointer is on in the mode controls: matching hints stand out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Highlight {
    #[default]
    None,
    Class(Class),
    Mode(usize),
    AllText,
}

impl Highlight {
    fn matches(self, i: &HintInfo) -> bool {
        match self {
            Highlight::None => false,
            Highlight::Class(c) => i.class == c,
            Highlight::Mode(m) => i.modes.contains(&m),
            Highlight::AllText => true,
        }
    }
}

pub fn class_color(c: Class) -> Color32 {
    let [r, g, b, _] = c.outline_color();
    Color32::from_rgb(r, g, b)
}

/// Class name without the remark in parentheses.
pub fn short_label(c: Class) -> &'static str {
    let l = c.label_ja();
    l.split(" (").next().unwrap_or(l)
}

/// Dashed outline of a place that is not masked.
pub fn paint_hint(painter: &egui::Painter, r: egui::Rect, info: &HintInfo, highlight: Highlight) {
    paint_dashed(
        painter,
        r,
        class_color(info.class),
        highlight.matches(info),
        highlight != Highlight::None,
    );
}

pub fn paint_dashed(painter: &egui::Painter, r: egui::Rect, col: Color32, on: bool, others: bool) {
    let (width, alpha) = match (on, others) {
        (true, _) => (2.0, 1.0),
        (false, false) => (1.25, 0.85),
        (false, true) => (1.0, 0.3),
    };
    if on {
        painter.rect_filled(r, 0.0, col.gamma_multiply(0.18));
    }
    let path: [Pos2; 5] = [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
        r.left_top(),
    ];
    painter.extend(Shape::dashed_line(
        &path,
        Stroke::new(width, col.gamma_multiply(alpha)),
        4.0,
        3.0,
    ));
}

/// Filled box of a place that is masked.
pub fn paint_masked(painter: &egui::Painter, r: egui::Rect, class: Class, width: f32) {
    let col = class_color(class);
    painter.rect_filled(r, 0.0, col.gamma_multiply(0.35));
    painter.rect_stroke(r, 0.0, Stroke::new(width, col), StrokeKind::Outside);
}

pub fn tooltip(ui: &mut egui::Ui, info: &HintInfo, engine: &Engine, action: Option<&str>) {
    ui.colored_label(
        class_color(info.class),
        format!("{} / {}", short_label(info.class), info.label),
    );
    ui.label("今の設定では隠しません。次のモードなら隠れます:");
    for p in info.modes.iter().filter_map(|&m| engine.profiles.get(m)) {
        ui.label(format!("・{}", p.name));
    }
    if let Some(a) = action {
        ui.weak(a);
    }
}

/// Legend under the toolbar. Returns the class whose chip was clicked.
pub fn legend(
    ui: &mut egui::Ui,
    summary: &Summary,
    show: &mut bool,
    highlight: &mut Highlight,
) -> Option<Class> {
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(18.0, 12.0), egui::Sense::hover());
        let c = ui.visuals().text_color();
        ui.painter().rect_filled(r, 0.0, c.gamma_multiply(0.35));
        ui.painter()
            .rect_stroke(r, 0.0, Stroke::new(1.5, c), StrokeKind::Inside);
        ui.label(format!("隠す {}", summary.masked));
        ui.separator();
        ui.checkbox(show, "別のモードなら隠れる場所を破線で表示");
        if !*show {
            return;
        }
        if summary.by_class.is_empty() {
            ui.weak("なし");
        }
        ui.add_space(4.0);
        for (&class, (n, _)) in &summary.by_class {
            let col = class_color(class);
            let text = egui::RichText::new(format!("{} {n}", short_label(class))).color(col);
            let resp = ui
                .add(egui::Button::new(text).frame(false))
                .on_hover_text("今は隠していません。クリックすると隠します");
            if resp.hovered() {
                *highlight = Highlight::Class(class);
            }
            paint_dashed(
                ui.painter(),
                resp.rect.expand2(egui::vec2(4.0, 0.0)),
                col,
                resp.hovered(),
                false,
            );
            if resp.clicked() {
                clicked = Some(class);
            }
            ui.add_space(8.0);
        }
    });
    clicked
}

/// Paint masked spans (filled) and hints (dashed) over the rows of a text
/// that are on screen.
pub fn paint_text(
    painter: &egui::Painter,
    galley: &egui::Galley,
    origin: Pos2,
    text: &str,
    findings: &[Finding],
    hints: &[TextHint],
    highlight: Highlight,
) {
    let clip = painter.clip_rect();
    let mut pos = 0; // byte offset of the current row
    for row in &galley.rows {
        let start = pos;
        let len: usize = row.glyphs.iter().map(|g| g.chr.len_utf8()).sum();
        let end = start + len;
        pos = end + row.ends_with_newline as usize;
        let rect = row.rect().translate(origin.to_vec2());
        if rect.bottom() < clip.top() {
            continue;
        }
        if rect.top() > clip.bottom() {
            break;
        }
        debug_assert!(text.is_char_boundary(start));
        // Horizontal extent of the byte range a..b within this row.
        let span = |a: usize, b: usize| {
            let (mut at, mut x0, mut x1) = (start, None, 0.0);
            for g in &row.glyphs {
                if at >= a && at < b {
                    x0.get_or_insert(g.pos.x);
                    x1 = g.pos.x + g.advance_width;
                }
                at += g.chr.len_utf8();
            }
            x0.map(|x0| {
                egui::Rect::from_min_max(
                    Pos2::new(rect.left() + x0, rect.top()),
                    Pos2::new(rect.left() + x1, rect.bottom()),
                )
            })
        };
        let first = findings.partition_point(|f| f.end <= start);
        for f in findings[first..].iter().take_while(|f| f.start < end) {
            if let Some(r) = span(f.start, f.end) {
                paint_masked(painter, r, f.class, 1.0);
            }
        }
        let first = hints.partition_point(|h| h.end <= start);
        for h in hints[first..].iter().take_while(|h| h.start < end) {
            if let Some(r) = span(h.start, h.end) {
                paint_hint(
                    painter,
                    r.expand2(egui::vec2(0.0, -1.0)),
                    &h.info,
                    highlight,
                );
            }
        }
    }
}

/// The hint under a pointer position, if any.
pub fn text_hint_at<'a>(
    galley: &egui::Galley,
    origin: Pos2,
    hints: &'a [TextHint],
    p: Pos2,
) -> Option<&'a TextHint> {
    let mut pos = 0;
    for row in &galley.rows {
        let rect = row.rect().translate(origin.to_vec2());
        if p.y >= rect.top() && p.y < rect.bottom() {
            for g in &row.glyphs {
                let x = rect.left() + g.pos.x;
                if p.x >= x && p.x < x + g.advance_width {
                    let i = hints.partition_point(|h| h.end <= pos);
                    return hints.get(i).filter(|h| h.start <= pos);
                }
                pos += g.chr.len_utf8();
            }
            return None;
        }
        pos += row.glyphs.iter().map(|g| g.chr.len_utf8()).sum::<usize>()
            + row.ends_with_newline as usize;
    }
    None
}
