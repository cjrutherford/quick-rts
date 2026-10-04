#!/usr/bin/env bash
# Prove the performance-budget gate can actually fail.
#
# D15's whole value is failing the build on a regression. A budget that has never
# been observed rejecting anything is a comment with a number in it, and it is
# the most likely kind of check to rot: someone raises the ceiling, or an
# assertion gets weakened, and nothing announces it.
#
# So this reintroduces the regression the allocation budget exists to catch --
# a fresh frame buffer allocated every frame -- and requires the gate to go red.
#
# Restores by copying a backup, never `git checkout`: on a tree with uncommitted
# work, `git checkout` in a trap is how 100 lines of never-committed renderer
# changes got thrown away once already.

set -euo pipefail

cd "$(dirname "$0")/.."
RENDERER="native/src/renderer.rs"
BACKUP="$(mktemp)"
cp "$RENDERER" "$BACKUP"

restore() {
    cp "$BACKUP" "$RENDERER"
    rm -f "$BACKUP"
}
trap restore EXIT

ANCHOR='        let mut pixels = self.pixels.lock().unwrap_or_else(|e| e.into_inner());'

echo "=== 1/3 Baseline: the budgets must hold unmodified ==="
cargo test --manifest-path native/Cargo.toml --test frame_budget

echo
echo "=== 2/3 Reintroducing per-frame frame-buffer churn ==="
if ! grep -qF "$ANCHOR" "$RENDERER"; then
    echo "❌ Could not find the line to mutate. The renderer changed shape, so this" >&2
    echo "   gate no longer proves anything and must be updated." >&2
    exit 1
fi
python3 - "$RENDERER" "$ANCHOR" <<'PY'
import sys
path, anchor = sys.argv[1], sys.argv[2]
text = open(path).read()
assert text.count(anchor) == 1, f"expected one anchor, found {text.count(anchor)}"
inject = (
    "        // REGRESSION (temporary, for the gate check): a fresh frame buffer\n"
    "        // every frame, which is what the readback pool replaced.\n"
    "        let _churn = vec![0u8; self.row_bytes * self.rows];\n"
    "        std::hint::black_box(&_churn);\n"
)
open(path, 'w').write(text.replace(anchor, inject + anchor, 1))
PY
echo "mutated: allocating a 1.77 MB frame buffer per frame"

echo
echo "=== 3/3 The budget must reject it ==="
#
# Output goes to a file and is inspected afterwards. Piping
# `cargo test | tee | grep -q` looks equivalent but is not: under `set -o
# pipefail` the pipeline fails because cargo failed, so the `if` takes the wrong
# branch even when grep matches -- and this script reports a pass having observed
# a failure.
LOG="$(mktemp)"
set +e
cargo test --manifest-path native/Cargo.toml --test frame_budget > "$LOG" 2>&1
set -e

if grep -q "test result: FAILED" "$LOG"; then
    echo
    echo "✅ The performance gate has teeth: the regression was caught."
    grep -E "B/frame, over the" "$LOG" | sed 's/^/   /' | head -3
    rm -f "$LOG"
    exit 0
fi

echo
echo "❌ The budgets passed with a known regression in place." >&2
echo "   The frame-time and allocation ceilings are not protecting anything." >&2
cp "$LOG" /tmp/perf_gate_mutation.log
exit 1