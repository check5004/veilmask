//! Developer tool: score automatic masking against the ground truth in
//! `eval/ground-truth/annotations.json`.
//!
//! ```text
//! cargo run --release -p veilmask-cli --example eval_gt -- \
//!     [--gt eval/ground-truth] [--cache target/eval-ocr] \
//!     [--profile strict] [--all-text] [--json out.json] [--detail] [--only 30,41] [--padding 25]
//! ```
//!
//! OCR results are cached per image in `--cache`, so a second run only re-runs
//! the rules and layout heuristics and takes seconds.
//!
//! Scores:
//! - A ground-truth region is *hidden* when masks cover at least half of its
//!   box (`hit@50`), and *fully hidden* when they cover 80 % (`hit@80`).
//!   Only regions of the classes the profile masks are counted.
//! - `overmask` is the share of masked pixels that touch no ground-truth
//!   region of any class (boxes grown by a few pixels, as annotators draw
//!   tight boxes). It is a rough over-masking measure, not an error count:
//!   strict profiles are expected to hide more than the annotators listed.
//! - `cut` is the share of hidden regions (`hit@50`) that still show part of
//!   a character at an edge of the mask: more than 2 % of their ink.
//! - `masked` is the share of all pixels that is masked.
//! - `icon_fp` counts boxes the annotator marked as non-sensitive look-alikes
//!   (mostly icons) that are more than half masked.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use veilmask_core::geometry::Rect;
use veilmask_core::ocr::{
    DEFAULT_PADDING_PERCENT, MapOptions, OcrLine, TextLocator, detect_in_lines,
};
use veilmask_core::{Class, Engine};

struct Args {
    gt: PathBuf,
    cache: PathBuf,
    profile: String,
    json: Option<PathBuf>,
    detail: bool,
    all_text: bool,
    only: Option<Vec<String>>,
    padding: u32,
}

fn parse_args() -> Args {
    let mut a = Args {
        gt: "eval/ground-truth".into(),
        cache: "target/eval-ocr".into(),
        profile: "strict".into(),
        json: None,
        detail: false,
        all_text: false,
        only: None,
        padding: DEFAULT_PADDING_PERCENT,
    };
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        match k.as_str() {
            "--gt" => a.gt = it.next().expect("--gt dir").into(),
            "--cache" => a.cache = it.next().expect("--cache dir").into(),
            "--profile" => a.profile = it.next().expect("--profile id"),
            "--json" => a.json = Some(it.next().expect("--json file").into()),
            "--detail" => a.detail = true,
            "--all-text" => a.all_text = true,
            "--padding" => {
                a.padding = it
                    .next()
                    .and_then(|p| p.parse().ok())
                    .expect("--padding percent")
            }
            "--only" => {
                a.only = Some(
                    it.next()
                        .expect("--only ids")
                        .split(',')
                        .map(|s| format!("{:0>2}", s.trim()))
                        .collect(),
                )
            }
            other => panic!("unknown argument {other}"),
        }
    }
    a
}

fn rect_to_json(r: &Rect) -> Value {
    json!([r.x, r.y, r.w, r.h])
}

fn rect_from_json(v: &Value) -> Rect {
    let n = |i: usize| v[i].as_f64().unwrap_or(0.0);
    Rect::from_corners(
        n(0) as f32,
        n(1) as f32,
        (n(0) + n(2)) as f32,
        (n(1) + n(3)) as f32,
    )
}

fn save_lines(path: &Path, lines: &[OcrLine]) {
    let v: Vec<Value> = lines
        .iter()
        .map(|l| {
            json!({
                "text": l.text,
                "bbox": rect_to_json(&l.bbox),
                "conf": l.confidence,
                "chars": l.char_boxes.as_ref().map(|c| c.iter().map(rect_to_json).collect::<Vec<_>>()),
            })
        })
        .collect();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, serde_json::to_string(&v).unwrap()).unwrap();
}

fn load_lines(path: &Path) -> Option<Vec<OcrLine>> {
    let v: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    Some(
        v.iter()
            .map(|l| OcrLine {
                text: l["text"].as_str().unwrap_or("").to_string(),
                bbox: rect_from_json(&l["bbox"]),
                confidence: l["conf"].as_f64().unwrap_or(0.0) as f32,
                char_boxes: l["chars"]
                    .as_array()
                    .map(|c| c.iter().map(rect_from_json).collect()),
            })
            .collect(),
    )
}

