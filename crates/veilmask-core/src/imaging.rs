//! Applying masks to pixels, and loading/saving images without metadata.

use crate::class::Class;
use crate::geometry::Rect;
use crate::profile::ImageStyle;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Rgb, RgbImage, RgbaImage};
use std::io::{BufWriter, Cursor, Seek, Write};
use std::path::Path;

/// A rectangle to mask, with the style to use.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MaskOp {
    pub rect: Rect,
    pub class: Class,
    pub style: ImageStyle,
}

/// Colour of solid masks.
pub const SOLID_COLOR: [u8; 3] = [16, 16, 16];

/// Minimum mosaic block size in pixels. Fine mosaics of short strings can be
/// reversed by brute force, so blocks are never smaller than this, and never
/// smaller than half the region height.
pub const MIN_MOSAIC_BLOCK: u32 = 16;

pub fn apply_masks_rgb(img: &mut RgbImage, ops: &[MaskOp]) {
    let (w, h) = img.dimensions();
    for op in ops {
        let Some(r) = op.rect.clip(w, h) else {
            continue;
        };
        let style = if op.class == Class::Secret {
            ImageStyle::Solid
        } else {
            op.style
        };
        match style {
            ImageStyle::Solid => fill_rgb(img, r, SOLID_COLOR),
            ImageStyle::Mosaic => mosaic_rgb(img, r),
        }
    }
}

pub fn apply_masks_rgba(img: &mut RgbaImage, ops: &[MaskOp]) {
    // Work on RGB and force alpha to opaque inside masks so that a
    // transparent pixel can never reveal what was under the mask.
    let (w, h) = img.dimensions();
    let mut rgb = DynamicImage::ImageRgba8(img.clone()).to_rgb8();
    apply_masks_rgb(&mut rgb, ops);
    for op in ops {
        let Some(r) = op.rect.clip(w, h) else {
            continue;
        };
        for y in r.y as u32..r.bottom() as u32 {
            for x in r.x as u32..r.right() as u32 {
                let p = rgb.get_pixel(x, y);
                img.put_pixel(x, y, image::Rgba([p[0], p[1], p[2], 255]));
            }
        }
    }
}

fn fill_rgb(img: &mut RgbImage, r: Rect, c: [u8; 3]) {
    for y in r.y as u32..r.bottom() as u32 {
        for x in r.x as u32..r.right() as u32 {
            img.put_pixel(x, y, Rgb(c));
        }
    }
}

