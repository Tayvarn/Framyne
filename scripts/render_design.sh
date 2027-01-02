#!/bin/bash
# Renders the design reference screens from the app's own Rune scenes, headlessly.
# Usage: scripts/render_design.sh [path-to-framyne]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN="${1:-$ROOT/target/debug/framyne}"
OUT="$ROOT/docs/design"
mkdir -p "$OUT"

if [ -z "${1:-}" ]; then
  # The headless `--snap` CLI lives behind the dev-tools feature (debug/design builds only).
  (cd "$ROOT" && cargo build --features dev-tools >/dev/null)
fi
if [ ! -x "$BIN" ]; then
  echo "Framyne binary not found at $BIN (run: cargo build --features dev-tools)" >&2
  exit 2
fi

SCENES=(
  "01-home:welcome"
  "02-home-empty:empty"
  "03-connecting:connecting"
  "04-password:password"
  "05-failed:failed"
  "06-connected:connected"
  "07-multi-session:multi"
  "08-settings-general:settings"
  "09-settings-appearance:settings-appearance"
  "10-settings-layout:settings-layout"
  "11-settings-shortcuts:settings-shortcuts"
  "12-settings-about:settings-about"
  "13-session-popped:popped"
  "15-home-light:light"
  "16-connected-light:light-connected"
  "17-settings-light:light-settings"
  "18-top-tabs:top-tabs"
  "19-top-tabs-empty:top-tabs-empty"
)

for entry in "${SCENES[@]}"; do
  IFS=: read -r name scene window <<<"$entry"
  echo "rendering $name from scene $scene${window:+ (window $window)}"
  if [ -n "${window:-}" ]; then
    env -u DISPLAY "$BIN" --snap "$OUT/$name.png" --scene "$scene" --window "$window" >/dev/null 2>&1
  else
    env -u DISPLAY "$BIN" --snap "$OUT/$name.png" --scene "$scene" >/dev/null 2>&1
  fi
done

ls -la "$OUT"
