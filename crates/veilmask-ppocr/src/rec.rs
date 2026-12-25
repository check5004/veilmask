//! Text recognition: batches of line pictures, CTC decoding, and the place
//! of every character.

use crate::det::{Quad, bounds};
use crate::resize::resize;
use crate::{Batch, Decoded, Runtime, crop};
use image::RgbImage;
use veilmask_core::Rect;
use veilmask_core::ocr::OcrLine;

const HEIGHT: usize = 48;
/// Lines in a batch, as in the desktop app. Lines are padded to the longest
/// in their batch, which can make a difference in what is read.
const BATCH: usize = 4;
/// Columns of the picture in a time step.
const STEP: f32 = 8.0;
const MIN_WIDTH: usize = 320;
const MAX_WIDTH: usize = 3200;
/// Pass on what has been prepared once it is this large.
const MAX_WAITING: usize = 8 << 20;

/// Characters by class number: blank, the dictionary, space.
pub fn characters(dict: &str) -> Vec<char> {
    let own = dict.lines().map(|l| l.chars().next().unwrap_or(' '));
    std::iter::once('\0').chain(own).chain([' ']).collect()
}

fn aspect(img: &RgbImage) -> f32 {
    img.width() as f32 / img.height().max(1) as f32
}

/// A batch and the lines in it: index of the quad, and aspect ratio.
struct Group {
    batch: Batch,
    lines: Vec<(usize, f32)>,
}

pub fn read_lines<R: Runtime>(
    runtime: &R,
    dict: &[char],
    image: &RgbImage,
    quads: &[Quad],
) -> Result<Vec<OcrLine>, String> {
    let mut lines: Vec<OcrLine> = quads
        .iter()
        .map(|q| {
            let (x0, y0, x1, y1) = bounds(q);
            OcrLine {
                text: String::new(),
                bbox: Rect::from_corners(x0, y0, x1, y1),
                char_boxes: None,
                confidence: 0.0,
            }
        })
        .collect();
    let mut crops: Vec<(usize, RgbImage)> = quads
        .iter()
        .enumerate()
        .filter_map(|(i, q)| Some((i, crop::cut(image, q)?)))
        .collect();
    // Lines of similar length together: a batch is as wide as its longest.
    crops.sort_by(|a, b| aspect(&a.1).total_cmp(&aspect(&b.1)));
    let mut waiting: Vec<Group> = Vec::new();
    let mut chunks = crops.chunks(BATCH).peekable();
    while let Some(chunk) = chunks.next() {
        waiting.push(prepare(chunk));
        let size: usize = waiting.iter().map(|g| g.batch.input.len()).sum();
        if size < MAX_WAITING && chunks.peek().is_some() {
            continue;
        }
        let groups = std::mem::take(&mut waiting);
        let (batches, members): (Vec<Batch>, Vec<_>) =
            groups.into_iter().map(|g| (g.batch, g.lines)).unzip();
        let read = runtime.recognize(&batches)?;
        if read.len() != batches.len() {
            return Err(format!("{} of {} batches read", read.len(), batches.len()));
        }
        for ((read, batch), members) in read.iter().zip(&batches).zip(&members) {
            decode(read, dict, batch.w, members, quads, &mut lines)?;
        }
    }
    Ok(lines)
}

fn prepare(crops: &[(usize, RgbImage)]) -> Group {
    let ratio = crops
        .iter()
        .map(|(_, c)| aspect(c))
        .fold(MIN_WIDTH as f32 / HEIGHT as f32, f32::max);
    let w = ((HEIGHT as f32 * ratio) as usize).min(MAX_WIDTH);
    let mut input = vec![0f32; crops.len() * 3 * HEIGHT * w];
    for ((_, c), out) in crops.iter().zip(input.chunks_exact_mut(3 * HEIGHT * w)) {
        fill(c, w, out);
    }
    Group {
        batch: Batch {
            input,
            n: crops.len(),
            w,
        },
        lines: crops.iter().map(|(i, c)| (*i, aspect(c))).collect(),
    }
}

