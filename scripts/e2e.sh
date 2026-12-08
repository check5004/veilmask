#!/usr/bin/env bash
# End-to-end test: a scrolling screen recording with fake secrets and GPS
# metadata must come out with every finding masked in every frame and no
# metadata left.
# Usage: scripts/e2e.sh <path-to-veilmask-cli>
set -euo pipefail
CLI="$(realpath "$1")"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
W="$(mktemp -d)"
python3 -I "$ROOT/tests/e2e/gen_video.py" "$W"
ffmpeg -v error -y -framerate 30 -i "$W/frames/f%04d.png" -c:v libx264 -pix_fmt yuv420p -crf 20 \
  -metadata location="+35.6812+139.7671/" -metadata title="secret title" "$W/in.mp4"

"$CLI" -p customer_delivery image "$W/shot.png" -o "$W/shot.masked.png"
"$CLI" -p customer_delivery video "$W/in.mp4" -o "$W/out.mp4" --json > "$W/report.json"
cat "$W/report.json"

python3 -I - "$W/report.json" <<'PY'
import json, sys
r = json.load(open(sys.argv[1]))
assert r["verified"], "verification did not pass"
assert not r["full_frame_masked"], "frames had to be fully masked"
assert not r["fail_closed_frames"], "OCR failed on some frames"
print("report OK: frames=%d leaks_fixed=%d" % (r["frames"], len(r["leak_frames_fixed"])))
PY

if ffmpeg -hide_banner -i "$W/out.mp4" 2>&1 | grep -qiE "location|secret title"; then
  echo "metadata was not removed" >&2
  exit 1
fi
echo "metadata OK"
rm -rf "$W"
