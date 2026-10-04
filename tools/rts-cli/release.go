package main

import (
	"crypto/sha256"
	"encoding/hex"
	"fmt"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"sort"
	"strings"
)

// Version is the single source of truth for the project version.
//
// It lives here rather than being read out of `pubspec.yaml` or `Cargo.toml`
// because those are two files that must agree, and a release tool that reads
// its own version from one of them will happily package a version the other
// one contradicts.
const Version = "0.1.0"

// releaseStatus is the project's honest maturity label.
//
// This is deliberately not "stable". The plan's own D8 item is a human
// keyboard-only playthrough that has not happened, and D10 has never run in a
// clean container. Labelling a release "stable" would assert both of those
// away.
const releaseStatus = "alpha"

// release produces a versioned, checksummed artifact directory.
//
// The order matters. Everything that can refuse the release runs before
// anything is built, so a failure costs seconds rather than a full build:
//
//  1. the working tree must be clean, so the artifact matches a commit;
//  2. the declared version must agree across every manifest;
//  3. the CHANGELOG must actually describe this version;
//  4. only then is anything compiled.
//
// A release command that skips these steps produces artifacts nobody can
// reproduce, which is the failure mode this exists to prevent.
func release() {
	fmt.Printf("=== Quick-RTS Release %s (%s) ===\n\n", Version, releaseStatus)

	if reason, ok := releasePreconditionFailure(); !ok {
		fmt.Printf("❌ Refusing to release: %s\n", reason)
		printReleaseHelp()
		return
	}

	outDir := filepath.Join("build", "release", Version)
	if err := os.RemoveAll(outDir); err != nil {
		fmt.Printf("❌ Could not clear %s: %v\n", outDir, err)
		return
	}
	if err := os.MkdirAll(outDir, 0o755); err != nil {
		fmt.Printf("❌ Could not create %s: %v\n", outDir, err)
		return
	}

	artifacts := map[string]string{}

	// Web is built first: it is the faster of the two, so a build failure
	// surfaces before the long native link.
	fmt.Println("[1/3] Building web artifact...")
	if !buildWasm(true) {
		fmt.Println("❌ Web build failed. Nothing was released.")
		return
	}
	run("flutter", "build", "web", "--release", "--no-wasm-dry-run", "--dart-define=MODE=game")
	run("flutter", "build", "web", "--release", "--no-wasm-dry-run", "--dart-define=MODE=editor")
	if sum, err := copyTree(filepath.Join("app", "build", "web"), filepath.Join(outDir, "web")); err == nil {
		artifacts["web"] = sum
	} else {
		fmt.Printf("❌ Could not stage the web artifact: %v\n", err)
		return
	}

	fmt.Println("\n[2/3] Building linux artifact...")
	if !buildAndInstallEngine("game") {
		fmt.Println("❌ Native build failed. Nothing was released.")
		return
	}
	run("flutter", "build", "linux", "--release", "--dart-define=MODE=game")
	if sum, err := copyTree(filepath.Join("app", "build", "linux", "x64", "release", "bundle"),
		filepath.Join(outDir, "linux-x64")); err == nil {
		artifacts["linux-x64"] = sum
	} else {
		fmt.Printf("❌ Could not stage the linux artifact: %v\n", err)
		return
	}

	fmt.Println("\n[3/3] Writing manifest and checksums...")
	writeReleaseManifest(outDir, artifacts)

	fmt.Printf("\n✅ Release staged in %s\n", outDir)
	fmt.Println("   Nothing has been tagged or published. That is a human decision:")
	fmt.Printf("   git tag -a v%s -m \"Quick-RTS %s\" && git push --tags\n", Version, Version)
	fmt.Println()
	fmt.Println("   D8 (human keyboard-only playthrough) and D10 (clean-container launch)")
	fmt.Printf("   are still open, so this build is %s and is labelled as such.\n", releaseStatus)
}

