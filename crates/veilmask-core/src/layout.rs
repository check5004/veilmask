//! Layout heuristics for OCR results.
//!
//! Rules look at one line of text at a time. Screens and documents also carry
//! meaning in where text sits: the value next to a "氏名" label is a name, the
//! lines around a postal code are an address, and every cell of a column that
//! holds one order number holds order numbers. These heuristics use the
//! positions of OCR lines to find what the rules alone miss. They only ever add
//! regions; they never remove one.

use crate::class::Class;
use crate::ocr::OcrLine;
use crate::text::Scanner;
use std::collections::HashSet;
use std::sync::Arc;

/// A finding inside one OCR line (byte offsets into `lines[line].text`).
#[derive(Debug, Clone)]
pub struct LineHit {
    pub line: usize,
    pub start: usize,
    pub end: usize,
    pub class: Class,
    pub rule_id: Arc<str>,
    pub rule_name: Arc<str>,
}

impl LineHit {
    fn whole(line: usize, lines: &[OcrLine], class: Class, id: &str, name: &str) -> LineHit {
        LineHit {
            line,
            start: 0,
            end: lines[line].text.len(),
            class,
            rule_id: id.into(),
            rule_name: name.into(),
        }
    }
}

/// Rules whose findings mark a line as part of an address.
const ADDRESS_RULES: &[&str] = &["address_jp", "postal_code_jp", "prefecture", "city_town"];
/// Rules whose findings are names, used to find the same name elsewhere.
const NAME_RULES: &[&str] = &[
    "always_mask",
    "name_with_honorific",
    "name_common_surname",
    "name_spaced_line",
    "name_western",
    "name_after_greeting",
    "name_after_role",
];
const HONORIFICS: &[&str] = &["さま", "さん", "くん", "様", "樣", "殿", "氏", "君"];

/// Extra findings derived from the layout, given the rule findings `hits`.
///
/// With `full` false only the "mask all text" option applies.
pub fn layout_hits(
    scanner: &Scanner,
    lines: &[OcrLine],
    hits: &[LineHit],
    full: bool,
) -> Vec<LineHit> {
    let mut out = Vec::new();
    if scanner.masks_all_text() {
        for (i, l) in lines.iter().enumerate() {
            if !l.bbox.is_empty() {
                out.push(LineHit::whole(
                    i,
                    lines,
                    Class::Context,
                    "all_text",
                    "すべての文字",
                ));
            }
        }
        return out;
    }
    if !full {
        return out;
    }
    let geo = Geo::new(lines);
    if scanner.masks_class(Class::Context) {
        out.extend(unreadable(lines));
    }
    out.extend(label_values(scanner, lines, &geo));
    if scanner.masks_class(Class::Personal) {
        out.extend(address_blocks(lines, &geo, hits));
    }
    let mut so_far: Vec<LineHit> = hits.iter().chain(out.iter()).cloned().collect();
    let cols = columns(lines, &geo, &so_far);
    so_far.extend(cols.iter().cloned());
    out.extend(cols);
    if scanner.masks_class(Class::Personal) {
        let n = names(lines, &so_far);
        so_far.extend(n.iter().cloned());
        out.extend(n);
        let s = split_names(lines, &so_far);
        so_far.extend(s.iter().cloned());
        out.extend(s);
    }
    if scanner.masks_class(Class::Context) {
        out.extend(message_blocks(lines, &geo, &so_far));
        out.extend(dated_rows(lines, &so_far));
    }
    // Layout guesses never cover lone icons (stars, check boxes, arrows
    // next to a value); unreadable text has its own icon test.
    out.retain(|x| x.rule_id.as_ref() == "unreadable_text" || !faint_glyph(&lines[x.line]));
    out
}

/// Rules whose findings say who wrote something.
fn is_sender(x: &LineHit) -> bool {
    x.class == Class::Personal
        && !ADDRESS_RULES.contains(&x.rule_id.as_ref())
        && !matches!(
            x.rule_id.as_ref(),
            "phone_jp"
                | "phone_intl"
                | "credit_card"
                | "card_last4"
                | "card_masked"
                | "bank_account_jp"
        )
}

fn is_when(x: &LineHit) -> bool {
    matches!(x.rule_id.as_ref(), "time" | "date")
}

