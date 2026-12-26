#!/bin/sh
# Exercise the native packaging helper, then relocate a complete signed bundle.
set -eu
cd "$(dirname "$0")/.."
root=$PWD
work=$(mktemp -d "${TMPDIR:-/tmp}/diva-package-test.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
helper="$work/bundle"
xcrun clang -fobjc-arc -mmacosx-version-min=13.0 -framework Foundation -framework CoreGraphics \
    -framework ImageIO scripts/macos/bundle.m -o "$helper"
mkdir "$work/Diva.iconset"
"$helper" icon "$work/Diva.iconset"
iconutil -c icns "$work/Diva.iconset" -o "$work/Diva.icns"
test -s "$work/Diva.icns"
for size in 16 32 128 256 512; do
    for scale in 1 2; do
        suffix=""
        if [ "$scale" = 2 ]; then suffix="@2x"; fi
        file="$work/Diva.iconset/icon_${size}x$size$suffix.png"
        width=$(sips -g pixelWidth "$file" | awk '/pixelWidth/ {print $2}')
        test "$width" = "$((size*scale))"
    done
done
mkdir "$work/next"
printf 'unmanaged' > "$work/next/marker"
"$helper" publish "$work/next" "$work/current"
mkdir "$work/next"
printf 'replacement' > "$work/next/marker"
if "$helper" publish "$work/next" "$work/current" 2>/dev/null; then exit 1; fi
test "$(cat "$work/current/marker")" = unmanaged
mkdir "$work/current/Contents"
identity="$work/current/Contents/Info.plist"
plutil -create xml1 "$identity"
plutil -insert CFBundleIdentifier -string com.diva.music "$identity"
plutil -insert DivaLocalBuild -bool YES "$identity"
"$helper" publish "$work/next" "$work/current"
test "$(cat "$work/current/marker")" = replacement
test "$(cat "$work/next/marker")" = unmanaged
ln -s "$work/next" "$work/link"
if "$helper" publish "$work/current" "$work/link" 2>/dev/null; then exit 1; fi
echo "Icon, atomic swap and unmanaged destination checks passed"
if [ "${1:-}" = --helpers ]; then exit 0; fi

app="$work/Relocated Diva.app"
ditto --noextattr --norsrc dist/Diva.app "$app"
codesign --verify --strict --deep --verbose=2 "$app"
bin="$app/Contents/MacOS/Diva"
synth="$app/Contents/Frameworks/libsfizz.1.dylib"
resources="$app/Contents/Resources"
scripts/macos/check-target.sh "$bin" "$synth"
test ! -L "$synth"
nm -gU "$synth" | grep '_sfizz_diva_isolated_random_v1'
test -x "$bin"
test -s "$resources/Diva.icns"
cmp LICENSE "$resources/Licenses/Diva.txt"
test -s "$resources/Licenses/sfizz.txt"
test -s "$resources/Licenses/Rust.txt"
test "$(plutil -extract LSMinimumSystemVersion raw "$app/Contents/Info.plist")" = 13.0
test "$(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist")" = com.diva.music
diff -qr assets/sounds "$resources/sounds"
for file in "$bin" "$synth"; do
    otool -L "$file" | awk 'NR > 1 && $1 !~ /^\/(System\/Library|usr\/lib)\// && $1 != "@rpath/libsfizz.1.dylib" {print "Unexpected dependency", $1; bad=1} END {exit bad}'
done
cargo build --locked -p diva-engine --example bank_probe
mkdir "$work/empty"
cd "$work/empty"
"$bin" --snap "$work/workspace.png" --size 1512x982 --scale 1
test -s "$work/workspace.png"
# Exercise the exact bundled sfizz lookup from a temporary sibling executable
# only after the clean relocated application has passed signing and startup.
cp "$root/target/debug/examples/bank_probe" "$app/Contents/MacOS/check-sounds"
python3 - "$app/Contents/MacOS/check-sounds" "$resources/sounds" "$work/sounds.tsv" <<'PY'
import json
from pathlib import Path
import subprocess
import sys

probe, folder, report = sys.argv[1:]
root = Path(folder).resolve()
catalog = json.loads((root / "catalog.json").read_text())
if len(catalog) < 27:
    raise SystemExit("Missing starter banks")
paths = []
for bank in catalog:
    path = (root / bank["sfz"]).resolve(strict=True)
    path.relative_to(root)
    paths.append(path)
with open(report, "wb") as output:
    for start in range(0, len(paths), 100):
        subprocess.run([probe, *paths[start:start + 100]], stdout=output, check=True)
print(f"Relocated app launched and rendered all {len(paths)} catalog banks")
PY
