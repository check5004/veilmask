#!/usr/bin/env bash
# Download the PaddleOCR PP-OCRv5 mobile models (Apache-2.0, ONNX conversion
# hosted by the oar-ocr project) and verify their SHA-256.
# Usage: scripts/fetch-models.sh <dest-dir>
set -euo pipefail
DEST="${1:-models}"
mkdir -p "$DEST"
BASE="https://www.modelscope.cn/api/v1/models/greatv/oar-ocr/repo?Revision=master&FilePath="
files=(
  "pp-ocrv5_mobile_det.onnx 1eb7b4f7ab657ebd1c66d5f79bca7497f29768a2e3c15e52daecbba1a8e4a039"
  "pp-ocrv5_mobile_rec.onnx 243a0f06d826761323e9045e9b113ab2c191c3aa50565585e628300b8eda0224"
  "ppocrv5_dict.txt d1979e9f794c464c0d2e0b70a7fe14dd978e9dc644c0e71f14158cdf8342af1b"
)
sha() { if command -v sha256sum >/dev/null; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi; }
for entry in "${files[@]}"; do
  name="${entry%% *}"; want="${entry##* }"
  out="$DEST/$name"
  if [ ! -f "$out" ] || [ "$(sha "$out")" != "$want" ]; then
    echo "downloading $name"
    curl -fsSL --retry 5 --retry-delay 3 -o "$out" "${BASE}${name}"
  fi
  got="$(sha "$out")"
  if [ "$got" != "$want" ]; then
    echo "SHA-256 mismatch for $name: $got" >&2
    exit 1
  fi
done
cat > "$DEST/LICENSE-MODELS.txt" <<'TXT'
The OCR models in this folder are PaddleOCR PP-OCRv5 mobile models
(text detection, text recognition and character dictionary) by the
PaddlePaddle authors, licensed under the Apache License 2.0.
https://github.com/PaddlePaddle/PaddleOCR
ONNX conversion: https://www.modelscope.cn/models/greatv/oar-ocr
TXT
echo "models ready in $DEST"