fn mosaic_rgb(img: &mut RgbImage, r: Rect) {
    let block = MIN_MOSAIC_BLOCK.max(r.h / 2).max(1);
    let mut by = r.y as u32;
    while by < r.bottom() as u32 {
        let bh = block.min(r.bottom() as u32 - by);
        let mut bx = r.x as u32;
        while bx < r.right() as u32 {
            let bw = block.min(r.right() as u32 - bx);
            let mut sum = [0u64; 3];
            for y in by..by + bh {
                for x in bx..bx + bw {
                    let p = img.get_pixel(x, y);
                    for i in 0..3 {
                        sum[i] += p[i] as u64;
                    }
                }
            }
            let n = (bw * bh) as u64;
            let avg = [(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8];
            fill_rgb(img, Rect::new(bx as i32, by as i32, bw, bh), avg);
            bx += bw;
        }
        by += bh;
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ImageIoError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("image error: {0}")]
    Image(#[from] image::ImageError),
    #[error("unsupported output format: {0}")]
    Unsupported(String),
}

/// Decode an image and apply its EXIF orientation, so that the pixels look
/// the same as in a viewer once the metadata is gone.
pub fn load_oriented(path: &Path) -> Result<DynamicImage, ImageIoError> {
    let bytes = std::fs::read(path)?;
    load_oriented_bytes(&bytes)
}

pub fn load_oriented_bytes(bytes: &[u8]) -> Result<DynamicImage, ImageIoError> {
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut decoder = reader.into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut img = DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(orientation);
    Ok(img)
}

/// Encode only the pixels: no EXIF, GPS, XMP, ICC text chunks or comments
/// are written. The `image` encoders never copy metadata from the source.
pub fn save_clean(img: &DynamicImage, path: &Path) -> Result<(), ImageIoError> {
    let format = ImageFormat::from_path(path)
        .map_err(|_| ImageIoError::Unsupported(path.display().to_string()))?;
    let file = std::fs::File::create(path)?;
    write_clean(img, &mut BufWriter::new(file), format)
}

/// [`save_clean`] into memory. `ext` is the file name extension.
pub fn encode_clean(img: &DynamicImage, ext: &str) -> Result<Vec<u8>, ImageIoError> {
    let format =
        ImageFormat::from_extension(ext).ok_or_else(|| ImageIoError::Unsupported(ext.into()))?;
    let mut buf = Cursor::new(Vec::new());
    write_clean(img, &mut buf, format)?;
    Ok(buf.into_inner())
}

fn write_clean<W: Write + Seek>(
    img: &DynamicImage,
    w: &mut W,
    format: ImageFormat,
) -> Result<(), ImageIoError> {
    match format {
        ImageFormat::Jpeg => {
            let enc = JpegEncoder::new_with_quality(w, 92);
            img.to_rgb8().write_with_encoder(enc)?;
        }
        ImageFormat::Png | ImageFormat::Bmp | ImageFormat::Tiff | ImageFormat::Gif => {
            img.write_to(w, format)?;
        }
        ImageFormat::WebP => {
            // The pure-Rust WebP encoder is lossless and needs RGB(A)8.
            img.to_rgba8().write_to(w, ImageFormat::WebP)?;
        }
        other => return Err(ImageIoError::Unsupported(format!("{other:?}"))),
    }
    Ok(())
}

/// Encode to PNG bytes (used for clipboard export and previews).
pub fn encode_png(img: &DynamicImage) -> Result<Vec<u8>, ImageIoError> {
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Png)?;
    Ok(buf.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solid_mask_covers_pixels() {
        let mut img = RgbImage::from_pixel(20, 20, Rgb([255, 255, 255]));
        apply_masks_rgb(
            &mut img,
            &[MaskOp {
                rect: Rect::new(5, 5, 5, 5),
                class: Class::Personal,
                style: ImageStyle::Solid,
            }],
        );
        assert_eq!(img.get_pixel(5, 5).0, SOLID_COLOR);
        assert_eq!(img.get_pixel(9, 9).0, SOLID_COLOR);
        assert_eq!(img.get_pixel(10, 10).0, [255, 255, 255]);
    }

    #[test]
    fn secret_is_never_mosaic() {
        let mut img = RgbImage::from_fn(32, 32, |x, _| Rgb([(x * 8) as u8, 0, 0]));
        apply_masks_rgb(
            &mut img,
            &[MaskOp {
                rect: Rect::new(0, 0, 32, 32),
                class: Class::Secret,
                style: ImageStyle::Mosaic,
            }],
        );
        assert!(img.pixels().all(|p| p.0 == SOLID_COLOR));
    }

    #[test]
    fn metadata_is_dropped() {
        // JPEG with an APP1/EXIF segment containing a marker string.
        let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(8, 8, Rgb([10, 20, 30])));
        let dir = std::env::temp_dir().join(format!("veilmask-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("src.jpg");
        img.save(&src).unwrap();
        let mut bytes = std::fs::read(&src).unwrap();
        let payload = b"Exif\0\0GPS-SECRET-MARKER";
        let len = (payload.len() + 2) as u16;
        let mut seg = vec![0xFF, 0xE1, (len >> 8) as u8, len as u8];
        seg.extend_from_slice(payload);
        bytes.splice(2..2, seg);
        std::fs::write(&src, &bytes).unwrap();

        let loaded = load_oriented(&src).unwrap();
        let out = dir.join("out.jpg");
        save_clean(&loaded, &out).unwrap();
        let out_bytes = std::fs::read(&out).unwrap();
        let hay = String::from_utf8_lossy(&out_bytes);
        assert!(!hay.contains("GPS-SECRET-MARKER"));
        assert!(!hay.contains("Exif"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
