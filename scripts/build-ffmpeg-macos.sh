#!/usr/bin/env bash
# Build an LGPL-only FFmpeg for macOS from the official source release and
# put it into a release bundle.
#
# Pre-built macOS FFmpeg downloads are usually GPL builds (with x264/x265),
# so the macOS archive gets its own build: no --enable-gpl, no
# --enable-nonfree, no external libraries (--disable-autodetect), only
# Apple's own VideoToolbox/AudioToolbox and the system zlib. H.264 is
# encoded with VideoToolbox; FFmpeg's own MPEG-4 encoder is the fallback.
#
# FFmpeg runs as a separate program; veilmask does not link to it.
#
# Usage: scripts/build-ffmpeg-macos.sh <dest-dir> [<dir-for-the-source-tarball>]
# The build is cached in $FFMPEG_CACHE (default ~/.cache/veilmask-ffmpeg).
set -euo pipefail
VERSION="9.1"
SHA256="1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433"
DEST="$1"; SRC_OUT="${2:-}"
TARBALL="ffmpeg-$VERSION.tar.xz"
URL="https://ffmpeg.org/releases/$TARBALL"
CACHE="${FFMPEG_CACHE:-$HOME/.cache/veilmask-ffmpeg}/$VERSION-$(uname -m)"
CONFIG=(
  --disable-autodetect
  --enable-videotoolbox --enable-audiotoolbox --enable-zlib
  --disable-doc --disable-ffplay --disable-ffprobe --disable-network --disable-debug
  --extra-cflags=-mmacosx-version-min=12.0 --extra-ldflags=-mmacosx-version-min=12.0
)
mkdir -p "$CACHE" "$DEST"

if [ ! -f "$CACHE/$TARBALL" ]; then
  curl -fsSL --retry 5 -o "$CACHE/$TARBALL.part" "$URL"
  mv "$CACHE/$TARBALL.part" "$CACHE/$TARBALL"
fi
echo "$SHA256  $CACHE/$TARBALL" | shasum -a 256 -c - >/dev/null

if [ ! -x "$CACHE/ffmpeg" ]; then
  B="$(mktemp -d)"
  tar -xf "$CACHE/$TARBALL" -C "$B"
  (
    cd "$B/ffmpeg-$VERSION"
    ./configure "${CONFIG[@]}"
    make -j"$(sysctl -n hw.ncpu)" ffmpeg
  )
  cp "$B/ffmpeg-$VERSION/ffmpeg" "$CACHE/ffmpeg"
  cp "$B/ffmpeg-$VERSION/COPYING.LGPLv2.1" "$CACHE/COPYING.LGPLv2.1"
  rm -rf "$B"
  # Stripping can break the linker's ad-hoc signature, without which Apple
  # silicon refuses to run the program.
  codesign --force --sign - "$CACHE/ffmpeg"
fi

# Refuse anything but an LGPL build.
"$CACHE/ffmpeg" -hide_banner -L | grep -q "Lesser General Public License" \
  || { echo "ffmpeg is not an LGPL build" >&2; exit 1; }
if "$CACHE/ffmpeg" -hide_banner -buildconf | grep -qE -- "--enable-(gpl|nonfree)"; then
  echo "ffmpeg was configured with GPL or non-free parts" >&2; exit 1
fi

cp "$CACHE/ffmpeg" "$DEST/ffmpeg"
cp "$CACHE/COPYING.LGPLv2.1" "$DEST/FFMPEG-LICENSE.txt"
cat > "$DEST/FFMPEG-SOURCE.txt" <<TXT
The bundled ffmpeg executable is FFmpeg $VERSION, built unmodified from the
official source release under the LGPL 2.1 or later.

Source: $URL
SHA-256: $SHA256
The same source archive is attached to the veilmask release as
ffmpeg-$VERSION-source.tar.xz.

Configured with:
  ${CONFIG[*]}
Build script: scripts/build-ffmpeg-macos.sh in https://github.com/check5004/veilmask

You may replace this file with any other ffmpeg build.
TXT
if [ -n "$SRC_OUT" ]; then
  mkdir -p "$SRC_OUT"
  cp "$CACHE/$TARBALL" "$SRC_OUT/ffmpeg-$VERSION-source.tar.xz"
fi
echo "ffmpeg $VERSION (LGPL) ready in $DEST"
