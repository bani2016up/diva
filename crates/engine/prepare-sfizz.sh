#!/bin/sh
# Build sfizz for the local Mac. The official 1.2.3 binary is Intel-only.
set -eu
cd "$(dirname "$0")/../.."
root="$PWD/target/sfizz"
arch=$(uname -m)
# sfizz's "arm.*" matches ARM32 and adds flags clang rejects on Apple Silicon.
processor=$arch
if [ "$arch" = arm64 ]; then processor=aarch64; fi
version=1.2.3
prefix="$root/$arch"
archive="$root/sfizz-$version.tar.gz"
sha=a9339eac7620d7f0f6b44bdfe860680fab73e66efad4b5f15b21198dd9436822
mkdir -p "$prefix"
if [ ! -f "$archive" ]; then
    curl -fsSL --retry 3 "https://github.com/sfztools/sfizz/releases/download/$version/sfizz-$version.tar.gz" -o "$archive.part"
    mv "$archive.part" "$archive"
fi
printf '%s  %s\n' "$sha" "$archive" | shasum -a 256 -c -
tar -xzf "$archive" -C "$root"
# sfizz 1.2.3 shares mutable random generators across unrelated synths.
# Bind them to each instrument, including modulation and region selection.
patch -d "$root/sfizz-$version" -p1 < crates/engine/patches/sfizz-instance-random.patch
# The upstream configuration unconditionally sets 10.9 after CMake options.
# Use the same deployment floor as Rune and the Rust application.
sed -i '' 's/set(CMAKE_OSX_DEPLOYMENT_TARGET "10.9")/set(CMAKE_OSX_DEPLOYMENT_TARGET "13.0")/' \
    "$root/sfizz-$version/cmake/SfizzConfig.cmake"
# In the pinned release hint_ram_based falls through into hint_stealing.
# Finish that case so preloading a patch does not emit a false diagnostic.
sed -i '' 's/filePool.setRamLoading(member.read(Default::ramBased));/& break;/' \
    "$root/sfizz-$version/src/sfizz/Synth.cpp"
# atomic_queue uses a redundant template prefix rejected by recent Apple clang.
cmake -S "$root/sfizz-$version" -B "$prefix/build" \
    -DCMAKE_CXX_FLAGS=-Wno-missing-template-arg-list-after-template-kw \
    -DCMAKE_BUILD_TYPE=Release -DCMAKE_OSX_ARCHITECTURES="$arch" -DPROJECT_SYSTEM_PROCESSOR="$processor" \
    -DCMAKE_POLICY_VERSION_MINIMUM=3.10 -DCMAKE_INSTALL_PREFIX="$prefix" \
    -DSFIZZ_RENDER=OFF -DSFIZZ_JACK=OFF -DSFIZZ_SHARED=ON -DENABLE_LTO=OFF
cmake --build "$prefix/build" --target sfizz_shared --parallel "${JOBS:-4}"
cmake --install "$prefix/build"
lipo -verify_arch "$arch" "$prefix/lib/libsfizz.1.dylib"
nm -gU "$prefix/lib/libsfizz.1.dylib" | grep '_sfizz_render_block'
nm -gU "$prefix/lib/libsfizz.1.dylib" | grep '_sfizz_diva_isolated_random_v1'