// releasePreconditionFailure returns the first reason not to release.
//
// Returning a single reason rather than a list is deliberate: a release gate
// that reports everything at once tends to get skimmed, and the first failure
// is usually the one that matters.
func releasePreconditionFailure() (string, bool) {
	if out, err := runCapture("git", "status", "--porcelain"); err == nil {
		if strings.TrimSpace(out) != "" {
			n := len(strings.Split(strings.TrimSpace(out), "\n"))
			return fmt.Sprintf("the working tree has %d uncommitted change(s). "+
				"A release must match a commit, or the artifact cannot be "+
				"reproduced. Commit, or stash, then re-run.", n), false
		}
	} else {
		return "git could not report status; cannot prove the tree is clean", false
	}

	for _, m := range []struct{ path, pattern string }{
		{"app/pubspec.yaml", `(?m)^version:\s*([0-9]+\.[0-9]+\.[0-9]+)`},
		{"native/Cargo.toml", `(?m)^version\s*=\s*"([0-9]+\.[0-9]+\.[0-9]+)"`},
	} {
		data, err := os.ReadFile(m.path)
		if err != nil {
			return fmt.Sprintf("could not read %s", m.path), false
		}
		got := regexp.MustCompile(m.pattern).FindStringSubmatch(string(data))
		if got == nil {
			return fmt.Sprintf("%s has no readable version", m.path), false
		}
		if got[1] != Version {
			return fmt.Sprintf("%s says %s but the release is %s. Two manifests "+
				"disagreeing is how a build ends up labelled with the wrong version.",
				m.path, got[1], Version), false
		}
	}

	if _, ok := changelogEntryFor(Version); !ok {
		return fmt.Sprintf("CHANGELOG.md has no [%s] entry. A release nobody can "+
			"read the changes for is not a release.", Version), false
	}

	// The clean-room check is opt-in because it pulls a container image and
	// takes minutes, but a release that skips it is exactly how D10 happened:
	// a bundle nobody had ever started on a machine that was not the build
	// machine.
	if os.Getenv("SKIP_CLEANROOM") == "" {
		if _, err := os.Stat("tools/cleanroom_check.sh"); err == nil {
			fmt.Println("Running the clean-room launch check (set SKIP_CLEANROOM=1 to skip)...")
			clean := exec.Command("bash", "tools/cleanroom_check.sh")
			clean.Stdout = os.Stdout
			clean.Stderr = os.Stderr
			if err := clean.Run(); err != nil {
				return "the clean-room launch check failed. A bundle that cannot " +
					"start on the oldest supported distro is not releasable.", false
			}
		}
	}

	return "", true
}

var changelogHeading = regexp.MustCompile(`(?m)^## \[([0-9]+\.[0-9]+\.[0-9]+)\]`)

// changelogEntryFor returns the body of the CHANGELOG section for a version.
func changelogEntryFor(version string) (string, bool) {
	data, err := os.ReadFile("CHANGELOG.md")
	if err != nil {
		return "", false
	}
	lines := strings.Split(string(data), "\n")

	for i, line := range lines {
		m := changelogHeading.FindStringSubmatch(line)
		if m == nil || m[1] != version {
			continue
		}
		var body []string
		for _, next := range lines[i+1:] {
			// The next version heading ends this section.
			if changelogHeading.MatchString(next) || strings.HasPrefix(next, "# ") {
				break
			}
			body = append(body, next)
		}
		return strings.TrimSpace(strings.Join(body, "\n")), true
	}
	return "", false
}

// copyTree copies a directory and returns a digest over every copied file's
// contents and relative path.
//
// The digest covers paths as well as bytes, because two trees can have
// identical bytes and still differ in layout, and a layout difference is a
// real difference to whoever unpacks them.
func copyTree(src, dst string) (string, error) {
	entries := map[string]string{} // relative path -> sha256

	err := filepath.Walk(src, func(path string, info os.FileInfo, err error) error {
		if err != nil {
			return err
		}
		rel, err := filepath.Rel(src, path)
		if err != nil {
			return err
		}
		if info.IsDir() {
			return os.MkdirAll(filepath.Join(dst, rel), 0o755)
		}
		sum, err := fileDigest(path)
		if err != nil {
			return err
		}
		entries[rel] = sum
		return copyFile(path, filepath.Join(dst, rel))
	})
	if err != nil {
		return "", err
	}

	return digestOfEntries(entries), nil
}

