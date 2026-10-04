#!/usr/bin/env bash
# Build `libnative.so` against the oldest supported glibc.
#
# Why: a bundle linked on a modern workstation is not portable. The engine
# built here required GLIBC_2.43 and GLIBCXX_3.4.32, which Debian 12 (glibc
# 2.36) does not have -- so the "Linux x86-64" build would not start on a
# perfectly ordinary machine. `tools/cleanroom_check.sh` is what found it.
#
# Flutter ships `libflutter_linux_gtk.so` prebuilt against a conservative
# baseline, so only the Rust engine needs rebuilding here.
#
# The build runs inside a pinned Debian image rather than on the host, because
# the whole point is to control the toolchain the linker sees. Building on the
# host -- whatever distro that happens to be -- is what caused the problem.
#
# Usage: tools/build_portable_engine.sh [output-lib-path]

set -euo pipefail

# The oldest glibc we claim to support. Pinning this is the entire point: bump
# it and the portability guarantee changes with it.
IMAGE="rust:1-bookworm"
OUT="${1:-app/build/linux/x64/release/bundle/lib/libnative.so}"

if [[ ! -d native ]]; then
    echo "❌ Run this from the repository root." >&2
    exit 1
fi

echo "=== Building the Rust engine for the oldest supported glibc ==="
echo "image: $IMAGE"
echo "output: $OUT"
echo

# The workspace is mounted read-only-ish and the target directory is a volume so
# the compiled artefacts survive the container. Building into the repo would
# otherwise leave host-and-container objects mixed in the same directory.
mkdir -p "$(dirname "$OUT")"

docker run --rm \
    -v "$PWD":/src \
    -v "$PWD/native/target-portable":/src/native/target \
    -w /src/native \
    "$IMAGE" \
    bash -c '
        set -euo pipefail
        rustup target add wasm32-unknown-unknown >/dev/null 2>&1 || true
        cargo build --release --lib
        echo
        echo "Link-time glibc requirements of the freshly built engine:"
        objdump -T target/release/libnative.so \
            | grep -oE "GLIBC_[0-9.]+" | sort -u -V | tail -5
    '

BUILT="native/target-portable/release/libnative.so"
if [[ ! -f "$BUILT" ]]; then
    echo "❌ The container did not produce $BUILT" >&2
    exit 1
fi

cp "$BUILT" "$OUT"
echo
echo "✅ Installed $OUT ($(stat -c%s "$OUT") bytes)"
echo "   Highest glibc symbol required:"
objdump -T "$OUT" | grep -oE "GLIBC_[0-9.]+" | sort -u -V | tail -1
echo
echo "Re-run ./tools/cleanroom_check.sh to confirm the bundle now starts on"
echo "the oldest supported distro."
