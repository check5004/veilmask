# Third-party notices / 同梱物のライセンス

veilmask itself is dual-licensed under **MIT OR Apache-2.0**.
Release archives also contain the following third-party components.

## OCR models — Apache-2.0

| File | Origin | License |
|---|---|---|
| `models/pp-ocrv5_mobile_det.onnx` | PaddleOCR PP-OCRv5 mobile text detection | Apache-2.0 |
| `models/pp-ocrv5_mobile_rec.onnx` | PaddleOCR PP-OCRv5 mobile text recognition (Chinese, English, Japanese) | Apache-2.0 |
| `models/ppocrv5_dict.txt` | PaddleOCR character dictionary | Apache-2.0 |

- Upstream: https://github.com/PaddlePaddle/PaddleOCR (Copyright PaddlePaddle Authors)
- Model cards: https://huggingface.co/PaddlePaddle (e.g. `PP-OCRv5_server_rec_onnx`, license: apache-2.0)
- ONNX files as mirrored by the oar-ocr project: https://www.modelscope.cn/models/greatv/oar-ocr
  (SHA-256 pinned in `scripts/fetch-models.sh`)

veilmask never downloads models at run time.

## FFmpeg — LGPL-2.1-or-later

veilmask starts `ffmpeg` as a separate program; it does not link to FFmpeg
libraries. Each archive's `ffmpeg` is an LGPL build without GPL or non-free
parts. You may replace it with any other FFmpeg build. The FFmpeg license
text is in `FFMPEG-LICENSE.txt`.

**Windows and Linux:** the `ffmpeg` executable is an unmodified **LGPL** build from
https://github.com/BtbN/FFmpeg-Builds. It is a separate program that veilmask
starts as a subprocess. Source code: https://github.com/FFmpeg/FFmpeg —
build scripts: https://github.com/BtbN/FFmpeg-Builds.

**macOS:** `veilmask.app/Contents/MacOS/ffmpeg` is FFmpeg built unmodified
from the official source release by `scripts/build-ffmpeg-macos.sh`
(no `--enable-gpl`, no `--enable-nonfree`, no external libraries; H.264 is
encoded with Apple's VideoToolbox). The exact source archive is attached to
each release as `ffmpeg-<version>-source.tar.xz`; version, checksum and
configure options are in `FFMPEG-SOURCE.txt`.

## ONNX Runtime — MIT

Linked statically through the `ort` crate. Copyright Microsoft Corporation.
https://github.com/microsoft/onnxruntime

The browser version uses the unmodified `onnxruntime-web` package from npm
(`app/vendor/ort-*`), under the same license.

## Mediabunny — MPL-2.0 (browser version)

`app/vendor/mediabunny-*/mediabunny.min.mjs` is the unmodified bundle from the
npm package `mediabunny`, which reads and writes video files in the browser.
Copyright Vanilagy and contributors. The license text is next to the file.
Source code: https://github.com/Vanilagy/mediabunny

## DirectML — Microsoft DirectML license (Windows archive)

`DirectML.dll` is the unmodified DirectML redistributable that ships with the
ONNX Runtime build, used to run OCR on the GPU. Copyright Microsoft
Corporation, distributed under the Microsoft DirectML license terms:
https://www.nuget.org/packages/Microsoft.AI.DirectML (License Info).

## System libraries used on Linux — MIT

The app links dynamically to `libpipewire-0.3` and `libxcb` of the operating
system for screen capture. They are not part of the archive.

## Fonts in the GUI — OFL-1.1 / Ubuntu Font Licence

egui embeds the Ubuntu-Light (Ubuntu Font Licence 1.0), Hack (MIT / Bitstream
Vera) and Noto Emoji / emoji-icon-font (OFL-1.1) fonts through
`epaint_default_fonts`. Japanese text is drawn with fonts already installed on
the operating system.

## App icon and artwork

The icon, logo and banner artwork in `assets/` are part of veilmask (MIT OR
Apache-2.0). The raster masters were generated with OpenAI GPT Image 2.6
(output owned by the project under OpenAI's terms); the logo wordmark uses
outlines of the Inter typeface (SIL OFL 1.1, © The Inter Project Authors).
Details: [assets/README.md](assets/README.md).

## Rust crates

All Rust dependencies are under permissive licenses (MIT, Apache-2.0, BSD-2/3,
ISC, Zlib, Unicode-3.0, BSL-1.0, MPL-2.0 for `option-ext`, unmodified).
Main ones:

| Crate | License |
|---|---|
| egui / eframe | MIT OR Apache-2.0 |
| wasm-bindgen, web-time (browser version) | MIT OR Apache-2.0 |
| oar-ocr | Apache-2.0 |
| ort | MIT OR Apache-2.0 |
| image | MIT OR Apache-2.0 |
| imageproc (browser version) | MIT |
| regex | MIT OR Apache-2.0 |
| rustfft | MIT OR Apache-2.0 |
| xcap (screen capture) | Apache-2.0 |
| pipewire / xcb (Linux screen capture) | MIT |
| mouse_position | MIT |
| arboard | MIT OR Apache-2.0 |
| rfd | MIT |
| sysinfo | MIT |
| winresource (build-time only, Windows icon) | MIT |
| serde / toml | MIT OR Apache-2.0 |

To list every crate with its license: `cargo metadata --format-version 1`
or `cargo about generate` (cargo-about).

## Detection rules

The built-in detection patterns in `crates/veilmask-core/rules/builtin.toml`
were written for this project and are covered by veilmask's own license.