/// Messages under a "who and when" header: in chats, mail lists and comment
/// threads a line with a name and a time heads the text that person wrote.
/// The text below it, up to the next header, is masked.
fn message_blocks(lines: &[OcrLine], geo: &Geo, hits: &[LineHit]) -> Vec<LineHit> {
    let n = lines.len();
    let mut sender = vec![false; n];
    let mut when = vec![false; n];
    for x in hits {
        sender[x.line] |= is_sender(x);
        when[x.line] |= is_when(x);
    }
    // A header: a sender with a time on the same line or on the same row
    // close to its right.
    let header: Vec<bool> = (0..n)
        .map(|i| {
            sender[i]
                && (when[i]
                    || (0..n).any(|j| {
                        j != i
                            && when[j]
                            && same_row(&lines[i], &lines[j])
                            && lines[j].bbox.x >= lines[i].bbox.x
                            && lines[j].bbox.x - lines[i].bbox.right() <= h(&lines[i]) * 40
                    }))
        })
        .collect();
    let mut out = Vec::new();
    for i in (0..n).filter(|&i| header[i]) {
        // One-line rows ("sender | subject | date"): the text between the
        // sender and the time is the subject or the start of the message.
        let a = &lines[i];
        let row_when = (0..n)
            .filter(|&j| {
                j != i && when[j] && same_row(a, &lines[j]) && lines[j].bbox.x >= a.bbox.right()
            })
            .map(|j| lines[j].bbox.x)
            .filter(|&x| x - a.bbox.right() <= h(a) * 40)
            .max();
        if let Some(end) = row_when {
            for (k, b) in lines.iter().enumerate() {
                if k != i
                    && !header[k]
                    && !glyph_like(b)
                    && same_row(a, b)
                    && b.bbox.x >= a.bbox.right() - 2
                    && b.bbox.right() <= end + 2
                {
                    out.push(LineHit::whole(
                        k,
                        lines,
                        Class::Context,
                        "message_text",
                        "名前と時刻の下のメッセージ",
                    ));
                }
            }
        }
        for j in walk_block(lines, geo, i, 30) {
            if header[j] {
                break;
            }
            if glyph_like(&lines[j]) {
                continue;
            }
            out.push(LineHit::whole(
                j,
                lines,
                Class::Context,
                "message_text",
                "名前と時刻の下のメッセージ",
            ));
        }
    }
    out
}

/// A box that is most likely an icon rather than text: one or two symbols
/// (stars, check boxes, arrows), or one or two characters read with low
/// confidence.
fn glyph_like(l: &OcrLine) -> bool {
    let t = l.text.trim();
    let n = t.chars().count();
    n == 0 || (n <= 2 && (l.confidence < 0.8 || !t.chars().any(|c| c.is_alphanumeric())))
}

/// A glyph-sized box with one or two characters that are only symbols, or
/// that the OCR was unsure of: almost always an icon (stars, check boxes,
/// logos) read as text.
fn faint_glyph(l: &OcrLine) -> bool {
    let t = l.text.trim();
    let n = t.chars().count();
    let glyph_sized = l.bbox.w <= l.bbox.h.max(1) * 8 / 5;
    n > 0
        && n <= 2
        && glyph_sized
        && (l.confidence < 0.6 || !t.chars().any(|c| c.is_alphanumeric()))
}

/// Lists where every row carries a date or time in one column (mail and
/// message lists, activity feeds): each row's text left of the date, up to
/// the next row, belongs to that entry (sender, subject, preview) and is
/// masked.
fn dated_rows(lines: &[OcrLine], hits: &[LineHit]) -> Vec<LineHit> {
    let mut dated: Vec<usize> = hits.iter().filter(|x| is_when(x)).map(|x| x.line).collect();
    dated.sort_unstable();
    dated.dedup();
    let mut out = Vec::new();
    let mut used = vec![false; lines.len()];
    for &d in &dated {
        if used[d] {
            continue;
        }
        // The column: dates whose right edges line up with this one.
        let a = &lines[d];
        let mut col: Vec<usize> = dated
            .iter()
            .copied()
            .filter(|&j| (lines[j].bbox.right() - a.bbox.right()).abs() <= h(a) * 2)
            .collect();
        if col.len() < 3 {
            continue;
        }
        col.sort_by_key(|&j| lines[j].bbox.y);
        for &j in &col {
            used[j] = true;
        }
        for (k, &j) in col.iter().enumerate() {
            let dl = &lines[j];
            let top = dl.bbox.y - h(dl) / 2;
            let bottom = col
                .get(k + 1)
                .map(|&n| lines[n].bbox.y - h(&lines[n]) / 2)
                .unwrap_or(dl.bbox.bottom() + h(dl) * 2);
            // Rows of a list are a few lines high at most.
            if bottom - top > h(dl) * 6 {
                continue;
            }
            let left = dl.bbox.x - h(dl) * 10;
            for (i, l) in lines.iter().enumerate() {
                let cy = l.bbox.y + h(l) / 2;
                if i != j
                    && !glyph_like(l)
                    && cy >= top
                    && cy < bottom
                    && l.bbox.x >= left
                    && l.bbox.right() <= dl.bbox.right() + 2
                {
                    out.push(LineHit::whole(
                        i,
                        lines,
                        Class::Context,
                        "dated_row",
                        "日付のある一覧の行",
                    ));
                }
            }
        }
    }
    out
}

