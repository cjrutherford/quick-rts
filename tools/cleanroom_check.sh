#!/usr/bin/env bash
# D10: prove the packaged Linux bundle runs with only runtime dependencies.
#
# Why a container: the build machine has Flutter, Rust, a Cargo target directory
# and every dev library ever installed. Running the bundle on it proves nothing,
# because the app would find things in the developer's home directory that a
# player will not have. A clean image with nothing but the GTK runtime is the
# closest honest approximation of a fresh machine.
#
# Why the dependency list is computed *inside* the container: an earlier version
# derived it from the host with `ldd`. The host was newer than the image, so it
# demanded libraries the image has no business providing (`libglycin-2`, a 2025
# package, absent from the image's GTK 3). Deriving requirements from the host
# answers a question nobody asked. Measuring them against the target distro is
# the actual question.
#
# So the flow is: install a bare loader, ask it what is missing, install the
# runtime, ask again, and fail if anything is still missing. The second `ldd` is
# the proof -- it is the same thing that fails at a player's machine.
#
# What counts as a pass: every library resolves, no toolchain is present, and the
# process starts and stays alive. A GUI app cannot have its rendering asserted in
# a headless container, so this proves launch and dependency closure only, and
# says so.
#
# Usage: tools/cleanroom_check.sh [bundle-dir]

set -euo pipefail

BUNDLE="${1:-app/build/linux/x64/release/bundle}"

# The oldest distro this project claims to support.
#
# Not arbitrary, and not "whatever the developer has". Two independent floors
# decide it:
#
#   glibc    -- the Rust engine is rebuilt by tools/build_portable_engine.sh
#               inside a bookworm image, so it only needs GLIBC_2.34.
#   libstdc++ -- Flutter's *Linux runner executable* is produced by
#               `flutter build linux` on the build machine and links against
#               whatever libstdc++ that machine has: GLIBCXX_3.4.32, which is
#               GCC 13. No amount of rebuilding the Rust side moves this one.
#
# Ubuntu 24.04 is the oldest widely used image carrying GCC 13, so it is the
# honest floor. It is deliberately *not* bookworm: pretending bookworm works
# would mean shipping a build that dies on start for its users.
IMAGE="${CLEANROOM_IMAGE:-ubuntu:24.04}"
NAME="quick-rts-cleanroom"

# Runtime packages for the image: GTK 3, GL, the C/C++ runtime. No compilers, no
# toolchains, no Rust, no Flutter.
RUNTIME_PACKAGES=(
    libgtk-3-0 libgdk-pixbuf-2.0-0 libcairo2 libcairo-gobject2
    libpango-1.0-0 libpangocairo-1.0-0 libpangoft2-1.0-0
    libatk1.0-0 libatk-bridge2.0-0 libatspi2.0-0
    libglib2.0-0 libdbus-1-3 libexpat1 libfontconfig1 libfreetype6
    libharfbuzz0b libfribidi0 libepoxy0 libxkbcommon0
    libgl1 libglx0 libglvnd0 libegl1 libgles2
    libx11-6 libxext6 libxrender1 libxinerama1 libxcursor1 libxrandr2
    libxi6 libxtst6 libxss1 libxkbfile1 libxres1
    libasound2t64 libatomic1
    zlib1g
)
# Test harness only: a display and a software GL to draw into. Not application
# dependencies.
HARNESS_PACKAGES=(xvfb libgl1-mesa-dri)

if [[ ! -d "$BUNDLE" ]]; then
    echo "❌ No bundle at $BUNDLE. Run './rts package game linux' first." >&2
    exit 1
fi

# The executable is the only plain file in the bundle root. Resolving it by shape
# rather than a hardcoded name means renaming the project cannot silently break
# the check.
BINARY="$(find "$BUNDLE" -maxdepth 1 -type f -perm -u+x -print -quit)"
if [[ -z "$BINARY" ]]; then
    echo "❌ No executable found in $BUNDLE" >&2
    exit 1
fi

echo "=== Quick-RTS clean-room launch check ==="
echo "bundle: $BUNDLE"
echo "binary: $(basename "$BINARY")"
echo "image:  $IMAGE"
echo
echo "The bundle ships its own engine, which is the point:"
ls -la "$BUNDLE/lib" 2>/dev/null | grep -E 'libnative|libflutter' | sed 's/^/  /'
echo

docker rm -f "$NAME" >/dev/null 2>&1 || true

# `-i` is load-bearing. Without it docker does not attach stdin, the inner
# script is never delivered, `bash -s` reads EOF and exits 0, and the check
# reports success having verified nothing.
docker run --rm -i \
    --name "$NAME" \
    -v "$(cd "$(dirname "$BUNDLE")" && pwd)/$(basename "$BUNDLE"):/bundle:ro" \
    "$IMAGE" \
    bash -s -- "$(basename "$BINARY")" "${RUNTIME_PACKAGES[*]}" "${HARNESS_PACKAGES[*]}" <<'INNER'
set -uo pipefail

BINARY_NAME="$1"; shift
RUNTIME_PACKAGES="$1"; shift
HARNESS_PACKAGES="$1"; shift

