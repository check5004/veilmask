//! The portable OCR must read what the desktop app's OCR reads.
//!
//! Needs the models: `VEILMASK_MODELS=models cargo test --release -p
//! veilmask-ppocr`. Without them the test does nothing.

use oar_ocr::core::inference::initialize_ort_environment;
use ort::session::Session;
use ort::value::TensorRef;
use std::path::Path;
use std::sync::Mutex;
use veilmask_core::ocr::OcrLine;
use veilmask_core::{Rect, TextLocator};
use veilmask_ocr::{DET_MODEL, DICT, OcrOptions, PaddleOcr, REC_MODEL};
use veilmask_ppocr::{Batch, Decoded, Options, PpOcr, Runtime};

struct Ort {
    det: Mutex<Session>,
    rec: Mutex<Session>,
}

impl Ort {
    fn open(dir: &Path) -> Ort {
        let load = |f: &str| {
            let env = initialize_ort_environment().unwrap();
            let mut b = Session::builder(&env).unwrap();
            Mutex::new(b.commit_from_file(dir.join(f)).unwrap())
        };
        Ort {
            det: load(DET_MODEL),
            rec: load(REC_MODEL),
        }
    }
}

impl Runtime for Ort {
    fn detect(&self, input: &[f32], w: usize, h: usize) -> Result<Vec<f32>, String> {
        let mut s = self.det.lock().unwrap();
        let t =
            TensorRef::from_array_view(([1usize, 3, h, w], input)).map_err(|e| e.to_string())?;
        let out = s.run(ort::inputs![t]).map_err(|e| e.to_string())?;
        let (_, data) = out[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| e.to_string())?;
        Ok(data.to_vec())
    }

    fn recognize(&self, batches: &[Batch]) -> Result<Vec<Decoded>, String> {
        batches.iter().map(|b| self.read(b)).collect()
    }

    fn name(&self) -> String {
        "test".into()
    }
}

impl Ort {
    fn read(&self, b: &Batch) -> Result<Decoded, String> {
        let mut s = self.rec.lock().unwrap();
        let t = TensorRef::from_array_view(([b.n, 3, 48, b.w], &b.input[..]))
            .map_err(|e| e.to_string())?;
        let out = s.run(ort::inputs![t]).map_err(|e| e.to_string())?;
        let (shape, data) = out[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| e.to_string())?;
        let mut d = Decoded {
            steps: shape[1] as usize,
            ..Default::default()
        };
        for row in data.chunks_exact(shape[2] as usize) {
            let (i, p) = row
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .unwrap();
            d.ids.push(i as u32);
            d.conf.push(*p);
        }
        Ok(d)
    }
}

/// Of the characters in `a`: how many `b` reads in the same line of text, how
/// many of them at the same place (each side within 3 pixels), and all.
fn agreement(a: &[OcrLine], b: &[OcrLine]) -> [usize; 3] {
    let near = |x: i32, y: i32| (x - y).abs() <= 3;
    let across = |p: &Rect, q: &Rect| near(p.x, q.x) && near(p.right(), q.right());
    let [mut read, mut placed, mut all] = [0; 3];
    for l in a {
        let n = l.text.chars().count();
        all += n;
        let Some(twin) = b.iter().find(|m| {
            m.text == l.text
                && across(&m.bbox, &l.bbox)
                && near(m.bbox.y, l.bbox.y)
                && near(m.bbox.bottom(), l.bbox.bottom())
        }) else {
            continue;
        };
        read += n;
        if let (Some(p), Some(q)) = (&twin.char_boxes, &l.char_boxes) {
            placed += p.iter().zip(q).filter(|(p, q)| across(p, q)).count();
        }
    }
    [read, placed, all]
}

#[test]
fn reads_like_the_desktop_app() {
    let Some(dir) = veilmask_ocr::find_models() else {
        eprintln!("skipped: no OCR models");
        return;
    };
    let images = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../eval/ground-truth/images");
    let desktop = PaddleOcr::load(&dir, &OcrOptions::default()).unwrap();
    let dict = std::fs::read_to_string(dir.join(DICT)).unwrap();
    let portable = PpOcr::new(Ort::open(&dir), &dict, Options::default());
    let mut total = [0; 3];
    for name in ["01", "05", "09", "14", "20", "27", "33", "40"] {
        let img = image::open(images.join(format!("{name}.png")))
            .unwrap()
            .to_rgb8();
        let a = desktop.locate(&img).unwrap();
        let b = portable.locate(&img).unwrap();
        let n = agreement(&a, &b);
        println!(
            "{name}: {} read and {} placed of {} characters, {} and {} lines",
            n[0],
            n[1],
            n[2],
            a.len(),
            b.len()
        );
        total = std::array::from_fn(|i| total[i] + n[i]);
    }
    let [read, placed, all] = total.map(|n| n as f64);
    assert!(all > 1000.0);
    assert!(read / all > 0.97, "{read} of {all} are read the same");
    // Less strict: positions that differ by a pixel can make `fit_char_boxes`
    // choose another gap where the glyphs touch.
    assert!(
        placed / all > 0.9,
        "{placed} of {all} are at the same place"
    );
}
