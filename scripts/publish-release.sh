#!/usr/bin/env bash
# Create the GitHub release for a tag, or add archives to the one already there.
# Usage: scripts/publish-release.sh <tag> <dir-with-archives> [notes.md]
# Needs GH_TOKEN, GITHUB_REPOSITORY and GITHUB_SHA.
set -euo pipefail
TAG="$1"; DIST="$2"; NOTES="${3:-}"
WORK="$(mktemp -d)"
gh_release() { gh release "$@" --repo "$GITHUB_REPOSITORY"; }

EXISTS=""
if gh_release view "$TAG" --json assets --jq '.assets[].name' > "$WORK/assets" 2> "$WORK/err"; then
  EXISTS=1
  # Archives must all come from the tagged commit.
  TAGGED="$(gh api "repos/$GITHUB_REPOSITORY/commits/$TAG" --jq .sha)"
  if [ "$TAGGED" != "$GITHUB_SHA" ]; then
    echo "$TAG is $TAGGED but this run built $GITHUB_SHA. Run the workflow on the tag." >&2
    exit 1
  fi
elif ! grep -q "release not found" "$WORK/err"; then
  cat "$WORK/err" >&2
  exit 1
fi

# Checksums: keep the lines of archives that are already published.
(cd "$DIST" && rm -f SHA256SUMS.txt && sha256sum -- *) > "$WORK/new"
: > "$WORK/old"
if grep -qx SHA256SUMS.txt "$WORK/assets"; then
  gh_release download "$TAG" --pattern SHA256SUMS.txt --dir "$WORK/dl"
  cp "$WORK/dl/SHA256SUMS.txt" "$WORK/old"
fi
awk '!seen[$2]++' "$WORK/new" "$WORK/old" | sort -k2 > "$DIST/SHA256SUMS.txt"
cat "$DIST/SHA256SUMS.txt"

# Notes: say so while an archive is missing.
ARGS=()
if [ -n "$NOTES" ] && [ -f "$NOTES" ]; then
  MISSING=""
  for P in windows-x64:Windows macos-arm64:macOS linux-x64:Linux; do
    if ! grep -q -- "-${P%%:*}\." "$DIST/SHA256SUMS.txt"; then MISSING="${MISSING:+$MISSING・}${P#*:}"; fi
  done
  {
    if [ -n "$MISSING" ]; then
      printf '> **%s 版は準備中です。** ビルドできしだい、このページに追加します。\n\n' "$MISSING"
    fi
    cat "$NOTES"
  } > "$WORK/notes.md"
  ARGS=(--notes-file "$WORK/notes.md")
fi

if [ -n "$EXISTS" ]; then
  gh_release upload "$TAG" "$DIST"/* --clobber
  if [ ${#ARGS[@]} -gt 0 ]; then gh_release edit "$TAG" "${ARGS[@]}"; fi
else
  if [ ${#ARGS[@]} -eq 0 ]; then ARGS=(--generate-notes); fi
  gh_release create "$TAG" "$DIST"/* --title "veilmask $TAG" --target "$GITHUB_SHA" "${ARGS[@]}"
fi
