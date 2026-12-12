#!/usr/bin/env bash
# Run from any directory with Inkscape 1.x and ImageMagick 7.
set -euo pipefail
cd "$(dirname "$0")/../.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
assets=app/assets/insignia
mkdir -p "$assets"
# Keep the full mark inside the central safe circle when the OS masks the tile.
for variant in apple maskable; do
  scale=.86
  if [[ $variant == maskable ]]; then scale=.63; fi
  sed -e 's/rx="14"/rx="0"/' \
      -e "s/id=\"citadel\"/id=\"citadel\" transform=\"translate(32 32) scale($scale) translate(-32 -32)\"/" \
      favicon.svg > "$tmp/$variant.svg"
done
render() {
  inkscape "$1" -w "$2" -o "$tmp/out.png"
  magick "$tmp/out.png" -strip "$3"
}
cp favicon.svg app/web/favicon.svg
render favicon.svg 64 favicon.png
cp favicon.png app/web/favicon.png
render favicon.svg 256 "$assets/citadel.png"
for size in 192 512; do
  render favicon.svg "$size" "app/web/icons/Icon-$size.png"
  render "$tmp/maskable.svg" "$size" "app/web/icons/Icon-maskable-$size.png"
done
for file in app/ios/Runner/Assets.xcassets/AppIcon.appiconset/*.png; do
  [[ $file =~ Icon-App-([0-9.]+)x.*@([123])x ]]
  size=$(awk -v pt="${BASH_REMATCH[1]}" -v scale="${BASH_REMATCH[2]}" 'BEGIN {print pt*scale}')
  render "$tmp/apple.svg" "$size" "PNG24:$file"
done
for file in app/macos/Runner/Assets.xcassets/AppIcon.appiconset/*.png; do
  size=${file##*_}
  render favicon.svg "${size%.png}" "$file"
done
for density in mdpi:48 hdpi:72 xhdpi:96 xxhdpi:144 xxxhdpi:192; do
  render favicon.svg "${density#*:}" "app/android/app/src/main/res/mipmap-${density%:*}/ic_launcher.png"
done
magick "$assets/citadel.png" -define icon:auto-resize=256,128,64,48,32,24,16 app/windows/runner/resources/app_icon.ico
# Export fixed cells so icon sizes and baselines match across the set.
names=(gold aether headquarters barracks supply_depot refinery tower
       worker infantry scout tech_weapon tank paladin swarm)
for i in "${!names[@]}"; do
  x=$((i % 7 * 24))
  y=$((i / 7 * 24))
  inkscape tools/icons/insignia.svg --export-area="$x:$y:$((x+24)):$((y+24))" \
    -w 96 -o "$tmp/out.png"
  magick "$tmp/out.png" -strip "$assets/${names[i]}.png"
done
