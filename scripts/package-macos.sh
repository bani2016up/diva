#!/bin/sh
# Build the native release, then publish only a completely signed local bundle.
set -eu
cd "$(dirname "$0")/.."
root=$PWD
if [ "$(uname -s)" != Darwin ]; then
    echo "Build Diva on macOS with Rust, Command Line Tools, CMake and Python 3." >&2
    exit 1
fi
if [ -L dist ]; then
    echo "Preserving the existing dist symlink." >&2
    exit 1
fi
mkdir -p dist
destination="$root/dist/Diva.app"
check_destination() {
    if [ -L "$destination" ]; then
        echo "Preserving the existing Diva.app symlink." >&2
        exit 1
    fi
    if [ -e "$destination" ]; then
        # Reject modified bundles and unrelated files, even when named Diva.app.
        codesign --verify --strict --deep "$destination"
        test "$(plutil -extract CFBundleIdentifier raw "$destination/Contents/Info.plist")" = com.diva.music
        test "$(plutil -extract DivaLocalBuild raw "$destination/Contents/Info.plist")" = true
    fi
}
check_destination
stage=$(mktemp -d "$root/dist/.diva-package.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
app="$stage/Diva.app"
resources="$app/Contents/Resources"
frameworks="$app/Contents/Frameworks"
bin="$app/Contents/MacOS/Diva"
mkdir -p "$resources/Licenses" "$app/Contents/MacOS" "$frameworks" "$stage/Diva.iconset"

source=target/sfizz/sfizz-1.2.3
synth="target/sfizz/$(uname -m)/lib/libsfizz.1.dylib"
if [ ! -f "$source/LICENSE" ] || [ ! -f "$synth" ] || [ crates/engine/prepare-sfizz.sh -nt "$synth" ] ||
   [ crates/engine/patches/sfizz-instance-random.patch -nt "$synth" ] ||
   ! nm -gU "$synth" | grep -q '_sfizz_diva_isolated_random_v1' ||
   ! scripts/macos/check-target.sh "$synth"; then
    crates/engine/prepare-sfizz.sh
fi
cargo build --locked --release -p diva-desktop
cargo metadata --locked --format-version 1 --filter-platform "$(rustc -vV | awk '/^host:/ {print $2}')" > "$stage/dependencies.json"
version=$(python3 scripts/macos/notices.py "$resources/Licenses" "$source" < "$stage/dependencies.json")
install -m 644 LICENSE "$resources/Licenses/Diva.txt"
install -m 755 target/release/diva "$bin"
cp -L "$synth" "$frameworks/libsfizz.1.dylib"
scripts/macos/check-target.sh "$bin" "$frameworks/libsfizz.1.dylib"
ditto --noextattr --norsrc assets/sounds "$resources/sounds"
diff -qr assets/sounds "$resources/sounds"

xcrun clang -fobjc-arc -mmacosx-version-min=13.0 -framework Foundation -framework CoreGraphics \
    -framework ImageIO scripts/macos/bundle.m -o "$stage/bundle"
"$stage/bundle" icon "$stage/Diva.iconset"
iconutil -c icns "$stage/Diva.iconset" -o "$resources/Diva.icns"

info="$app/Contents/Info.plist"
plutil -create xml1 "$info"
plutil -insert CFBundleDevelopmentRegion -string en "$info"
plutil -insert CFBundleDisplayName -string Diva "$info"
plutil -insert CFBundleExecutable -string Diva "$info"
plutil -insert CFBundleIconFile -string Diva.icns "$info"
plutil -insert CFBundleIdentifier -string com.diva.music "$info"
plutil -insert CFBundleInfoDictionaryVersion -string 6.0 "$info"
plutil -insert CFBundleName -string Diva "$info"
plutil -insert CFBundlePackageType -string APPL "$info"
plutil -insert CFBundleShortVersionString -string "$version" "$info"
plutil -insert CFBundleVersion -string "$version" "$info"
plutil -insert LSApplicationCategoryType -string public.app-category.music "$info"
plutil -insert LSMinimumSystemVersion -string 13.0 "$info"
plutil -insert NSHighResolutionCapable -bool YES "$info"
plutil -insert NSSupportsAutomaticGraphicsSwitching -bool YES "$info"
plutil -insert DivaLocalBuild -bool YES "$info"
plutil -lint "$info"

codesign --force --sign - --timestamp=none "$frameworks/libsfizz.1.dylib"
codesign --force --sign - --timestamp=none "$app"
codesign --verify --strict --deep --verbose=2 "$app"
check_destination
"$stage/bundle" publish "$app" "$destination"
printf 'Diva %s built at %s\n' "$version" "$destination"