fn han_or_kana_only(s: &str, max: usize) -> bool {
    let t: Vec<char> = s.trim().chars().filter(|c| !c.is_whitespace()).collect();
    !t.is_empty() && t.len() <= max && t.iter().all(|&c| is_han(c) || is_kana(c))
}

/// The OCR often splits "山田 太郎" at the space into two lines. When one part
/// is masked as a name (or could not be read), mask the other part too.
fn split_names(lines: &[OcrLine], hits: &[LineHit]) -> Vec<LineHit> {
    let mut out = Vec::new();
    for x in hits {
        let a = &lines[x.line];
        let whole = x.start == 0 && x.end == a.text.len();
        let seed = whole
            && ((x.class == Class::Personal && han_or_kana_only(&a.text, 5))
                || x.rule_id.as_ref() == "unreadable_text");
        if !seed {
            continue;
        }
        for (j, b) in lines.iter().enumerate() {
            if j == x.line || !same_row(a, b) || !han_or_kana_only(&b.text, 5) {
                continue;
            }
            let gap = if b.bbox.x >= a.bbox.x {
                b.bbox.x - a.bbox.right()
            } else {
                a.bbox.x - b.bbox.right()
            };
            if gap >= -2 && gap <= h(a).max(h(b)) * 3 / 2 {
                out.push(LineHit::whole(
                    j,
                    lines,
                    Class::Personal,
                    "same_name",
                    "同じ氏名",
                ));
            }
        }
    }
    out
}

/// Lines in which the OCR found text but could not read it reliably. What
/// cannot be read cannot be checked, so it is masked.
fn unreadable(lines: &[OcrLine]) -> Vec<LineHit> {
    lines
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            l.bbox.h >= 8
                && l.bbox.w >= 8
                && (l.text.trim().is_empty() || l.confidence < 0.5)
                && !icon_like(l)
        })
        .map(|(i, _)| {
            LineHit::whole(
                i,
                lines,
                Class::Context,
                "unreadable_text",
                "読み取れなかった文字",
            )
        })
        .collect()
}

/// A box the size of a single glyph that could not be read: almost always an
/// icon (tab favicons, toolbar and menu symbols, copy buttons). A single
/// unreadable character also gives little away, so such boxes are not
/// treated as unreadable text.
fn icon_like(l: &OcrLine) -> bool {
    let t = l.text.trim();
    let n = t.chars().count();
    let unread = t.is_empty() || l.confidence < 0.5;
    let (w, h) = (l.bbox.w as f32, l.bbox.h.max(1) as f32);
    unread && ((n <= 2 && w <= h * 1.6) || (n <= 1 && w <= h * 2.5))
}

/// Precomputed geometry of the lines.
struct Geo {
    /// Line indices sorted top to bottom.
    by_y: Vec<usize>,
}

impl Geo {
    fn new(lines: &[OcrLine]) -> Geo {
        let mut by_y: Vec<usize> = (0..lines.len()).collect();
        by_y.sort_by_key(|&i| (lines[i].bbox.y, lines[i].bbox.x));
        Geo { by_y }
    }
}

fn h(l: &OcrLine) -> i32 {
    l.bbox.h.max(1) as i32
}

/// Vertical gap between `a` (above) and `b` (below); negative when they overlap.
fn gap_below(a: &OcrLine, b: &OcrLine) -> i32 {
    b.bbox.y - a.bbox.bottom()
}

fn x_overlap(a: &OcrLine, b: &OcrLine, slack: i32) -> bool {
    a.bbox.x - slack < b.bbox.right() && b.bbox.x - slack < a.bbox.right()
}

fn left_aligned(a: &OcrLine, b: &OcrLine) -> bool {
    (a.bbox.x - b.bbox.x).abs() <= (h(a).max(h(b)) * 3) / 2
}

fn same_row(a: &OcrLine, b: &OcrLine) -> bool {
    let (ac, bc) = (a.bbox.y + h(a) / 2, b.bbox.y + h(b) / 2);
    (ac - bc).abs() <= h(a).max(h(b)) / 2
}

/// Lines of one text block: left-aligned and set closely (less than half a
/// line height apart), as in a postal address.
fn walk_tight(lines: &[OcrLine], geo: &Geo, start: usize, down: bool, max: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut cur = start;
    while out.len() < max {
        let c = &lines[cur];
        let next = geo
            .by_y
            .iter()
            .copied()
            .filter(|&j| j != cur && j != start && !out.contains(&j))
            .filter(|&j| {
                let b = &lines[j];
                let g = if down {
                    gap_below(c, b)
                } else {
                    gap_below(b, c)
                };
                g >= -h(c) / 2 && g <= h(c).max(h(b)) / 2 && left_aligned(&lines[start], b)
            })
            .min_by_key(|&j| (lines[j].bbox.y - c.bbox.y).abs());
        match next {
            Some(j) => {
                out.push(j);
                cur = j;
            }
            None => break,
        }
    }
    out
}

