#!/usr/bin/env bash
# Assemble a release archive.
# Usage: scripts/package.sh <windows|linux|macos> <target-triple> <version> <out-dir>
set -euo pipefail
OS="$1"; TARGET="$2"; VERSION="$3"; OUT="$4"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN="$ROOT/target/$TARGET/release"
mkdir -p "$OUT"
STAGE="$(mktemp -d)"
docs() {
  cp "$ROOT/README.md" "$ROOT/LICENSE-MIT" "$ROOT/LICENSE-APACHE" "$ROOT/THIRD_PARTY_NOTICES.md" "$1/"
  cp "$ROOT/examples/config.toml" "$1/config.example.toml"
}
case "$OS" in
  windows)
    D="$STAGE/veilmask"; mkdir -p "$D"
    cp "$BIN/veilmask.exe" "$BIN/veilmask-cli.exe" "$D/"
    # OCR on the GPU (DirectML) needs the DirectML.dll that came with the
    # ONNX Runtime build; the copy in Windows itself is often too old.
    CACHE=""
    if [ -n "${LOCALAPPDATA:-}" ]; then CACHE="$(cygpath -u "$LOCALAPPDATA" 2>/dev/null || echo "$LOCALAPPDATA")/ort.pyke.io"; fi
    DML="$(find "$ROOT/target" ${CACHE:+"$CACHE"} -name DirectML.dll 2>/dev/null | head -n1 || true)"
    if [ -z "$DML" ]; then echo "DirectML.dll not found" >&2; exit 1; fi
    cp "$DML" "$D/"
    "$ROOT/scripts/fetch-models.sh" "$D/models"
    "$ROOT/scripts/fetch-ffmpeg.sh" windows "$D"
    docs "$D"
    NAME="veilmask-$VERSION-windows-x64.zip"
    (cd "$STAGE" && 7z a -tzip -bso0 "$OUT/$NAME" veilmask)
    ;;
  linux)
    D="$STAGE/veilmask"; mkdir -p "$D"
    cp "$BIN/veilmask" "$BIN/veilmask-cli" "$D/"
    cp "$ROOT/assets/icon/png/veilmask-512.png" "$D/veilmask.png"
    cp "$ROOT/assets/linux/veilmask.desktop" "$D/"
    "$ROOT/scripts/fetch-models.sh" "$D/models"
    "$ROOT/scripts/fetch-ffmpeg.sh" linux "$D"
    docs "$D"
    NAME="veilmask-$VERSION-linux-x64.tar.gz"
    tar -czf "$OUT/$NAME" -C "$STAGE" veilmask
    ;;
  macos)
    APP="$STAGE/veilmask.app/Contents"
    mkdir -p "$APP/MacOS" "$APP/Resources"
    cp "$BIN/veilmask" "$BIN/veilmask-cli" "$APP/MacOS/"
    cp "$ROOT/assets/icon/veilmask.icns" "$APP/Resources/veilmask.icns"
    "$ROOT/scripts/fetch-models.sh" "$APP/Resources/models"
    # LGPL FFmpeg built from source; its source archive goes next to the
    # release archive.
    "$ROOT/scripts/build-ffmpeg-macos.sh" "$APP/MacOS" "$OUT"
    mv "$APP/MacOS/FFMPEG-LICENSE.txt" "$APP/MacOS/FFMPEG-SOURCE.txt" "$STAGE/"
    cat > "$APP/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>veilmask</string>
  <key>CFBundleDisplayName</key><string>veilmask</string>
  <key>CFBundleIdentifier</key><string>io.github.check5004.veilmask</string>
  <key>CFBundleVersion</key><string>${VERSION#v}</string>
  <key>CFBundleShortVersionString</key><string>${VERSION#v}</string>
  <key>CFBundleExecutable</key><string>veilmask</string>
  <key>CFBundleIconFile</key><string>veilmask</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
    docs "$STAGE"
    NAME="veilmask-$VERSION-macos-arm64.zip"
    (cd "$STAGE" && zip -qry "$OUT/$NAME" veilmask.app README.md LICENSE-MIT LICENSE-APACHE THIRD_PARTY_NOTICES.md config.example.toml FFMPEG-LICENSE.txt FFMPEG-SOURCE.txt)
    ;;
esac
echo "$OUT/$NAME"
