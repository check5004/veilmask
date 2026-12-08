//! Developer tool: print OCR lines of an image.
use veilmask_core::TextLocator;
fn main() {
    let p = std::env::args().nth(1).expect("image");
    let img = image::open(p).unwrap().to_rgb8();
    let ocr = veilmask_ocr::PaddleOcr::load_default(&Default::default()).unwrap();
    for l in ocr.locate(&img).unwrap() {
        println!(
            "{:?} {:.2} {:?} boxes={}",
            l.text,
            l.confidence,
            l.bbox,
            l.char_boxes.as_ref().map_or(0, |b| b.len())
        );
    }
}