/// Lines of a block of text below `start`: left-aligned with it and with
/// gaps of up to about one line, so paragraphs of one message stay together.
fn walk_block(lines: &[OcrLine], geo: &Geo, start: usize, max: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut cur = start;
    while out.len() < max {
        let c = &lines[cur];
        let next = geo
            .by_y
            .iter()
            .copied()
            .filter(|&j| j != cur && j != start && !out.contains(&j))
            .filter(|&j| {
                let b = &lines[j];
                let g = gap_below(c, b);
                g >= -h(c) / 2 && g <= h(c).max(h(b)) * 6 / 5 && left_aligned(&lines[start], b)
            })
            .min_by_key(|&j| gap_below(c, &lines[j]));
        match next {
            Some(j) => {
                out.push(j);
                cur = j;
            }
            None => break,
        }
    }
    out
}

/// Labels whose value is sensitive, with the class of the value.
const LABELS: &[(&str, Class)] = &[
    ("氏名", Class::Personal),
    ("名前", Class::Personal),
    ("お名前", Class::Personal),
    ("姓", Class::Personal),
    ("名", Class::Personal),
    ("姓名", Class::Personal),
    ("セイ", Class::Personal),
    ("メイ", Class::Personal),
    ("フリガナ", Class::Personal),
    ("ふりがな", Class::Personal),
    ("住所", Class::Personal),
    ("ご住所", Class::Personal),
    ("所在地", Class::Personal),
    ("お届け先", Class::Personal),
    ("配送先", Class::Personal),
    ("送付先", Class::Personal),
    ("請求先", Class::Personal),
    ("宛名", Class::Personal),
    ("宛先", Class::Personal),
    ("電話", Class::Personal),
    ("携帯", Class::Personal),
    ("tel", Class::Personal),
    ("生年月日", Class::Personal),
    ("連絡先", Class::Personal),
    ("メール", Class::Personal),
    ("メールアドレス", Class::Personal),
    ("担当者", Class::Personal),
    ("name", Class::Personal),
    ("full name", Class::Personal),
    ("first name", Class::Personal),
    ("last name", Class::Personal),
    ("address", Class::Personal),
    ("ship to", Class::Personal),
    ("shipping address", Class::Personal),
    ("billing address", Class::Personal),
    ("phone", Class::Personal),
    ("email", Class::Personal),
    ("e-mail", Class::Personal),
    ("birthday", Class::Personal),
    ("date of birth", Class::Personal),
    ("ユーザー名", Class::System),
    ("アカウント", Class::System),
    ("アカウント名", Class::System),
    ("username", Class::System),
    ("user name", Class::System),
    ("account", Class::System),
    ("key", Class::System),
    ("key name", Class::System),
    ("キー名", Class::System),
    ("担当", Class::Personal),
    ("作成者", Class::Personal),
    ("申請者", Class::Personal),
    ("報告者", Class::Personal),
    ("差出人", Class::Personal),
    ("送信者", Class::Personal),
    ("会社名", Class::System),
    ("企業名", Class::System),
    ("法人名", Class::System),
    ("勤務先", Class::System),
    ("取引先", Class::System),
    ("顧客名", Class::System),
    ("所属", Class::System),
    ("部署", Class::System),
    ("ログインid", Class::System),
    ("件名", Class::Context),
    ("from", Class::Personal),
    ("to", Class::Personal),
    ("cc", Class::Personal),
    ("sender", Class::Personal),
    ("recipient", Class::Personal),
    ("subject", Class::Context),
    ("パスワード", Class::Secret),
    ("暗証番号", Class::Secret),
    ("apiキー", Class::Secret),
    ("api key", Class::Secret),
    ("secret", Class::Secret),
    ("token", Class::Secret),
    ("password", Class::Secret),
    ("pin", Class::Secret),
];

/// Labels that are also ordinary words or menu items ("To", "User",
/// "Server"): they only count as labels when followed by a colon.
const COLON_LABELS: &[(&str, Class)] = &[
    ("assignee", Class::Personal),
    ("reporter", Class::Personal),
    ("owner", Class::Personal),
    ("author", Class::Personal),
    ("contact", Class::Personal),
    ("company", Class::System),
    ("organization", Class::System),
    ("organisation", Class::System),
    ("user", Class::System),
    ("ユーザ", Class::System),
    ("ユーザー", Class::System),
    ("server", Class::Infra),
    ("host", Class::Infra),
    ("hostname", Class::Infra),
    ("host name", Class::Infra),
    ("サーバ", Class::Infra),
    ("サーバー", Class::Infra),
    ("サーバ名", Class::Infra),
    ("サーバー名", Class::Infra),
    ("ホスト", Class::Infra),
    ("ホスト名", Class::Infra),
    ("database", Class::Infra),
    ("データベース", Class::Infra),
];

