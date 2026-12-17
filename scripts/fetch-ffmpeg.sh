#!/usr/bin/env bash
# Download an LGPL build of FFmpeg (BtbN/FFmpeg-Builds) for bundling.
# FFmpeg runs as a separate program; veilmask does not link to it.
# Usage: scripts/fetch-ffmpeg.sh <windows|linux> <dest-dir>
set -euo pipefail
OS="$1"; DEST="$2"
URL_BASE="https://github.com/BtbN/FFmpeg-Builds/releases/download/latest"
TMP="$(mktemp -d)"
mkdir -p "$DEST"
# unzip is not in every Git Bash; Windows runners have 7-Zip.
extract_zip() {
  if command -v unzip >/dev/null 2>&1; then unzip -q "$1" -d "$2"
  elif command -v 7z >/dev/null 2>&1; then 7z x -y -bso0 -bsp0 "-o$2" "$1"
  else python3 -c 'import sys, zipfile; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])' "$1" "$2"
  fi
}
case "$OS" in
  windows)
    curl -fsSL --retry 5 -o "$TMP/ff.zip" "$URL_BASE/ffmpeg-master-latest-win64-lgpl.zip"
    extract_zip "$TMP/ff.zip" "$TMP"
    cp "$TMP"/ffmpeg-*/bin/ffmpeg.exe "$DEST/"
    cp "$TMP"/ffmpeg-*/LICENSE.txt "$DEST/FFMPEG-LICENSE.txt" 2>/dev/null || echo "FFmpeg is licensed under the LGPL 2.1 or later: https://ffmpeg.org/legal.html" > "$DEST/FFMPEG-LICENSE.txt"
    ;;
  linux)
    curl -fsSL --retry 5 -o "$TMP/ff.tar.xz" "$URL_BASE/ffmpeg-master-latest-linux64-lgpl.tar.xz"
    tar -xf "$TMP/ff.tar.xz" -C "$TMP"
    cp "$TMP"/ffmpeg-*/bin/ffmpeg "$DEST/"
    cp "$TMP"/ffmpeg-*/LICENSE.txt "$DEST/FFMPEG-LICENSE.txt" 2>/dev/null || echo "FFmpeg is licensed under the LGPL 2.1 or later: https://ffmpeg.org/legal.html" > "$DEST/FFMPEG-LICENSE.txt"
    ;;
  *) echo "unknown OS $OS" >&2; exit 1 ;;
esac
cat > "$DEST/FFMPEG-SOURCE.txt" <<'TXT'
The bundled ffmpeg executable is an LGPL build from
https://github.com/BtbN/FFmpeg-Builds (release "latest").
FFmpeg source code: https://ffmpeg.org/download.html and
https://github.com/FFmpeg/FFmpeg ; build scripts: https://github.com/BtbN/FFmpeg-Builds
You may replace this file with any other ffmpeg build.
TXT
rm -rf "$TMP"
