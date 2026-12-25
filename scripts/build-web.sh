#!/usr/bin/env bash
# Build the site with the browser version of veilmask in it.
# Usage: scripts/build-web.sh <out-dir>
#
# <out-dir> gets a copy of site/ plus what is not kept in the repository:
#   app/wasm/     the engine (crates/veilmask-web)
#   app/vendor/   onnxruntime-web and mediabunny, as published on npm
#   app/models/   the OCR models
# Cloudflare Pages runs this to publish https://veilmask.tates.app/.
# Downloads are checked against the SHA-256 below and kept in $WEB_CACHE.
set -euo pipefail
OUT="${1:?usage: scripts/build-web.sh <out-dir>}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CACHE="${WEB_CACHE:-$ROOT/target/web-cache}"
mkdir -p "$OUT" "$CACHE"
OUT="$(cd "$OUT" && pwd)"
CACHE="$(cd "$CACHE" && pwd)"

ORT=1.31.1
MEDIABUNNY=1.66.8
# The same version as in crates/veilmask-web/Cargo.toml.
BINDGEN=0.2.130

# fetch <url> <sha256> <directory name>: unpack a .tgz into $CACHE.
fetch() {
  local dir="$CACHE/$3" file="$CACHE/$3.tgz"
  [ -f "$dir/.done" ] && return
  curl -fsSL --retry 5 --retry-delay 3 -o "$file" "$1"
  echo "$2  $file" | sha256sum -c --quiet
  rm -rf "$dir"
  mkdir "$dir"
  tar -xzf "$file" -C "$dir" --strip-components=1
  touch "$dir/.done"
}

fetch "https://registry.npmjs.org/onnxruntime-web/-/onnxruntime-web-$ORT.tgz" \
  bdccdb9fbb9ab537247c0c734e9b1d2b1b338b4f2a09faa58f0dc1cfa27c312c "ort-$ORT"
fetch "https://registry.npmjs.org/mediabunny/-/mediabunny-$MEDIABUNNY.tgz" \
  250b5175d647f969745d4eab351d39a3a0bd2039eac1c0444ebe87e4d301b2c2 "mediabunny-$MEDIABUNNY"
if [ "$(wasm-bindgen --version 2>/dev/null)" = "wasm-bindgen $BINDGEN" ]; then
  bindgen=wasm-bindgen
else
  fetch "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/$BINDGEN/wasm-bindgen-$BINDGEN-x86_64-unknown-linux-musl.tar.gz" \
    9687f3bb551b9f66f37ed32a40d7913a00f7962db653054e56857bc306c3227f "wasm-bindgen-$BINDGEN"
  bindgen="$CACHE/wasm-bindgen-$BINDGEN/wasm-bindgen"
fi
"$ROOT/scripts/fetch-models.sh" "${VEILMASK_MODELS:-$CACHE/models}"

cp -r "$ROOT/site/." "$OUT/"

cd "$ROOT"
if ! command -v cargo >/dev/null; then
  # The build machines of Cloudflare Pages come without Rust.
  curl -fsSL --retry 5 --retry-delay 3 -o "$CACHE/rustup-init" \
    https://static.rust-lang.org/rustup/archive/1.29.4/x86_64-unknown-linux-gnu/rustup-init
  echo "dd881cd289f588cae10e098b675fe77e2dc66cba7246a2ef2381f33a0f363c13  $CACHE/rustup-init" | sha256sum -c --quiet
  chmod +x "$CACHE/rustup-init"
  "$CACHE/rustup-init" -y --quiet --no-modify-path --profile minimal --default-toolchain 1.100.1
  export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
fi
if command -v rustup >/dev/null; then rustup target add wasm32-unknown-unknown; fi
RUSTFLAGS="-C target-feature=+simd128" \
  cargo build --release --locked -p veilmask-web --target wasm32-unknown-unknown
target="${CARGO_TARGET_DIR:-$ROOT/target}/wasm32-unknown-unknown/release"
"$bindgen" --target web --no-typescript --out-dir "$OUT/app/wasm" "$target/veilmask_web.wasm"

# The folder names carry the version: browsers keep these files forever.
vendor="$OUT/app/vendor/ort-$ORT"
mkdir -p "$vendor"
from="$CACHE/ort-$ORT/dist"
cp "$from/ort.wasm.bundle.min.mjs" "$from/ort.webgpu.bundle.min.mjs" \
  "$from/ort-wasm-simd-threaded.wasm" "$vendor/"
# Too large for Cloudflare Pages as it is (25 MiB per file).
gzip -9nc "$from/ort-wasm-simd-threaded.asyncify.wasm" >"$vendor/ort-wasm-simd-threaded.asyncify.wasm.gz"

vendor="$OUT/app/vendor/mediabunny-$MEDIABUNNY"
mkdir -p "$vendor"
from="$CACHE/mediabunny-$MEDIABUNNY"
cp "$from/dist/bundles/mediabunny.min.mjs" "$from/LICENSE" "$vendor/"

models="$OUT/app/models/ppocrv5"
mkdir -p "$models"
cp "${VEILMASK_MODELS:-$CACHE/models}"/{pp-ocrv5_mobile_det.onnx,pp-ocrv5_mobile_rec.onnx,ppocrv5_dict.txt,LICENSE-MODELS.txt} "$models/"

find "$OUT" -type f -size +25M -print | { ! grep .; } || {
  echo "Cloudflare Pages does not take files larger than 25 MiB" >&2
  exit 1
}
echo "site ready in $OUT"