/// A label from `COLON_LABELS` at the start of `text`, followed by a colon:
/// its class and the byte length up to and including the colon.
fn colon_label(text: &str) -> Option<(Class, usize)> {
    let t = text.trim_start();
    let lead = text.len() - t.len();
    let colon = t.find([':', '：'])?;
    let n = normalize_label(&t[..colon]);
    let (_, c) = COLON_LABELS.iter().find(|(l, _)| *l == n)?;
    let after = colon + t[colon..].chars().next()?.len_utf8();
    Some((*c, lead + after))
}

/// Section headings that introduce personal details.
const SECTION_PREFIXES: &[&str] = &[
    "個人情報",
    "お客様情報",
    "会員情報",
    "契約者情報",
    "登録情報",
    "本人情報",
    "ご本人様情報",
];

fn normalize_label(s: &str) -> String {
    // The OCR often reads the long vowel mark "ー" as a hyphen or "一".
    let mut fixed = String::with_capacity(s.len());
    let mut prev = ' ';
    for c in s.chars() {
        let c = if matches!(c, '-' | '－' | '一' | 'ｰ' | '—' | '―') && is_kana(prev) {
            'ー'
        } else {
            c
        };
        fixed.push(c);
        prev = c;
    }
    fixed
        .trim()
        .trim_end_matches(|c: char| {
            matches!(c, ':' | '：' | '*' | '＊' | '※' | ' ' | '　') || c == '必' || c == '須'
        })
        .trim()
        .to_lowercase()
}

/// If `text` is a label, its class and the byte length of the label part.
fn label_class(text: &str) -> Option<(Class, usize)> {
    let n = normalize_label(text);
    if n.is_empty() {
        return None;
    }
    let chars = n.chars().count();
    if let Some((_, c)) = LABELS.iter().find(|(l, _)| *l == n) {
        return Some((*c, text.len()));
    }
    if let Some((c, len)) = colon_label(text) {
        let rest = text[len..].trim();
        return Some((c, if rest.is_empty() { text.len() } else { len }));
    }
    if chars <= 10
        && (n.ends_with("番号")
            || n.ends_with("id")
            || n.ends_with("no")
            || n.ends_with("no.")
            || n.ends_with('#'))
    {
        return Some((Class::System, text.len()));
    }
    if chars <= 12 && SECTION_PREFIXES.iter().any(|p| n.starts_with(p)) {
        return Some((Class::Personal, text.len()));
    }
    // "お届け先 山田さん": a label followed by its value on the same line.
    let t = text.trim_start();
    let lead = text.len() - t.len();
    for (l, c) in LABELS {
        if l.chars().count() < 3 || *c != Class::Personal {
            continue;
        }
        if t.to_lowercase().starts_with(l) && t.len() > l.len() {
            let rest = &t[l.len()..];
            let rest_trim = rest.trim_start_matches([':', '：', ' ', '　']);
            if !rest_trim.is_empty() && rest_trim.chars().count() <= 24 {
                return Some((*c, lead + l.len()));
            }
        }
    }
    None
}

/// Text that is itself a form label: it ends with a colon or is a known
/// label on its own.
fn looks_like_label(text: &str) -> bool {
    let t = text.trim();
    t.ends_with(':') || t.ends_with('：') || label_class(t).is_some_and(|(_, len)| len >= t.len())
}

