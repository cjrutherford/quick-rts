package main

import (
	"bytes"
	"encoding/json"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
)

// migrate upgrades project data files to the current format.
//
// Migration runs through the engine rather than being reimplemented here, so
// the CLI and the app agree on what "current" means. A second implementation in
// the CLI would eventually disagree with the loader, and then it would migrate
// files the game cannot read.
//
// Files are migrated in place, and only after the whole set has been checked.
// Doing it one at a time would leave a project half-migrated if the fifth file
// turned out to be unrecognised.
func migrate(args []string) {
	paths := args
	if len(paths) == 0 {
		fmt.Println("Usage: rts migrate <file-or-directory>...")
		fmt.Println()
		fmt.Println("Upgrades .rtsmap and .rtsmission files to the current format.")
		fmt.Println("Directories are walked recursively.")
		return
	}

	targets, err := collectMigratable(paths)
	if err != nil {
		fmt.Printf("❌ %v\n", err)
		return
	}

	if len(targets) == 0 {
		fmt.Println("No .rtsmap or .rtsmission files found.")
		return
	}

	// Check everything first. A partially migrated project is worse than an
	// unmigrated one, because it looks migrated.
	fmt.Printf("Checking %d file(s) before changing anything...\n\n", len(targets))
	type pending struct {
		path    string
		before  string
		after   string
		changed bool
	}

	var ready []pending
	for _, path := range targets {
		before, err := os.ReadFile(path)
		if err != nil {
			fmt.Printf("❌ %s: %v\n", path, err)
			return
		}

		migrated, problem := migrateViaEngine(string(before), path)
		if problem != nil {
			// Naming the file and the reason is the whole value of this command.
			fmt.Printf("❌ %s\n   %s\n", path, problem)
			fmt.Println("\nNothing was changed. Fix the file above, or check it")
			fmt.Println("was written by a build that supports this format.")
			return
		}

		// Idempotent migration is the goal, so an unchanged file is normal and
		// worth reporting as such rather than as a no-op failure.
		ready = append(ready, pending{
			path:    path,
			before:  string(before),
			after:   migrated,
			changed: string(before) != migrated,
		})
	}

	changed := 0
	for _, p := range ready {
		if !p.changed {
			fmt.Printf("  current  %s\n", p.path)
			continue
		}
		if err := os.WriteFile(p.path, []byte(p.after), 0o644); err != nil {
			fmt.Printf("❌ could not write %s: %v\n", p.path, err)
			return
		}
		fmt.Printf("  migrated %s (%d -> %d bytes)\n", p.path, len(p.before), len(p.after))
		changed++
	}

	fmt.Printf("\n%d file(s) already current, %d migrated.\n", len(ready)-changed, changed)
}

// migrateViaEngine runs a migration through the Rust engine.
//
// The rules live in `native/src/migrations.rs` and are reached through the
// `rts-migrate` helper binary, so there is exactly one implementation of them.
// A Go reimplementation would drift from the loader, and drift here means
// rewriting project files the game can no longer read.
func migrateViaEngine(payload, path string) (string, error) {
	built := filepath.Join("native", "target", "debug", "rts-migrate")
	if _, err := os.Stat(built); err != nil {
		built = filepath.Join("native", "target", "release", "rts-migrate")
		if _, err := os.Stat(built); err != nil {
			return "", fmt.Errorf(
				"the migration helper is not built. Run 'cargo build --manifest-path native/Cargo.toml --bin rts-migrate'")
		}
	}

	cmd := exec.Command(built, path)
	cmd.Stdin = strings.NewReader(payload)
	var stdout, stderr bytes.Buffer
	cmd.Stdout = &stdout
	cmd.Stderr = &stderr

	if err := cmd.Run(); err != nil {
		return "", fmt.Errorf("migration helper failed: %v: %s", err, strings.TrimSpace(stderr.String()))
	}

	var reply struct {
		OK    bool   `json:"ok"`
		Data  string `json:"data"`
		Error string `json:"error"`
	}
	if err := json.Unmarshal(stdout.Bytes(), &reply); err != nil {
		return "", fmt.Errorf("migration helper returned unreadable output: %v", err)
	}
	if !reply.OK {
		return "", fmt.Errorf("%s", reply.Error)
	}
	return reply.Data, nil
}

// collectMigratable expands directories and keeps only known data files.
func collectMigratable(paths []string) ([]string, error) {
	seen := map[string]bool{}
	var out []string

	add := func(p string) {
		if !seen[p] {
			seen[p] = true
			out = append(out, p)
		}
	}

	for _, root := range paths {
		info, err := os.Stat(root)
		if err != nil {
			return nil, fmt.Errorf("%s: %v", root, err)
		}
		if !info.IsDir() {
			if isMigratable(root) {
				add(root)
			} else {
				return nil, fmt.Errorf("%s is not a .rtsmap or .rtsmission file", root)
			}
			continue
		}

		err = filepath.Walk(root, func(p string, fi os.FileInfo, err error) error {
			if err != nil {
				return err
			}
			if fi.IsDir() {
				return nil
			}
			if isMigratable(p) {
				add(p)
			}
			return nil
		})
		if err != nil {
			return nil, err
		}
	}

	return out, nil
}

func isMigratable(path string) bool {
	lower := strings.ToLower(path)
	return strings.HasSuffix(lower, ".rtsmap") || strings.HasSuffix(lower, ".rtsmission")
}