/// Put what was read into `lines`.
fn decode(
    read: &Decoded,
    dict: &[char],
    w: usize,
    members: &[(usize, f32)],
    quads: &[Quad],
    lines: &mut [OcrLine],
) -> Result<(), String> {
    let n = members.len() * read.steps;
    if read.steps == 0 || read.ids.len() != n || read.conf.len() != n {
        return Err(format!(
            "unexpected recognition output ({} steps)",
            read.steps
        ));
    }
    let rows = read
        .ids
        .chunks_exact(read.steps)
        .zip(read.conf.chunks_exact(read.steps));
    for (&(i, aspect), (ids, conf)) in members.iter().zip(rows) {
        let line = &mut lines[i];
        let mut columns = Vec::new();
        let mut last = 0;
        let mut sum = 0.0;
        for (t, (&id, &p)) in ids.iter().zip(conf).enumerate() {
            if id != 0
                && id != last
                && let Some(&ch) = dict.get(id as usize)
            {
                line.text.push(ch);
                columns.push(t);
                sum += p;
            }
            last = id;
        }
        if !columns.is_empty() {
            line.confidence = sum / columns.len() as f32;
            // Lines longer than the limit are squeezed into the picture.
            let width = (HEIGHT as f32 * aspect).min(w as f32);
            let steps = width / STEP;
            line.char_boxes = Some(char_boxes(&quads[i], &line.text, &columns, steps));
        }
    }
    Ok(())
}

/// One line at the left of its slot in the batch, BGR, -1..1.
fn fill(line: &RgbImage, width: usize, out: &mut [f32]) {
    let w = ((HEIGHT as f32 * aspect(line)).ceil() as usize).clamp(1, width);
    let scaled = resize(line, w as u32, HEIGHT as u32);
    for (c, plane) in out.chunks_exact_mut(HEIGHT * width).enumerate() {
        let rows = scaled.as_raw().chunks_exact(w * 3);
        for (to, from) in plane.chunks_exact_mut(width).zip(rows) {
            for (d, p) in to.iter_mut().zip(from.as_chunks::<3>().0) {
                *d = p[2 - c] as f32 / 127.5 - 1.0;
            }
        }
    }
}

fn is_kanji(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x20000..=0x2B81F)
}

/// `columns` are the time steps at which the characters were read, of `steps`
/// that the line itself takes up.
fn char_boxes(quad: &Quad, text: &str, columns: &[usize], steps: f32) -> Vec<Rect> {
    let (x0, y0, x1, y1) = bounds(quad);
    let cell = (x1 - x0) / steps.max(f32::EPSILON);
    let center: Vec<f32> = columns
        .iter()
        .map(|&t| x0 + (t as f32 + 0.5) * cell)
        .collect();
    let half = (x1 - x0) / columns.len() as f32 / 2.0;
    text.chars()
        .enumerate()
        .map(|(i, ch)| {
            let c = center[i];
            let (a, b) = if is_kanji(ch) {
                (c - half, c + half)
            } else {
                let a = if i == 0 {
                    x0
                } else {
                    (center[i - 1] + c) / 2.0
                };
                let b = center.get(i + 1).map_or(x1, |n| (c + n) / 2.0);
                (a, b)
            };
            Rect::from_corners(a.max(x0), y0, b.min(x1), y1)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::det::Point;

    struct Fake;

    impl Runtime for Fake {
        fn detect(&self, _: &[f32], _: usize, _: usize) -> Result<Vec<f32>, String> {
            unreachable!()
        }
        fn recognize(&self, batches: &[Batch]) -> Result<Vec<Decoded>, String> {
            let read = |b: &Batch| {
                assert_eq!(b.input.len(), b.n * 3 * HEIGHT * b.w);
                let mut ids = vec![0; b.w / 8];
                ids[5..8].fill(1); // a
                ids[20] = 1; // a
                ids[21..25].fill(2); // b
                ids[35] = 3; // space
                let ids = ids.repeat(b.n);
                Decoded {
                    steps: b.w / 8,
                    conf: vec![0.5; ids.len()],
                    ids,
                }
            };
            Ok(batches.iter().map(read).collect())
        }
        fn name(&self) -> String {
            "fake".into()
        }
    }

    #[test]
    fn repeated_and_blank_steps_collapse() {
        let dict = characters("a\nb\n");
        assert_eq!(dict, ['\0', 'a', 'b', ' ']);
        let img = RgbImage::new(400, 60);
        let at = |x, y| Point { x, y };
        let quad = [at(0., 0.), at(320., 0.), at(320., 48.), at(0., 48.)];
        let lines = read_lines(&Fake, &dict, &img, &[quad]).unwrap();
        assert_eq!(lines[0].text, "aab ");
        assert_eq!(lines[0].confidence, 0.5);
        let boxes = lines[0].char_boxes.as_ref().unwrap();
        // Steps of 8 pixels: the characters are read around 44, 164, 172 and
        // 284, and share the space between them.
        assert_eq!(boxes[0], Rect::new(0, 0, 104, 48));
        assert_eq!(boxes[1], Rect::new(104, 0, 64, 48));
        assert_eq!(boxes[2], Rect::new(168, 0, 60, 48));
        assert_eq!(boxes[3], Rect::new(228, 0, 92, 48));
    }
}