/// Values of form labels: to the right of the label, or, when the label
/// heads a column or block, below it.
fn label_values(scanner: &Scanner, lines: &[OcrLine], geo: &Geo) -> Vec<LineHit> {
    let mut out = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let Some((class, label_len)) = label_class(&l.text) else {
            continue;
        };
        if !scanner.masks_class(class) {
            continue;
        }
        let name = "項目名の隣の値";
        let id = "labeled_value";
        if label_len < l.text.len() {
            out.push(LineHit {
                line: i,
                start: label_len,
                end: l.text.len(),
                class,
                rule_id: id.into(),
                rule_name: name.into(),
            });
            continue;
        }
        let in_column = |a: &OcrLine, b: &OcrLine| x_overlap(a, b, h(a));
        let mut below = if class == Class::Personal {
            walk_tight(lines, geo, i, true, 8)
        } else {
            // Column headers ("取引番号", "Key"): table rows are spaced wider.
            walk_rows(lines, geo, i, true, &in_column)
        };
        // In a form, the next label ("Retype password:") ends the values.
        if let Some(k) = below.iter().position(|&j| looks_like_label(&lines[j].text)) {
            below.truncate(k);
        }
        if !below.is_empty() {
            out.extend(
                below
                    .into_iter()
                    .map(|j| LineHit::whole(j, lines, class, id, name)),
            );
            continue;
        }
        // Values to the right: from the label's row down to the next line in
        // the label's own column.
        let lh = h(l);
        let next_in_column = geo
            .by_y
            .iter()
            .map(|&j| &lines[j])
            .filter(|b| b.bbox.y > l.bbox.y + lh / 2 && left_aligned(l, b))
            .map(|b| b.bbox.y)
            .min()
            .unwrap_or(l.bbox.bottom() + lh)
            .min(l.bbox.y + lh * 14);
        let in_band = |b: &OcrLine| {
            let cy = b.bbox.y + h(b) / 2;
            cy >= l.bbox.y - lh / 2 && cy < next_in_column
        };
        // The nearest line to the right fixes the value column.
        let anchor = lines
            .iter()
            .enumerate()
            .filter(|(j, b)| {
                *j != i
                    && b.bbox.x >= l.bbox.right() - 2
                    && b.bbox.x - l.bbox.right() <= lh * 30
                    && in_band(b)
            })
            .min_by_key(|(_, b)| {
                let row = if same_row(l, b) { 0 } else { 1 };
                (row, b.bbox.y, b.bbox.x)
            })
            .map(|(j, _)| j);
        let Some(a) = anchor else { continue };
        for (j, b) in lines.iter().enumerate() {
            if j != i
                && in_band(b)
                && b.bbox.x >= l.bbox.right() - 2
                && left_aligned(&lines[a], b)
                && !looks_like_label(&b.text)
            {
                out.push(LineHit::whole(j, lines, class, id, name));
            }
        }
    }
    out
}

/// Lines stacked with an address line (name, street, building, country).
fn address_blocks(lines: &[OcrLine], geo: &Geo, hits: &[LineHit]) -> Vec<LineHit> {
    let mut seeds: Vec<usize> = hits
        .iter()
        .filter(|x| ADDRESS_RULES.contains(&x.rule_id.as_ref()))
        .map(|x| x.line)
        .collect();
    seeds.sort_unstable();
    seeds.dedup();
    let mut out = Vec::new();
    for s in seeds {
        for down in [false, true] {
            for j in walk_tight(lines, geo, s, down, 6) {
                out.push(LineHit::whole(
                    j,
                    lines,
                    Class::Personal,
                    "address_block",
                    "住所のまとまり",
                ));
            }
        }
    }
    out
}

/// Character-class shape of a text: runs of digits, ASCII letters, kanji and
/// kana collapse to one symbol each, other characters stay.
fn shape(s: &str) -> String {
    let mut out = String::new();
    let mut last = '\0';
    for c in s.trim().chars() {
        let k = if c.is_ascii_digit() {
            '9'
        } else if c.is_ascii_alphabetic() {
            'a'
        } else if is_han(c) {
            'H'
        } else if is_kana(c) {
            'K'
        } else if c.is_whitespace() {
            continue;
        } else {
            c
        };
        if k != last || !matches!(k, '9' | 'a' | 'H' | 'K') {
            out.push(k);
        }
        last = k;
    }
    out
}

fn is_han(c: char) -> bool {
    matches!(c, '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}' | '\u{F900}'..='\u{FAFF}' | '々')
}

fn is_kana(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30FF}' | '\u{31F0}'..='\u{31FF}' | '\u{FF66}'..='\u{FF9F}')
}

/// Cells of a column that look like a cell already found: a table where only
/// some order numbers or names were recognised gets all of them masked.
fn columns(lines: &[OcrLine], geo: &Geo, hits: &[LineHit]) -> Vec<LineHit> {
    let mut covered: HashSet<usize> = HashSet::new();
    let mut seeds = Vec::new();
    for x in hits {
        let t = &lines[x.line].text;
        let total = t.chars().filter(|c| !c.is_whitespace()).count();
        let hit = t[x.start..x.end]
            .chars()
            .filter(|c| !c.is_whitespace())
            .count();
        if total > 0 && hit * 10 >= total * 8 && covered.insert(x.line) {
            seeds.push(x.clone());
        }
    }
    let mut out = Vec::new();
    let mut queue = seeds;
    while let Some(seed) = queue.pop() {
        let sig = shape(&lines[seed.line].text);
        if sig.is_empty() {
            continue;
        }
        for down in [false, true] {
            // Same column and the same shape; other lines in between (a
            // message under each name in a chat list) are skipped.
            let same_cell = |a: &OcrLine, b: &OcrLine| {
                let (ac, bc) = (
                    a.bbox.x + a.bbox.w as i32 / 2,
                    b.bbox.x + b.bbox.w as i32 / 2,
                );
                (left_aligned(a, b) || (ac - bc).abs() <= h(a)) && shape(&b.text) == sig
            };
            for j in walk_rows(lines, geo, seed.line, down, &same_cell) {
                if covered.insert(j) {
                    let hit = LineHit {
                        line: j,
                        start: 0,
                        end: lines[j].text.len(),
                        ..seed.clone()
                    };
                    out.push(hit.clone());
                    queue.push(hit);
                }
            }
        }
    }
    out
}

