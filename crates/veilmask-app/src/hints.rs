//! Hints: places that the current mode leaves visible but another mode would
//! hide. They are only drawn (thin dashed outlines); they never reach the
//! masked output.

use egui::{Color32, Pos2, Shape, Stroke, StrokeKind};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use veilmask_core::ocr::{MapOptions, OcrLine, TextDetection, detect_text_in_lines};
use veilmask_core::rules::Rule;
use veilmask_core::{Class, Engine, Finding, Profile, Rect};

/// What a hint is, and which modes would hide it.
#[derive(Debug, Clone, PartialEq)]
pub struct HintInfo {
    pub class: Class,
    pub label: Arc<str>,
    pub rules: BTreeSet<Arc<str>>,
    /// Indices into `Engine::profiles`.
    pub modes: BTreeSet<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImageHint {
    /// With the margin; computed from `text`.
    pub rect: Rect,
    /// Box of the text itself, and the height of its line.
    pub text: (Rect, u32),
    pub info: HintInfo,
}

/// Byte range `start..end` of a text.
#[derive(Debug, Clone, PartialEq)]
pub struct TextHint {
    pub start: usize,
    pub end: usize,
    pub info: HintInfo,
}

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

/// Everything any mode would hide in an image. Independent of the current
/// profile; use [`visible`] to leave out what is masked already.
pub fn image_hints(engine: &Engine, lines: &[OcrLine], opt: MapOptions) -> Vec<ImageHint> {
    let mut out: Vec<ImageHint> = Vec::new();
    for (mode, p) in engine.profiles.iter().enumerate() {
        for t in dedup(detect_text_in_lines(&engine.scanner(p), lines, opt)) {
            let d = t.detection;
            // The same place found by another mode. Only near-identical
            // boxes count, so that a mode is never credited with hiding more
            // than it does.
            if let Some(h) = out.iter_mut().find(|h| iou(&h.text.0, &d.rect) > 0.8) {
                h.info.modes.insert(mode);
                h.info.rules.insert(d.rule_id);
                if d.class.severity() < h.info.class.severity() {
                    h.info.class = d.class;
                    h.info.label = d.rule_name;
                }
                continue;
            }
            out.push(ImageHint {
                rect: opt.pad(d.rect, t.line_h),
                text: (d.rect, t.line_h),
                info: HintInfo {
                    class: d.class,
                    label: d.rule_name,
                    rules: BTreeSet::from([d.rule_id]),
                    modes: BTreeSet::from([mode]),
                },
            });
        }
    }
    // Large boxes first, so that small ones are drawn, and hit, on top.
    out.sort_by_key(|h| std::cmp::Reverse(h.rect.area()));
    out
}

/// Apply a new margin.
pub fn repad(hints: &mut [ImageHint], opt: MapOptions) {
    for h in hints {
        h.rect = opt.pad(h.text.0, h.text.1);
    }
}

/// One mode often finds a place several times: drop boxes inside another of
/// the same or a more severe class, and join boxes of one class that mostly
/// overlap.
fn dedup(mut found: Vec<TextDetection>) -> Vec<TextDetection> {
    found.sort_by_key(|t| std::cmp::Reverse(t.detection.rect.area()));
    let mut out: Vec<TextDetection> = Vec::with_capacity(found.len());
    'next: for t in found {
        let d = &t.detection;
        for o in &mut out {
            let big = &mut o.detection;
            let inside = big.rect.intersect(&d.rect) == Some(d.rect);
            if inside && big.class.severity() <= d.class.severity() {
                continue 'next;
            }
            if big.class == d.class && iou(&big.rect, &d.rect) > 0.5 {
                big.rect = big.rect.union(&d.rect);
                o.line_h = o.line_h.max(t.line_h);
                continue 'next;
            }
        }
        out.push(t);
    }
    out
}

fn iou(a: &Rect, b: &Rect) -> f32 {
    let Some(i) = a.intersect(b) else { return 0.0 };
    i.area() as f32 / (a.area() + b.area() - i.area()) as f32
}

/// Whether a good part of `rect` is outside every mask.
pub fn visible(rect: Rect, masks: impl Iterator<Item = Rect>) -> bool {
    let mut left = vec![rect];
    for m in masks {
        if m.intersects(&rect) {
            left = left.iter().flat_map(|r| subtract(r, &m)).collect();
        }
    }
    let area: u64 = left.iter().map(Rect::area).sum();
    area * 4 > rect.area()
}

/// The parts of `r` outside `m`.
fn subtract(r: &Rect, m: &Rect) -> Vec<Rect> {
    let Some(i) = r.intersect(m) else {
        return vec![*r];
    };
    let span = |a: i32, b: i32| (b - a).max(0) as u32;
    [
        Rect::new(r.x, r.y, r.w, span(r.y, i.y)),
        Rect::new(r.x, i.bottom(), r.w, span(i.bottom(), r.bottom())),
        Rect::new(r.x, i.y, span(r.x, i.x), i.h),
        Rect::new(i.right(), i.y, span(i.right(), r.right()), i.h),
    ]
    .into_iter()
    .filter(|r| !r.is_empty())
    .collect()
}