/// A boolean pixel mask of the image.
struct Bitmap {
    w: usize,
    h: usize,
    px: Vec<bool>,
}

impl Bitmap {
    fn new(w: u32, h: u32) -> Bitmap {
        Bitmap {
            w: w as usize,
            h: h as usize,
            px: vec![false; w as usize * h as usize],
        }
    }
    fn clip(&self, r: &Rect) -> (usize, usize, usize, usize) {
        let x0 = r.x.clamp(0, self.w as i32) as usize;
        let y0 = r.y.clamp(0, self.h as i32) as usize;
        let x1 = r.right().clamp(0, self.w as i32) as usize;
        let y1 = r.bottom().clamp(0, self.h as i32) as usize;
        (x0, y0, x1, y1)
    }
    fn fill(&mut self, r: &Rect) {
        let (x0, y0, x1, y1) = self.clip(r);
        for y in y0..y1 {
            self.px[y * self.w + x0..y * self.w + x1].fill(true);
        }
    }
    /// (covered pixels, total pixels) inside `r`.
    fn coverage(&self, r: &Rect) -> (u64, u64) {
        let (x0, y0, x1, y1) = self.clip(r);
        let mut c = 0u64;
        for y in y0..y1 {
            c += self.px[y * self.w + x0..y * self.w + x1]
                .iter()
                .filter(|p| **p)
                .count() as u64;
        }
        (c, ((x1 - x0) * (y1 - y0)) as u64)
    }
    fn count(&self) -> u64 {
        self.px.iter().filter(|p| **p).count() as u64
    }
    fn count_and_not(&self, o: &Bitmap) -> u64 {
        self.px
            .iter()
            .zip(&o.px)
            .filter(|(a, b)| **a && !**b)
            .count() as u64
    }
}

#[derive(Default, Clone)]
struct Tally {
    n: u64,
    hit50: u64,
    hit80: u64,
    cov_sum: f64,
}

impl Tally {
    fn add(&mut self, cov: f64) {
        self.n += 1;
        self.cov_sum += cov;
        if cov >= 0.5 {
            self.hit50 += 1;
        }
        if cov >= 0.8 {
            self.hit80 += 1;
        }
    }
    fn pct(a: u64, n: u64) -> f64 {
        if n == 0 {
            0.0
        } else {
            100.0 * a as f64 / n as f64
        }
    }
    fn line(&self, name: &str) -> String {
        format!(
            "{name:<22} {:>5} {:>7.1}% {:>7.1}% {:>7.1}%",
            self.n,
            Tally::pct(self.hit50, self.n),
            Tally::pct(self.hit80, self.n),
            if self.n == 0 {
                0.0
            } else {
                100.0 * self.cov_sum / self.n as f64
            }
        )
    }
    fn to_json(&self) -> Value {
        json!({"n": self.n, "hit50": self.hit50, "hit80": self.hit80,
               "mean_cov": if self.n == 0 {0.0} else {self.cov_sum / self.n as f64}})
    }
}

/// Share of the ink inside `r` that `mask` leaves visible.
fn visible_ink(im: &image::RgbImage, mask: &Bitmap, r: &Rect) -> f64 {
    let (x0, y0, x1, y1) = mask.clip(r);
    let at = |x: usize, y: usize| im.get_pixel(x as u32, y as u32).0;
    let mut colours: BTreeMap<[u8; 3], u32> = BTreeMap::new();
    for y in y0..y1 {
        for x in x0..x1 {
            *colours.entry(at(x, y).map(|c| c >> 3)).or_default() += 1;
        }
    }
    let Some(paper) = colours.iter().max_by_key(|c| c.1).map(|c| *c.0) else {
        return 0.0;
    };
    let (mut ink, mut seen) = (0u64, 0u64);
    for y in y0..y1 {
        for x in x0..x1 {
            let p = at(x, y);
            let d: u32 = (0..3)
                .map(|c| p[c].abs_diff(paper[c] << 3 | 4) as u32)
                .sum();
            if d > 120 {
                ink += 1;
                seen += !mask.px[y * mask.w + x] as u64;
            }
        }
    }
    seen as f64 / ink.max(1) as f64
}

fn class_of(s: &str) -> Option<Class> {
    Class::ALL
        .into_iter()
        .find(|c| c.tag().eq_ignore_ascii_case(s))
}

