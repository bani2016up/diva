#!/bin/sh
# Verify binary architecture and the deployment floor emitted by both toolchains.
set -eu
for file do
    lipo -verify_arch "$(uname -m)" "$file"
    version=$(xcrun vtool -show-build "$file" | awk '$1 == "minos" {print $2; exit}')
    if [ "$version" != 13.0 ]; then
        printf '%s targets %s, expected macOS 13.0\n' "$file" "${version:-unknown}" >&2
        exit 1
    fi
done
