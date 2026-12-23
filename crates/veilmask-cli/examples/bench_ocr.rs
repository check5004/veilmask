//! Developer tool: time OCR on an image (whole image and horizontal bands).
//! `cargo run --release -p veilmask-cli --example bench_ocr -- <image> [band_height]`
use std::time::Instant;
use veilmask_core::TextLocator;

fn main() {
    let mut args = std::env::args().skip(1);
    let img = image::open(args.next().expect("image")).unwrap().to_rgb8();
    let band: u32 = args.next().and_then(|s| s.parse().ok()).unwrap_or(120);
    let ocr = veilmask_ocr::PaddleOcr::load_default(&Default::default()).unwrap();
    let _ = ocr.locate(&img); // warm-up
    for _ in 0..2 {
        let t = Instant::now();
        let n = ocr.locate(&img).unwrap().len();
        println!(
            "full {}x{}: {:.2}s, {n} lines",
            img.width(),
            img.height(),
            t.elapsed().as_secs_f64()
        );
    }
    let crop = image::imageops::crop_imm(&img, 0, img.height() / 2, img.width(), band).to_image();
    let t = Instant::now();
    let n = ocr.locate(&crop).unwrap().len();
    println!(
        "band {}x{}: {:.2}s, {n} lines",
        crop.width(),
        band,
        t.elapsed().as_secs_f64()
    );
    let small =
        image::imageops::crop_imm(&img, img.width() / 2, img.height() / 2, 300, band).to_image();
    let t = Instant::now();
    let n = ocr.locate(&small).unwrap().len();
    println!(
        "rect 300x{}: {:.2}s, {n} lines",
        band,
        t.elapsed().as_secs_f64()
    );
}
