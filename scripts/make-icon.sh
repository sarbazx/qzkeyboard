#!/bin/sh
# Regenerate assets/icon.png (1024 px) and assets/AppIcon.icns from
# assets/logo.svg. macOS only: needs qlmanage, iconutil and ImageMagick.
set -eu
cd "$(dirname "$0")/.."

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# Quick Look renders the SVG faithfully (clip paths, gradients) but on an
# opaque white background, so mask it back to the keycap's rounded square.
# macOS icon grid: 824 px artwork centred on a 1024 px canvas.
qlmanage -t -s 824 -o "$tmp" assets/logo.svg >/dev/null 2>&1
# Keycap body in logo.svg: x/y 24..488 of 512, rx 96 → scale 824/512.
magick -size 824x824 xc:none -fill white \
    -draw "roundrectangle 38.6,38.6 785.4,785.4 154.5,154.5" "$tmp/mask.png"
magick "$tmp/logo.svg.png" "$tmp/mask.png" -compose DstIn -composite -compose Over \
    -background none -gravity center -extent 1024x1024 assets/icon.png

set=$tmp/AppIcon.iconset
mkdir "$set"
for s in 16 32 128 256 512; do
    magick assets/icon.png -resize ${s}x${s} "$set/icon_${s}x${s}.png"
    magick assets/icon.png -resize $((s * 2))x$((s * 2)) "$set/icon_${s}x${s}@2x.png"
done
iconutil -c icns -o assets/AppIcon.icns "$set"
echo "wrote assets/icon.png and assets/AppIcon.icns"