export DEBIAN_FRONTEND=noninteractive
apt-get update -qq

# Phase 1: just enough to run the dynamic loader, so we can ask it what is
# missing. libc6 provides ldd.
echo "Installing the dynamic loader only..."
apt-get install -y -qq --no-install-recommends libc6 >/dev/null 2>&1

# Two different failures, and they mean different things:
#
#   unresolved: "libgtk-3.so.0 => not found"  -- the image lacks a library.
#   too new:    "... version `GLIBC_2.43' not found" -- the image HAS the
#               library but it is too old. The binary was linked against a newer
#               toolchain than the target ships, which no amount of installing
#               packages can fix.
#
# Reporting only the first would let a build that simply cannot run on the
# target pass as "missing a package".
unresolved_now() {
    ldd "/bundle/$BINARY_NAME" 2>/dev/null \
        | grep -oE '\blib[^ ]*\.so[^ ]* => not found' \
        | awk '{print $1}' \
        | sort -u
}

too_new_now() {
    ldd "/bundle/$BINARY_NAME" 2>/dev/null \
        | grep -oE "version \`[^']+' not found" \
        | sort -u
}

BEFORE="$(unresolved_now)"
BEFORE_TOO_NEW="$(too_new_now)"

echo
echo "Libraries the image cannot resolve before installing the runtime:"
if [ -n "$BEFORE" ]; then
    echo "$BEFORE" | sed 's/^/  /'
else
    echo "  (none -- the image already resolves everything)"
fi

if [ -n "$BEFORE_TOO_NEW" ]; then
    echo
    echo "Symbol versions the image is TOO OLD for:"
    echo "$BEFORE_TOO_NEW" | sed 's/^/  /'
fi

# Phase 2: the runtime.
echo
echo "Installing the GTK/GL runtime..."
# Not silenced: a package name this image does not have is a failure the person
# running the check must see. Swallowing apt's output turns it into a bare exit
# code with no explanation.
if ! apt-get install -y -qq --no-install-recommends \
        ${RUNTIME_PACKAGES//\"/} ${HARNESS_PACKAGES//\"/}; then
    echo "FAIL: could not install the runtime package list into this image."
    echo "      A name in RUNTIME_PACKAGES does not exist in this image."
    exit 1
fi

# The room must be clean before any result from it can be believed.
for tool in cargo rustc rustup flutter dart pub cmake make gcc g++ python3; do
    if command -v "$tool" >/dev/null 2>&1; then
        echo "FAIL: $tool is present in the clean room"
        exit 1
    fi
done
echo "Clean room verified: no toolchain present."

# Phase 3: the proof. Same questions, asked again.
AFTER="$(unresolved_now)"
if [ -n "$AFTER" ]; then
    echo "FAIL: the bundle still cannot resolve:$AFTER"
    echo "      Add the package that owns each one to RUNTIME_PACKAGES."
    exit 1
fi

AFTER_TOO_NEW="$(too_new_now)"
if [ -n "$AFTER_TOO_NEW" ]; then
    # This is the failure that matters most, and no package list fixes it.
    echo "FAIL: the bundle needs symbol versions this image does not have:"
    echo "$AFTER_TOO_NEW" | sed 's/^/  /'
    echo
    echo "      The binary was linked against a newer toolchain than the target"
    echo "      distro ships. Installing more packages cannot help: the libraries"
    echo "      are present but predate the symbols the bundle was built against."
    echo "      Build the bundle in an image matching the oldest supported"
    echo "      distro, or state the real minimum in the README."
    exit 1
fi
echo "Dependency closure verified: every library resolves from the image alone."

RESOLVED="$(ldd "/bundle/$BINARY_NAME" | grep -c '=>')"
echo "Resolved shared objects: $RESOLVED"

# Phase 4: launch.
Xvfb :99 -screen 0 1280x800x24 >/dev/null 2>&1 &
sleep 2
export DISPLAY=:99
export LIBGL_ALWAYS_SOFTWARE=1
export XDG_RUNTIME_DIR=/tmp

"/bundle/$BINARY_NAME" >/tmp/stdout.txt 2>/tmp/stderr.txt &
APP_PID=$!

# A missing library or a linker error kills the process in well under a second,
# so surviving this long is a real signal.
sleep 12
if kill -0 "$APP_PID" 2>/dev/null; then
    echo "LAUNCH: the process is alive after 12s."
else
    wait "$APP_PID"; CODE=$?
    echo "FAIL: the process exited early (code $CODE)"
    echo "--- stdout ---"; cat /tmp/stdout.txt
    echo "--- stderr ---"; head -40 /tmp/stderr.txt
    exit 1
fi

kill "$APP_PID" 2>/dev/null || true
echo "--- stdout ---"; cat /tmp/stdout.txt
echo "--- stderr (first 30 lines) ---"; head -30 /tmp/stderr.txt
INNER

echo
echo "✅ Clean-room launch check passed."
echo "   The bundle starts in a container with no Rust, no Flutter, no compiler"
echo "   and no build directory. This proves dependency closure and launch."
echo "   It does NOT prove correct rendering on a real display, and it does NOT"
echo "   prove the game is playable -- that is D8, and it needs a person."