fn main() {
    let a = parse_args();
    let ann: Value = serde_json::from_str(
        &std::fs::read_to_string(a.gt.join("annotations.json")).expect("annotations.json"),
    )
    .expect("json");
    let engine = Engine::builtin();
    let mut profile = engine.profile(&a.profile).expect("profile").clone();
    profile.mask_all_text |= a.all_text;
    if let Ok(v) = std::env::var("EVAL_DISABLE") {
        for r in v.split(',').filter(|r| !r.is_empty()) {
            profile.disable_rules.insert(r.to_string());
        }
    }
    let scanner = engine.scanner(&profile);
    let map = MapOptions::default().with_padding_percent(a.padding);
    let mut ocr: Option<veilmask_ocr::PaddleOcr> = None;

    let mut by_class: BTreeMap<String, Tally> = BTreeMap::new();
    let mut by_kind: BTreeMap<String, Tally> = BTreeMap::new();
    let mut by_lang: BTreeMap<String, Tally> = BTreeMap::new();
    let mut total = Tally::default();
    let (mut masked_px, mut over_px, mut icons, mut icon_fp) = (0u64, 0u64, 0u64, 0u64);
    let (mut all_px, mut cut) = (0u64, 0u64);
    let mut per_image = Vec::new();
    let mut misses = Vec::new();
    // rule id -> (masks, masks that touch no ground-truth region)
    let mut rule_stats: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    let mut stray = Vec::new();

    for img in ann["images"].as_array().unwrap() {
        let id = img["id"].as_str().unwrap().to_string();
        if let Some(only) = &a.only
            && !only.contains(&id)
        {
            continue;
        }
        let cache = a.cache.join(format!("{id}.json"));
        let im = image::open(a.gt.join(img["file"].as_str().unwrap()))
            .expect("image")
            .to_rgb8();
        let lines = match load_lines(&cache) {
            Some(l) => l,
            None => {
                let o = ocr.get_or_insert_with(|| {
                    veilmask_ocr::PaddleOcr::load_default(&Default::default()).expect("OCR models")
                });
                let t = std::time::Instant::now();
                let l = o.locate(&im).expect("ocr");
                eprintln!(
                    "OCR {id}: {} lines, {:.1}s",
                    l.len(),
                    t.elapsed().as_secs_f32()
                );
                save_lines(&cache, &l);
                l
            }
        };
        let (w, h) = (
            img["width"].as_u64().unwrap() as u32,
            img["height"].as_u64().unwrap() as u32,
        );
        let dets = detect_in_lines(&scanner, &lines, map);
        let mut mask = Bitmap::new(w, h);
        for d in &dets {
            mask.fill(&d.rect);
        }
        let mut gt_any = Bitmap::new(w, h);
        let lang = img["language"].as_str().unwrap_or("?").to_string();
        let mut img_t = Tally::default();
        for r in img["regions"].as_array().unwrap() {
            let rect = rect_from_json(&r["bbox"]);
            gt_any.fill(&rect.pad(4));
            let cls = r["class"].as_str().unwrap_or("");
            let Some(c) = class_of(cls) else { continue };
            if !profile.classes.contains(&c) {
                continue;
            }
            let (cv, n) = mask.coverage(&rect);
            let cov = if n == 0 { 1.0 } else { cv as f64 / n as f64 };
            let kind = r["kind"].as_str().unwrap_or("?").to_string();
            total.add(cov);
            if cov >= 0.5 && visible_ink(&im, &mask, &rect) > 0.02 {
                cut += 1;
            }
            img_t.add(cov);
            by_class.entry(cls.to_string()).or_default().add(cov);
            by_kind.entry(kind.clone()).or_default().add(cov);
            by_lang.entry(lang.clone()).or_default().add(cov);
            if cov < 0.5 {
                // What the OCR read there, to see why it was missed.
                let read: Vec<String> = lines
                    .iter()
                    .filter(|l| {
                        let i = l.bbox.intersect(&rect).map_or(0, |i| i.area());
                        i * 2 >= l.bbox.area().min(rect.area())
                    })
                    .map(|l| l.text.clone())
                    .collect();
                misses.push(json!({
                    "image": id, "rid": r["id"], "class": cls, "kind": kind,
                    "text": r["text"], "cov": (cov * 100.0).round() / 100.0, "ocr": read,
                }));
            }
        }
        for d in &dets {
            let (cv, n) = gt_any.coverage(&d.rect);
            let e = rule_stats
                .entry(d.rule_id.to_string())
                .or_insert((0u64, 0u64));
            e.0 += 1;
            if n > 0 && cv * 5 < n {
                e.1 += 1;
                if a.detail {
                    let t: Vec<&str> = lines
                        .iter()
                        .filter(|l| l.bbox.intersects(&d.rect))
                        .map(|l| l.text.as_str())
                        .collect();
                    stray.push(json!({"image": id, "rule": d.rule_id.as_ref(), "ocr": t}));
                }
            }
        }
        let m = mask.count();
        let o = mask.count_and_not(&gt_any);
        masked_px += m;
        all_px += w as u64 * h as u64;
        over_px += o;
        let mut img_icon_fp = 0;
        for ns in img["non_sensitive"].as_array().into_iter().flatten() {
            let r = rect_from_json(&ns["bbox"]);
            let (cv, n) = mask.coverage(&r);
            icons += 1;
            if n > 0 && cv * 2 > n {
                icon_fp += 1;
                img_icon_fp += 1;
                if a.detail {
                    let rules: Vec<&str> = dets
                        .iter()
                        .filter(|d| d.rect.intersects(&r))
                        .map(|d| d.rule_id.as_ref())
                        .collect();
                    let texts: Vec<String> = lines
                        .iter()
                        .filter(|l| l.bbox.intersects(&r))
                        .map(|l| {
                            format!(
                                "{:?} {}x{} c{:.2}",
                                l.text, l.bbox.w, l.bbox.h, l.confidence
                            )
                        })
                        .collect();
                    stray.push(json!({"image": id, "rule": "ICON", "what": ns["what"], "by": rules, "texts": texts}));
                }
            }
        }
        per_image.push(json!({
            "id": id, "lang": lang, "type": img["screen_type"],
            "score": img_t.to_json(), "masks": dets.len(),
            "overmask": if m == 0 {0.0} else {o as f64 / m as f64}, "icon_fp": img_icon_fp,
        }));
    }

    println!("profile: {}  ({} images)", a.profile, per_image.len());
    println!(
        "{:<22} {:>5} {:>8} {:>8} {:>8}",
        "", "n", "hit@50", "hit@80", "meancov"
    );
    println!("{}", total.line("ALL"));
    for (k, t) in &by_class {
        println!("{}", t.line(&format!("class:{k}")));
    }
    for (k, t) in &by_lang {
        println!("{}", t.line(&format!("lang:{k}")));
    }
    let overmask = if masked_px == 0 {
        0.0
    } else {
        100.0 * over_px as f64 / masked_px as f64
    };
    let masked = Tally::pct(masked_px, all_px);
    let cut = Tally::pct(cut, total.hit50);
    println!(
        "overmask {overmask:.1}%   icon_fp {icon_fp}/{icons}   cut {cut:.1}%   masked {masked:.2}%"
    );
    if a.detail {
        println!();
        let mut kinds: Vec<_> = by_kind.iter().collect();
        kinds.sort_by_key(|k| std::cmp::Reverse(k.1.n));
        for (k, t) in kinds {
            println!("{}", t.line(&format!("kind:{k}")));
        }
        println!();
        for p in &per_image {
            let s = &p["score"];
            println!(
                "{} {:>3}/{:<3} hit50  overmask {:>4.0}%  icon_fp {}  {}",
                p["id"].as_str().unwrap(),
                s["hit50"],
                s["n"],
                p["overmask"].as_f64().unwrap() * 100.0,
                p["icon_fp"],
                p["type"].as_str().unwrap_or("")
            );
        }
    }
    if let Some(path) = a.json {
        let out = json!({
            "profile": a.profile,
            "all": total.to_json(),
            "class": by_class.iter().map(|(k, t)| (k.clone(), t.to_json())).collect::<BTreeMap<_, _>>(),
            "kind": by_kind.iter().map(|(k, t)| (k.clone(), t.to_json())).collect::<BTreeMap<_, _>>(),
            "lang": by_lang.iter().map(|(k, t)| (k.clone(), t.to_json())).collect::<BTreeMap<_, _>>(),
            "overmask": overmask / 100.0,
            "cut": cut / 100.0,
            "masked": masked / 100.0,
            "icon_fp": icon_fp, "icons": icons,
            "images": per_image,
            "misses": misses,
            "rules": rule_stats.iter().map(|(k, (n, o))| (k.clone(), json!({"masks": n, "outside_gt": o}))).collect::<BTreeMap<_, _>>(),
            "stray": stray,
        });
        std::fs::write(path, serde_json::to_string_pretty(&out).unwrap()).unwrap();
    }
}
