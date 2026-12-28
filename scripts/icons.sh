#!/usr/bin/env bash
# Generates the app icons for iPhone from assets/icons. Requires rsvg-convert and ImageMagick. Android's icons are in res/drawable/icon_*.xml.
set -euo pipefail
cd "$(dirname "$0")/.."
rsvg-convert -w 1024 assets/icons/v.svg -o ios/icon.png
mkdir -p ios/Icons
for name in fu fuku; do
  for scale in 2 3; do rsvg-convert -w $((60 * scale)) "assets/icons/$name.svg" -o "ios/Icons/icon-${name}60x60@${scale}x.png"; done
done
# iOS doesn't accept icons with an alpha channel.
for file in ios/icon.png ios/Icons/*.png; do magick "$file" -alpha off -strip "PNG24:$file"; done
