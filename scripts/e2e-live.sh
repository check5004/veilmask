#!/usr/bin/env bash
# Live masking test: play a scrolling screen with fake secrets through the live
# masker and check that no secret is visible in any frame it shows.
# Usage: scripts/e2e-live.sh <path-to-veilmask-cli> <path-to-live_video>
set -euo pipefail
CLI="$(realpath "$1")"
LIVE="$(realpath "$2")"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
W="$(mktemp -d)"
python3 -I "$ROOT/tests/e2e/gen_video.py" "$W"
ffmpeg -v error -y -framerate 30 -i "$W/frames/f%04d.png" -c:v libx264 -pix_fmt yuv420p -crf 12 "$W/in.mp4"

"$LIVE" "$W/in.mp4" "$W/live.mp4" customer_delivery --every-frame
"$CLI" -p customer_delivery video "$W/live.mp4" --check-only
rm -rf "$W"
