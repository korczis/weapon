#!/usr/bin/env bash
# Provides the pinned version of Zola: an installed one, or a download verified by its checksum.
#
# Print the path of the pinned Zola (.zola-version). An installed one of that version is used;
# otherwise the release is downloaded once, checked against the digest below and cached.
set -euo pipefail

cd "$(dirname "$0")/.."
VERSION="$(cat .zola-version)"

if command -v zola >/dev/null 2>&1 && [[ "$(zola --version)" == "zola $VERSION" ]]; then
    command -v zola
    exit 0
fi

case "$(uname -s)-$(uname -m)" in
    Darwin-x86_64) TARGET=x86_64-apple-darwin SHA=79a4d0ab51a4d863c068e6e594c6fce36f0aa17429a414ea63066f5910d14460 ;;
    Darwin-arm64) TARGET=aarch64-apple-darwin SHA=cbffbd29b3f59c3f52633507c8cb945a7a02d8b1399b43b235f5932912297aa3 ;;
    Linux-x86_64) TARGET=x86_64-unknown-linux-gnu SHA=8f5132b3522412d04e395e0b25f6d68613ad272a873e54a2b3ebf664873024a4 ;;
    *) echo "zola.sh: no pinned Zola for $(uname -sm)" >&2; exit 1 ;;
esac

DIR="target/zola/$VERSION-$TARGET"
if [[ ! -x "$DIR/zola" ]]; then
    mkdir -p "$DIR"
    curl -fsSL --retry 3 -o "$DIR/zola.tar.gz" \
        "https://github.com/getzola/zola/releases/download/v$VERSION/zola-v$VERSION-$TARGET.tar.gz"
    echo "$SHA  $DIR/zola.tar.gz" | shasum -a 256 -c - >&2
    tar -xzf "$DIR/zola.tar.gz" -C "$DIR"
fi
echo "$PWD/$DIR/zola"