/// Walk up or down a column whose rows may be up to four line heights
/// apart, as in tables.
fn walk_rows(
    lines: &[OcrLine],
    geo: &Geo,
    start: usize,
    down: bool,
    keep: &dyn Fn(&OcrLine, &OcrLine) -> bool,
) -> Vec<usize> {
    let mut out = Vec::new();
    let mut cur = start;
    while out.len() < 200 {
        let c = &lines[cur];
        let limit = h(c) * 4;
        let next = geo
            .by_y
            .iter()
            .copied()
            .filter(|&j| j != cur && j != start && !out.contains(&j))
            .filter(|&j| {
                let b = &lines[j];
                let g = if down {
                    gap_below(c, b)
                } else {
                    gap_below(b, c)
                };
                g >= -h(c) / 2 && g <= limit && keep(&lines[start], b)
            })
            .min_by_key(|&j| {
                if down {
                    gap_below(c, &lines[j])
                } else {
                    gap_below(&lines[j], c)
                }
            });
        match next {
            Some(j) => {
                out.push(j);
                cur = j;
            }
            None => break,
        }
    }
    out
}

/// Names found anywhere repeat elsewhere: "山田さん" in a header means the
/// lone "山田" in a form field is the same person.
fn names(lines: &[OcrLine], hits: &[LineHit]) -> Vec<LineHit> {
    let mut found: Vec<String> = Vec::new();
    for x in hits {
        if x.class != Class::Personal {
            continue;
        }
        let v = lines[x.line].text[x.start..x.end].trim();
        let from_rule = NAME_RULES.contains(&x.rule_id.as_ref());
        if !from_rule && x.rule_id.as_ref() != "labeled_value" {
            continue;
        }
        let mut core = v.to_string();
        for hnf in HONORIFICS {
            if let Some(s) = core.strip_suffix(hnf) {
                core = s.to_string();
                break;
            }
        }
        // Keep the trailing run of kanji: "お届け先山田" → "山田".
        let tail: String = {
            let rev: Vec<char> = core
                .chars()
                .rev()
                .take_while(|&c| is_han(c) || c == ' ' || c == '　')
                .collect();
            rev.into_iter().rev().collect::<String>().trim().to_string()
        };
        let han_only = !tail.is_empty() && tail.chars().count() <= 6;
        if (from_rule || tail == core.trim()) && han_only {
            found.push(tail.replace([' ', '　'], ""));
        }
    }
    found.sort();
    found.dedup();
    let latin = latin_names(lines, hits);
    let mut out = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        for w in &latin {
            for (s, _) in l.text.match_indices(w.as_str()) {
                let e = s + w.len();
                let before = l.text[..s].chars().next_back();
                let after = l.text[e..].chars().next();
                let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric());
                if !word(before) && !word(after) {
                    out.push(LineHit {
                        line: i,
                        start: s,
                        end: e,
                        class: Class::Personal,
                        rule_id: "same_name".into(),
                        rule_name: "同じ氏名".into(),
                    });
                }
            }
        }
    }
    if found.is_empty() {
        return out;
    }
    for (i, l) in lines.iter().enumerate() {
        let t: String = l.text.trim().replace([' ', '　'], "");
        if t.is_empty() || !t.chars().all(is_han) {
            // Names inside longer text: whole occurrences of names of two or
            // more characters.
            for n in found.iter().filter(|n| n.chars().count() >= 2) {
                for (s, _) in l.text.match_indices(n.as_str()) {
                    out.push(LineHit {
                        line: i,
                        start: s,
                        end: s + n.len(),
                        class: Class::Personal,
                        rule_id: "same_name".into(),
                        rule_name: "同じ氏名".into(),
                    });
                }
            }
            continue;
        }
        let tn = t.chars().count();
        let hit = found.iter().any(|n| {
            // The line is part of a known name ("山田" of "山田太郎"), or a
            // known surname followed by a short given name ("山田" → "山田太郎").
            n.contains(t.as_str()) || (t.starts_with(n.as_str()) && tn <= n.chars().count() + 3)
        });
        if hit {
            out.push(LineHit::whole(
                i,
                lines,
                Class::Personal,
                "same_name",
                "同じ氏名",
            ));
        }
    }
    out
}

