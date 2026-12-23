//! Developer tool: print per-frame analysis results of a video.
use veilmask_core::Engine;
use veilmask_ocr::{OcrOptions, PaddleOcr};
use veilmask_video::{Analyzer, AnalyzerOptions, ffmpeg};

fn main() {
    let input = std::env::args().nth(1).expect("video path");
    let from: usize = std::env::args()
        .nth(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let to: usize = std::env::args()
        .nth(3)
        .and_then(|s| s.parse().ok())
        .unwrap_or(usize::MAX);
    let e = Engine::builtin();
    let p = e.profile("customer_delivery").unwrap().clone();
    let ocr = PaddleOcr::load_default(&OcrOptions::default()).unwrap();
    let ff = ffmpeg::find_ffmpeg().unwrap();
    let info = ffmpeg::probe(&ff, input.as_ref()).unwrap();
    let mut r = ffmpeg::FrameReader::open(&ff, input.as_ref(), &info).unwrap();
    let mut a = Analyzer::new(&ocr, e.scanner(&p), AnalyzerOptions::default());
    let mut i = 0;
    while let Some(f) = r.next_frame().unwrap() {
        let t = std::time::Instant::now();
        let res = a.analyze(&f);
        let ms = t.elapsed().as_millis();
        if i >= from && i <= to {
            let ids: Vec<String> = res
                .detections
                .iter()
                .map(|d| format!("{}@{}", d.rule_id, d.rect.y))
                .collect();
            println!(
                "{i:4} {ms:5}ms {:?} shift={:?} area={} n={}",
                res.kind,
                res.shift,
                res.ocr_area,
                ids.len()
            );
        }
        i += 1;
    }
}