func copyFile(src, dst string) error {
	if err := os.MkdirAll(filepath.Dir(dst), 0o755); err != nil {
		return err
	}
	in, err := os.Open(src)
	if err != nil {
		return err
	}
	defer in.Close()

	info, err := in.Stat()
	if err != nil {
		return err
	}
	// Preserve the executable bit: a Linux bundle without it will not launch,
	// and the checksum would match a build that cannot start.
	out, err := os.OpenFile(dst, os.O_WRONLY|os.O_CREATE|os.O_TRUNC, info.Mode().Perm())
	if err != nil {
		return err
	}
	defer out.Close()

	if _, err := io.Copy(out, in); err != nil {
		return err
	}
	return os.Chmod(dst, info.Mode().Perm())
}

func fileDigest(path string) (string, error) {
	f, err := os.Open(path)
	if err != nil {
		return "", err
	}
	defer f.Close()

	h := sha256.New()
	if _, err := io.Copy(h, f); err != nil {
		return "", err
	}
	return hex.EncodeToString(h.Sum(nil)), nil
}

// digestOfEntries folds sorted per-file digests into one tree digest.
//
// Sorted first: hashing a map in iteration order would make the digest depend
// on Go's map internals, and the same tree would hash differently between
// runs on different machines.
func digestOfEntries(entries map[string]string) string {
	paths := make([]string, 0, len(entries))
	for p := range entries {
		paths = append(paths, p)
	}
	sort.Strings(paths)

	h := sha256.New()
	for _, p := range paths {
		fmt.Fprintf(h, "%s  %s\n", entries[p], p)
	}
	return hex.EncodeToString(h.Sum(nil))
}

func writeReleaseManifest(outDir string, artifacts map[string]string) {
	var b strings.Builder
	fmt.Fprintf(&b, "name: quick-rts\n")
	fmt.Fprintf(&b, "version: %s\n", Version)
	fmt.Fprintf(&b, "status: %s\n\n", releaseStatus)
	fmt.Fprintf(&b, "# %s is pre-release software.\n", releaseStatus)
	fmt.Fprintf(&b, "# D8 (human keyboard-only playthrough) and D10 (clean-container\n")
	fmt.Fprintf(&b, "# launch) are open. Do not present this build as finished.\n\n")

	fmt.Fprintf(&b, "[artifacts]\n")
	for _, name := range sortedKeys(artifacts) {
		fmt.Fprintf(&b, "%s = %s\n", name, artifacts[name])
	}

	changes, _ := changelogEntryFor(Version)
	fmt.Fprintf(&b, "\n[changes]\n%s\n", changes)

	if err := os.WriteFile(filepath.Join(outDir, "manifest.toml"), []byte(b.String()), 0o644); err != nil {
		fmt.Printf("❌ Could not write manifest: %v\n", err)
	}
}

func sortedKeys(m map[string]string) []string {
	keys := make([]string, 0, len(m))
	for k := range m {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	return keys
}

func printReleaseHelp() {
	fmt.Println()
	fmt.Println("A release must satisfy, in order:")
	fmt.Println("  1. a clean working tree")
	fmt.Println("  2. app/pubspec.yaml and native/Cargo.toml both at", Version)
	fmt.Println("  3. a CHANGELOG.md entry for", Version)
	fmt.Println()
	fmt.Println("Output: build/release/" + Version + "/{web,linux-x64,manifest.toml}")
}

// runCapture runs a command and returns its stdout.
func runCapture(name string, args ...string) (string, error) {
	cmd := exec.Command(name, args...)
	out, err := cmd.Output()
	return string(out), err
}
