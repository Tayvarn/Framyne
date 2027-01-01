#!/bin/sh
# Regenerates Framyne's icon set from branding/icon-rounded.svg and assets/icons/app-icon.svg.
# Needs rsvg-convert and ImageMagick (magick).
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
out="$root/branding/icons"
sq=$(mktemp -d)
trap 'rm -rf "$sq"' EXIT
mkdir -p "$out" "$root/assets/icons"
for size in 16 24 32 48 64 128 256 512 1024; do
  rsvg-convert -w "$size" -h "$size" "$root/branding/icon-rounded.svg" -o "$out/framyne-$size.png"
  rsvg-convert -w "$size" -h "$size" "$root/assets/icons/app-icon.svg" -o "$sq/sq-$size.png"
done
cp "$out/framyne-1024.png" "$root/branding/icon-1024.png"
cp "$out/framyne-512.png" "$root/branding/icon-512.png"
# Windows multi-resolution icon (square; Windows applies its own corner treatment).
magick "$sq/sq-16.png" "$sq/sq-24.png" "$sq/sq-32.png" "$sq/sq-48.png" "$sq/sq-64.png" "$sq/sq-128.png" "$sq/sq-256.png" "$root/assets/icons/framyne.ico"
# macOS .icns container with PNG chunks (rounded artwork with transparent corners).
python3 "$root/scripts/make_icns.py" "$out" "$root/assets/icons/framyne.icns"
rm -f "$root/branding/logo-1024.png" "$root/branding/logo-512.png" "$root/branding/wordmark.png"
