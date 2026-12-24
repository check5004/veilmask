#!/usr/bin/env bash
# Rebuild the before/after images and the video on the web page (site/img)
# by running the real veilmask-cli on the sample pages.
# Usage: scripts/site/build-demo.sh <path-to-veilmask-cli>
# Needs Playwright (Chromium), ffmpeg, cwebp and the Noto Sans CJK JP fonts.
set -euo pipefail
CLI="$(realpath "$1")"
HERE="$(cd "$(dirname "$0")" && pwd)"
OUT="$(cd "$HERE/../../site/img" && pwd)"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
webp() { cwebp -quiet -q 80 -resize 1600 0 "$1" -o "$2"; }

node "$HERE/still.cjs" "$HERE/samples/console.html" "$TMP/none.png" 1280 660
webp "$TMP/none.png" "$OUT/demo-none.webp"
for p in log_analysis ai_upload screen_share customer_delivery strict; do
  "$CLI" -p "$p" image "$TMP/none.png" -o "$TMP/$p.png" 2>"$TMP/log" || { cat "$TMP/log" >&2; exit 1; }
  webp "$TMP/$p.png" "$OUT/demo-$p.webp"
done

# Text sample: paste the result into the "text" section of site/index.html.
"$CLI" -p ai_upload text "$HERE/samples/app.log" -o "$TMP/app.masked.log" && cat "$TMP/app.masked.log"

# Original on top, masked below.
node "$HERE/film.cjs" "$HERE/samples/recording.html" "$TMP/rec.mp4" 10
"$CLI" -p screen_share video "$TMP/rec.mp4" -o "$TMP/rec-masked.mp4" --analyze-every 1
ffmpeg -loglevel error -y -i "$TMP/rec.mp4" -i "$TMP/rec-masked.mp4" \
  -filter_complex "[0:v]scale=960:540[a];[1:v]scale=960:540[b];[a][b]vstack" \
  -an -c:v libx264 -preset slow -crf 25 -pix_fmt yuv420p -movflags +faststart "$OUT/video-compare.mp4"
ffmpeg -loglevel error -y -ss 1.5 -i "$OUT/video-compare.mp4" -frames:v 1 "$TMP/poster.png"
cwebp -quiet -q 80 "$TMP/poster.png" -o "$OUT/video-compare.webp"
