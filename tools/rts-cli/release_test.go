package main

import (
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

// withFixture builds a throwaway project tree and makes it the working
// directory for the duration of a test.
//
// The precondition checks read real files from the working directory, so they
// are exercised against fixtures rather than against the live project. That
// matters here: the alternative is testing a release gate by committing, which
// would mean the tests only run when someone is willing to make a commit.
func withFixture(t *testing.T, files map[string]string) {
	t.Helper()
	dir := t.TempDir()

	for path, body := range files {
		full := filepath.Join(dir, path)
		if err := os.MkdirAll(filepath.Dir(full), 0o755); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(full, []byte(body), 0o644); err != nil {
			t.Fatal(err)
		}
	}

	previous, err := os.Getwd()
	if err != nil {
		t.Fatal(err)
	}
	if err := os.Chdir(dir); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = os.Chdir(previous) })
}

const goodChangelog = `# Changelog

## [0.1.0] - 2026-10-03

### Added

- First tagged build.

### Fixed

- Silent scene loss.

## [0.0.9] - 2026-09-01

- Older, unrelated entry.
`

// consistent returns a tree whose manifests agree with Version.
func consistent(changelog string) map[string]string {
	return map[string]string{
		"app/pubspec.yaml":  "name: quick_rts\nversion: 0.1.0+1\n",
		"native/Cargo.toml": "[package]\nname = \"native\"\nversion = \"0.1.0\"\n",
		"CHANGELOG.md":      changelog,
	}
}

func TestChangelogEntryForReadsOnlyItsOwnSection(t *testing.T) {
	withFixture(t, consistent(goodChangelog))

	body, ok := changelogEntryFor("0.1.0")
	if !ok {
		t.Fatal("expected an entry for 0.1.0")
	}

	for _, want := range []string{"First tagged build", "Silent scene loss"} {
		if !strings.Contains(body, want) {
			t.Errorf("0.1.0 entry is missing %q", want)
		}
	}
	// The older section must not bleed into this one.
	if strings.Contains(body, "Older, unrelated entry") {
		t.Error("0.1.0 entry leaked content from 0.0.9")
	}
}

func TestChangelogEntryForReportsAnAbsentVersion(t *testing.T) {
	withFixture(t, consistent(goodChangelog))

	if _, ok := changelogEntryFor("0.2.0"); ok {
		t.Error("a version with no CHANGELOG entry must not be found")
	}
}

func TestReleaseRefusesWhenManifestsDisagree(t *testing.T) {
	files := consistent(goodChangelog)
	files["app/pubspec.yaml"] = "name: quick_rts\nversion: 1.0.0+1\n"
	withFixture(t, files)

	// The git check runs first and will fail here (not a repository), so the
	// fixture includes a git repo to get past it.
	initRepo(t)

	reason, ok := releasePreconditionFailure()
	if ok {
		t.Fatal("expected the mismatched pubspec version to block the release")
	}
	if !strings.Contains(reason, "1.0.0") || !strings.Contains(reason, Version) {
		t.Errorf("the reason should name both versions, got %q", reason)
	}
}

func TestReleaseRefusesWithoutAChangelogEntry(t *testing.T) {
	// A CHANGELOG that exists but describes a different version is the case
	// that matters: a present file is not the same as a documented release.
	onlyOlder := "# Changelog\n\n## [0.0.9] - 2026-09-01\n\n- The previous build.\n"
	withFixture(t, consistent(onlyOlder))
	initRepo(t)

	reason, ok := releasePreconditionFailure()
	if ok {
		t.Fatal("expected the missing CHANGELOG entry to block the release")
	}
	if !strings.Contains(reason, "CHANGELOG") {
		t.Errorf("the reason should mention the CHANGELOG, got %q", reason)
	}
}

func TestReleaseRefusesOnADirtyTree(t *testing.T) {
	withFixture(t, consistent(goodChangelog))
	initRepo(t)

	if err := os.WriteFile("app/pubspec.yaml", []byte("name: quick_rts\nversion: 0.1.0+1\n# edited\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	// New files count too: an untracked artifact changes what gets packaged.
	if err := os.WriteFile("CHANGELOG.md.d", []byte("stray"), 0o644); err != nil {
		t.Fatal(err)
	}

	reason, ok := releasePreconditionFailure()
	if ok {
		t.Fatal("expected the dirty tree to block the release")
	}
	if !strings.Contains(reason, "uncommitted") {
		t.Errorf("the reason should mention uncommitted changes, got %q", reason)
	}
}

func TestReleaseProceedsOnAConsistentTree(t *testing.T) {
	withFixture(t, consistent(goodChangelog))
	initRepo(t)

	if reason, ok := releasePreconditionFailure(); !ok {
		t.Fatalf("a clean, consistent tree should be releasable, got %q", reason)
	}
}

func TestDigestOfEntriesIgnoresMapIterationOrder(t *testing.T) {
	// The same tree must hash identically on every machine. Go randomises map
	// iteration, so hashing in iteration order would make the digest unstable.
	first := map[string]string{"a.js": "11", "b.js": "22", "c.js": "33"}
	second := map[string]string{"c.js": "33", "a.js": "11", "b.js": "22"}

	if digestOfEntries(first) != digestOfEntries(second) {
		t.Error("the tree digest must not depend on map iteration order")
	}

	changed := map[string]string{"a.js": "11", "b.js": "99", "c.js": "33"}
	if digestOfEntries(first) == digestOfEntries(changed) {
		t.Error("a changed file must change the digest")
	}
}

func TestDigestOfEntriesSeparatesLayoutFromContent(t *testing.T) {
	// Identical bytes under different names are a different artifact.
	if digestOfEntries(map[string]string{"x/a.js": "11"}) ==
		digestOfEntries(map[string]string{"y/a.js": "11"}) {
		t.Error("the digest must cover file paths, not only contents")
	}
}

// initRepo makes the fixture tree a committed git repository, so the release
// gate gets past its first check and can be tested on the ones after it.
func initRepo(t *testing.T) {
	t.Helper()
	runOrFail(t, "git", "init", "-q")
	runOrFail(t, "git", "config", "user.email", "release-test@example.invalid")
	runOrFail(t, "git", "config", "user.name", "Release Test")
	runOrFail(t, "git", "add", "-A")
	runOrFail(t, "git", "commit", "-q", "-m", "fixture")
}

func runOrFail(t *testing.T, name string, args ...string) {
	t.Helper()
	cmd := exec.Command(name, args...)
	if out, err := cmd.CombinedOutput(); err != nil {
		t.Fatalf("%s %v: %v\n%s", name, args, err, out)
	}
}
