//! Developer tool: show which OCR lines of an image a profile masks.
//!
//! `cargo run --release -p veilmask-cli --example mask_report -- <image> [profile]`
//! Lines marked `  ` stay visible; `##` are masked.
use veilmask_core::ocr::{MapOptions, detect_in_lines};
use veilmask_core::{Engine, TextLocator};

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("image");
    let profile = args.next().unwrap_or_else(|| "strict".into());
    let img = image::open(path).unwrap().to_rgb8();
    let ocr = veilmask_ocr::PaddleOcr::load_default(&Default::default()).unwrap();
    let lines = ocr.locate(&img).unwrap();
    let engine = Engine::builtin();
    let p = engine.profile(&profile).expect("profile");
    let scanner = engine.scanner(p);
    let dets = detect_in_lines(&scanner, &lines, MapOptions::default());
    for l in &lines {
        let hit: Vec<&str> = dets
            .iter()
            .filter(|d| d.rect.intersects(&l.bbox))
            .map(|d| d.rule_id.as_ref())
            .collect();
        let mark = if hit.is_empty() { "  " } else { "##" };
        let found: Vec<String> = scanner
            .scan(&l.text)
            .iter()
            .map(|f| format!("{}={:?}", f.rule_id, &l.text[f.start..f.end]))
            .collect();
        println!(
            "{mark} {:.2} {}x{}@{},{} {:?} {:?} {}",
            l.confidence,
            l.bbox.w,
            l.bbox.h,
            l.bbox.x,
            l.bbox.y,
            l.text,
            hit,
            found.join(" ")
        );
    }
}
