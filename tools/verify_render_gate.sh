#!/usr/bin/env bash
# Prove the render-regression suite can actually fail.
#
# Slice 8's exit criterion is: "A deliberately reintroduced rendering defect
# fails CI." Asserting that by hand once is not the same as asserting it on every
# push. A golden-image suite slowly loses its teeth -- someone widens a
# threshold, or a test starts measuring the wrong pixels -- and the only
# reliable way to notice is to break the renderer on purpose and check that
# something objects.
#
# So this does exactly that: run the suite green, reintroduce the historical
# defect, require the suite to go red, then restore the source.
#
# If the mutated run passes, this script fails. That is the whole point: a
# render gate that cannot detect a known render defect is decoration.

set -euo pipefail

cd "$(dirname "$0")/.."
RENDERER="native/src/renderer.rs"

# The exact shape of the second historical defect: per-draw uniform writes that
# The shape of the second historical defect: every draw collapsed onto one
# transform, producing a framebuffer containing exactly one unit.
#
# Re-anchored when the single pyramid became a mesh table. Drawing one instance
# instead of the mesh's whole range collapses every unit of that kind into one
# another, which is the same defect by another route.
# exactly one unit. One instance instead of the whole range.
GOOD='render_pass.draw_indexed(0..mesh.index_count, 0, start..start + count);'
BAD='render_pass.draw_indexed(0..mesh.index_count, 0, start..start + 1);'

# Restored by copying a backup, never by `git checkout`.
#
# The first version of this script used `git checkout --` in its trap. That
# restored the file to HEAD, which on a working tree with uncommitted work threw
# away 100 lines of renderer changes that had never been committed. The trap
# meant to be the safe option was the destructive one.
BACKUP="$(mktemp)"
cp "$RENDERER" "$BACKUP"

restore() {
    cp "$BACKUP" "$RENDERER"
    rm -f "$BACKUP"
}
trap restore EXIT

echo "=== 1/3 Baseline: the suite must pass unmodified ==="
cargo test --manifest-path native/Cargo.toml --test render_golden

echo
echo "=== 2/3 Reintroducing the collapsed-instances defect ==="
if ! grep -qF "$GOOD" "$RENDERER"; then
    echo "❌ Could not find the line to mutate. The renderer changed shape, so this" >&2
    echo "   gate no longer proves anything and must be updated." >&2
    exit 1
fi
python3 - "$RENDERER" "$GOOD" "$BAD" <<'PY'
import sys
path, good, bad = sys.argv[1], sys.argv[2], sys.argv[3]
text = open(path).read()
assert text.count(good) == 1, f"expected exactly one occurrence, found {text.count(good)}"
open(path, 'w').write(text.replace(good, bad, 1))
PY
echo "mutated: every unit now draws on top of a single instance"

echo
echo "=== 3/3 The suite must reject it ==="
#
# The log is written to a file and inspected afterwards, rather than piped into
# the condition. Piping `cargo test | tee | grep -q` looks equivalent but is not:
# `set -o pipefail` makes the pipeline's status non-zero because cargo failed,
# so the `if` takes the wrong branch even when grep matches. That version
# reported "the suite passed with a known render defect in place" while the log
# sitting next to it said FAILED.
LOG="$(mktemp)"
set +e
cargo test --manifest-path native/Cargo.toml --test render_golden > "$LOG" 2>&1
set -e

if grep -q "test result: FAILED" "$LOG"; then
    echo
    echo "✅ The render gate has teeth: the reintroduced defect was caught."
    grep -E "^test .*FAILED" "$LOG" | sed 's/^/   /'
    rm -f "$LOG"
    exit 0
fi
cp "$LOG" /tmp/render_mutation.log

echo
echo "❌ The suite passed with a known render defect in place." >&2
echo "   The render regression tests are not protecting anything." >&2
exit 1