/// Parts of `text` outside `findings` (sorted, as returned by
/// `Scanner::scan`) that another mode would hide.
pub fn text_hints(
    engine: &Engine,
    current: &Profile,
    text: &str,
    findings: &[Finding],
) -> Vec<TextHint> {
    struct Hit<'a> {
        end: usize,
        rule: &'a Rule,
        modes: &'a BTreeSet<usize>,
    }
    // Active rules have been run already, and what they hide is masked.
    let rules: Vec<(&Rule, BTreeSet<usize>)> = engine
        .rules
        .iter()
        .filter(|r| !current.is_active(r))
        .map(|r| {
            let modes = (0..engine.profiles.len())
                .filter(|&i| engine.profiles[i].is_active(r))
                .collect();
            (r, modes)
        })
        .filter(|(_, m): &(_, BTreeSet<usize>)| !m.is_empty())
        .collect();
    let mut starts: BTreeMap<usize, Vec<Hit>> = BTreeMap::new();
    let mut cuts: BTreeSet<usize> = BTreeSet::new();
    for (rule, modes) in &rules {
        for m in rule.find_all(text) {
            cuts.extend([m.start, m.end]);
            starts.entry(m.start).or_default().push(Hit {
                end: m.end,
                rule,
                modes,
            });
        }
    }
    if cuts.is_empty() {
        return Vec::new();
    }
    for f in findings {
        cuts.extend([f.start, f.end]);
    }
    // Between two cuts the set of matching rules does not change.
    let cuts: Vec<usize> = cuts.into_iter().collect();
    let mut active: Vec<Hit> = Vec::new();
    let mut masked = findings.iter().peekable();
    let mut out: Vec<TextHint> = Vec::new();
    for w in cuts.windows(2) {
        let (start, end) = (w[0], w[1]);
        active.retain(|h| h.end > start);
        active.extend(starts.remove(&start).into_iter().flatten());
        while masked.next_if(|f| f.end <= start).is_some() {}
        let hidden = masked.peek().is_some_and(|f| f.start <= start);
        if hidden || active.is_empty() || text[start..end].trim().is_empty() {
            continue;
        }
        let lead = active
            .iter()
            .min_by_key(|h| (h.rule.class.severity(), h.rule.fallback))
            .expect("not empty");
        let info = HintInfo {
            class: lead.rule.class,
            label: lead.rule.name.clone(),
            rules: active.iter().map(|h| h.rule.id.clone()).collect(),
            modes: active.iter().flat_map(|h| h.modes).copied().collect(),
        };
        match out.last_mut() {
            Some(l) if l.end == start && l.info.modes == info.modes => {
                l.end = end;
                l.info.rules.extend(info.rules);
                if info.class.severity() < l.info.class.severity() {
                    l.info.class = info.class;
                    l.info.label = info.label;
                }
            }
            _ => out.push(TextHint { start, end, info }),
        }
    }
    out
}

/// Turn on the class and the rules behind its hints. Returns false when all
/// of them were on already: the hints then come from layout heuristics that
/// only work together with the other classes of a stricter mode.
pub fn enable(
    profile: &mut Profile,
    engine: &Engine,
    class: Class,
    ids: &BTreeSet<Arc<str>>,
) -> bool {
    let before = profile.clone();
    profile.classes.insert(class);
    for r in engine
        .rules
        .iter()
        .filter(|r| r.class == class && ids.contains(&r.id))
    {
        profile.disable_rules.remove(r.id.as_ref());
        if !profile.is_active(r) {
            profile.enable_rules.insert(r.id.to_string());
        }
    }
    *profile != before
}

/// Counts for the legend and the mode list.
#[derive(Debug, Clone, Default)]
pub struct Summary {
    pub masked: usize,
    pub by_class: BTreeMap<Class, (usize, BTreeSet<Arc<str>>)>,
    pub by_mode: BTreeMap<usize, usize>,
}