/// Parts of names in Latin script found by the name rules ("Anna Weber" →
/// "Anna Weber", "Weber"): the surname alone elsewhere is the same person.
fn latin_names(lines: &[OcrLine], hits: &[LineHit]) -> Vec<String> {
    let mut out = Vec::new();
    for x in hits {
        if !NAME_RULES.contains(&x.rule_id.as_ref()) {
            continue;
        }
        let v = lines[x.line].text[x.start..x.end].trim();
        if !v.chars().any(|c| c.is_ascii_alphabetic()) || v.chars().any(|c| is_han(c) || is_kana(c))
        {
            continue;
        }
        out.push(v.to_string());
        let parts: Vec<&str> = v.split_whitespace().collect();
        if parts.len() >= 2 {
            // Surnames are distinctive; given names alone ("Anna") are not
            // searched for, as they are often ordinary words.
            if let Some(last) = parts.last()
                && last.chars().count() >= 4
            {
                out.push(last.to_string());
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Engine;
    use crate::geometry::Rect;
    use crate::ocr::{MapOptions, detect_in_lines};

    // Every value below is made up.
    fn line(text: &str, x: i32, y: i32, w: u32) -> OcrLine {
        OcrLine {
            text: text.into(),
            bbox: Rect::new(x, y, w, 20),
            char_boxes: None,
            confidence: 0.99,
        }
    }

    fn masked(profile: &str, lines: &[OcrLine]) -> Vec<String> {
        let e = Engine::builtin();
        let p = e.profile(profile).unwrap();
        let d = detect_in_lines(&e.scanner(p), lines, MapOptions::default());
        let mut out: Vec<String> = lines
            .iter()
            .filter(|l| d.iter().any(|x| x.rect.intersects(&l.bbox)))
            .map(|l| l.text.clone())
            .collect();
        out.sort();
        out
    }

    #[test]
    fn form_values_right_of_section_label() {
        let lines = vec![
            line("個人情報詳細", 20, 100, 100),
            line("架空", 400, 100, 40),
            line("見本", 400, 150, 40),
            line("カクウ", 400, 200, 60),
            line("お客様番号", 20, 300, 90),
            line("2468", 400, 300, 50),
            line("メニュー", 20, 500, 80),
        ];
        let m = masked("strict", &lines);
        for v in ["架空", "見本", "カクウ", "2468"] {
            assert!(m.contains(&v.to_string()), "{v} not masked: {m:?}");
        }
        assert!(!m.contains(&"メニュー".to_string()));
    }

    #[test]
    fn address_block_around_postal_code() {
        let lines = vec![
            line("架空 太郎", 100, 100, 80),
            line("見本市見本町", 100, 122, 90),
            line("12-34", 100, 144, 50),
            line("サンプルハイツ", 100, 166, 100),
            line("東京都 100-0000", 100, 188, 120),
            line("日本", 100, 210, 30),
            line("ご注文の商品", 100, 300, 100),
        ];
        let m = masked("ai_upload", &lines);
        assert_eq!(m.len(), 6, "{m:?}");
        assert!(!m.contains(&"ご注文の商品".to_string()));
    }

    #[test]
    fn whole_column_of_ids() {
        let mut lines = vec![line("取引番号", 70, 0, 60)];
        for (i, n) in ["1111", "2222", "3333", "4444"].iter().enumerate() {
            lines.push(line(n, 70, 40 + 38 * i as i32, 40));
        }
        lines.push(line("合計", 300, 0, 40));
        let m = masked("screen_share", &lines);
        assert_eq!(m, ["1111", "2222", "3333", "4444"]);
    }

    #[test]
    fn same_name_elsewhere() {
        let lines = vec![
            line("架空さん", 900, 10, 60),
            line("架空", 400, 300, 30),
            line("架空一郎", 100, 600, 60),
            line("商品", 100, 700, 30),
        ];
        let m = masked("ai_upload", &lines);
        assert_eq!(m, ["架空", "架空さん", "架空一郎"]);
    }

    #[test]
    fn all_text_masks_everything() {
        let e = Engine::builtin();
        let mut p = e.profile("log_analysis").unwrap().clone();
        p.mask_all_text = true;
        let lines = vec![line("hello", 0, 0, 50), line("world", 0, 40, 50)];
        let d = detect_in_lines(&e.scanner(&p), &lines, MapOptions::default());
        assert_eq!(d.len(), 2);
    }

    #[test]
    fn icons_are_not_unreadable_text() {
        let mut icon = line("国", 0, 0, 20);
        icon.confidence = 0.1;
        let mut blank = line("", 200, 0, 18);
        blank.confidence = 0.0;
        // Unreadable text several glyphs wide is still masked.
        let mut smudge = line("xq", 0, 100, 90);
        smudge.confidence = 0.2;
        let lines = vec![
            icon,
            line("その他", 24, 0, 50),
            blank,
            line("Settings", 222, 0, 60),
            smudge,
        ];
        let m = masked("strict", &lines);
        assert_eq!(m, ["xq"]);
    }
}