impl Summary {
    pub fn new<'a>(masked: usize, hints: impl Iterator<Item = &'a HintInfo>) -> Summary {
        let mut s = Summary {
            masked,
            ..Default::default()
        };
        for h in hints {
            let c = s.by_class.entry(h.class).or_default();
            c.0 += 1;
            c.1.extend(h.rules.iter().cloned());
            for &m in &h.modes {
                *s.by_mode.entry(m).or_default() += 1;
            }
        }
        s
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

#[cfg(test)]
mod tests {
    use super::*;
    use veilmask_core::ocr::detect_in_lines;

    const TEXT: &str = "key=AKIAIOSFODNN7EXAMPLE user=taro@example.com ip=10.0.0.1";

    fn mode(e: &Engine, id: &str) -> usize {
        e.profiles.iter().position(|p| p.id == id).unwrap()
    }

    fn line(text: &str, y: i32) -> OcrLine {
        OcrLine {
            text: text.into(),
            bbox: Rect::new(10, y, text.len() as u32 * 10, 20),
            char_boxes: None,
            confidence: 1.0,
        }
    }

    #[test]
    fn text_hints_name_the_modes_that_hide_them() {
        let e = Engine::builtin();
        let p = e.profile("log_analysis").unwrap();
        let f = e.scanner(p).scan(TEXT);
        let h = text_hints(&e, p, TEXT, &f);
        let of = |s: &str| {
            h.iter()
                .find(|h| TEXT[h.start..h.end].contains(s))
                .unwrap_or_else(|| panic!("{s}: {h:?}"))
        };
        let mail = of("taro@example.com");
        assert_eq!(mail.info.class, Class::Personal);
        assert!(mail.info.modes.contains(&mode(&e, "ai_upload")));
        assert!(!mail.info.modes.contains(&mode(&e, "log_analysis")));
        let ip = of("10.0.0.1");
        assert_eq!(ip.info.class, Class::Infra);
        assert!(!ip.info.modes.contains(&mode(&e, "ai_upload")));
        assert!(ip.info.modes.contains(&mode(&e, "customer_delivery")));
        // What is masked is not a hint.
        assert!(!h.iter().any(|h| TEXT[h.start..h.end].contains("AKIA")));
    }

    /// Every hinted mode really hides the whole hint, and everything a mode
    /// hides is either masked now or hinted.
    #[test]
    fn text_hints_agree_with_the_scanner() {
        let e = Engine::builtin();
        let text = "mysql://root:pa55word@db.internal/app 山田 太郎 様 090-1234-5678\n\
                    2026-12-23 注文番号 250-1234567-7654321 https://intra.example.co.jp/u/M12345678";
        for cur in &e.profiles {
            let now = e.scanner(cur).scan(text);
            let hints = text_hints(&e, cur, text, &now);
            for (m, p) in e.profiles.iter().enumerate() {
                let theirs = e.scanner(p).scan(text);
                for (i, c) in text.char_indices().filter(|(_, c)| !c.is_whitespace()) {
                    let hit = |fs: &[Finding]| fs.iter().any(|f| f.start <= i && i < f.end);
                    let hinted = hints
                        .iter()
                        .any(|h| h.start <= i && i < h.end && h.info.modes.contains(&m));
                    assert_eq!(
                        hinted,
                        hit(&theirs) && !hit(&now),
                        "{} -> {}: {c:?} at {i}",
                        cur.id,
                        p.id
                    );
                }
            }
        }
    }

    #[test]
    fn enabling_a_class_hides_its_hints() {
        let e = Engine::builtin();
        let mut p = e.profile("log_analysis").unwrap().clone();
        for _ in Class::ALL {
            let f = e.scanner(&p).scan(TEXT);
            let h = text_hints(&e, &p, TEXT, &f);
            let s = Summary::new(f.len(), h.iter().map(|h| &h.info));
            let Some((&c, (_, ids))) = s.by_class.iter().next() else {
                return;
            };
            assert!(enable(&mut p, &e, c, ids));
            let f = e.scanner(&p).scan(TEXT);
            let h = text_hints(&e, &p, TEXT, &f);
            assert!(h.iter().all(|h| h.info.class != c), "{c}: {h:?}");
        }
        panic!("hints left after enabling every class");
    }

    #[test]
    fn image_hints_and_visibility() {
        let e = Engine::builtin();
        let lines = [
            line("key=AKIAIOSFODNN7EXAMPLE", 10),
            line("user=taro@example.com", 200),
        ];
        let hints = image_hints(&e, &lines, MapOptions::default());
        let p = e.profile("log_analysis").unwrap();
        let masks: Vec<Rect> = detect_in_lines(&e.scanner(p), &lines, MapOptions::default())
            .iter()
            .map(|d| d.rect)
            .collect();
        let open: Vec<_> = hints
            .iter()
            .filter(|h| visible(h.rect, masks.iter().copied()))
            .collect();
        assert!(open.iter().any(|h| h.info.class == Class::Personal
            && h.info.modes.contains(&mode(&e, "ai_upload"))
            && !h.info.modes.contains(&mode(&e, "log_analysis"))));
        assert!(open.iter().all(|h| h.rect.y > 100), "{open:?}");

        // A new margin gives the same boxes as a new scan with it.
        let wide = MapOptions::default().with_padding_percent(120);
        let mut moved = hints.clone();
        repad(&mut moved, wide);
        assert_ne!(moved, hints);
        let rects = |hs: &[ImageHint]| {
            hs.iter()
                .map(|h| h.rect)
                .collect::<std::collections::HashSet<_>>()
        };
        assert_eq!(rects(&moved), rects(&image_hints(&e, &lines, wide)));
    }

    #[test]
    fn partly_covered_places_stay_visible() {
        let r = Rect::new(0, 0, 100, 10);
        assert!(visible(r, [Rect::new(0, 0, 50, 10)].into_iter()));
        // Overlapping masks are not counted twice.
        let twice = [Rect::new(0, 0, 50, 10), Rect::new(0, 0, 50, 10)];
        assert!(visible(r, twice.into_iter()));
        assert!(!visible(
            r,
            [Rect::new(0, 0, 50, 10), Rect::new(50, -5, 60, 20)].into_iter()
        ));
    }
}
