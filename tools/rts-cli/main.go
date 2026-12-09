package main

import (
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
)

func main() {
	if len(os.Args) < 2 {
		printHelp()
		return
	}

	command := os.Args[1]
	switch command {
	case "setup":
		setup()
	case "check":
		check()
	case "test":
		testAll()
	case "gen":
		generate()
	case "dev":
		target := "linux"
		if len(os.Args) > 2 {
			target = os.Args[2]
		}
		mode := "editor"
		if len(os.Args) > 3 {
			mode = os.Args[3]
		}
		dev(target, mode)
	case "verify":
		target := "all"
		if len(os.Args) > 2 {
			target = os.Args[2]
		}
		verify(target)
	case "migrate":
		migrate(os.Args[2:])
	case "release":
		release()
	case "package":
		if len(os.Args) < 3 {
			fmt.Println("Usage: rts package [editor|game] [linux|windows|macos|web]")
			fmt.Println("       rts package campaign <path.rtscampaign> [linux|windows|macos|web]")
			return
		}
		if os.Args[2] == "campaign" {
			if len(os.Args) < 4 {
				fmt.Println("Usage: rts package campaign <path.rtscampaign> [linux|windows|macos|web]")
				return
			}
			bundlePath := os.Args[3]
			target := defaultDesktopTarget()
			if len(os.Args) > 4 {
				target = os.Args[4]
			}
			pkgCampaign(bundlePath, target)
			return
		}
		mode := os.Args[2]
		target := defaultDesktopTarget()
		if len(os.Args) > 3 {
			target = os.Args[3]
		}
		pkg(mode, target)
	default:
		printHelp()
	}
}

func printHelp() {
	fmt.Println("Quick-RTS CLI Tool")
	fmt.Println("Usage:")
	fmt.Println("  rts setup             - Check and install prerequisites")
	fmt.Println("  rts check             - Run diagnostics (Rust check, bridge gen, Flutter analyze)")
	fmt.Println("  rts test              - Run all test suites (Rust unit tests & Flutter integration tests)")
	fmt.Println("  rts gen               - Generate Rust/Dart bridge code")
	fmt.Println("  rts verify [linux|web|all] - Run the browser/desktop parity checks")
	fmt.Println("  rts dev [linux|web] [editor|game] - Run in development mode")
	fmt.Println("  rts package [editor|game] [linux|windows|macos|web] - Package for distribution")
	fmt.Println("  rts package campaign <file.rtscampaign> [linux|windows|macos|web] - Package standalone game with custom campaign")
	fmt.Println("  rts migrate <path>... - Upgrade .rtsmap/.rtsmission files to the current format")
	fmt.Println("  rts release          - Stage a versioned, checksummed release")
}

func testAll() {
	fmt.Println("=== Running Quick-RTS Test Suites ===")
	failed := false
	fmt.Println("[1/2] Running Native Rust Unit Tests...")
	if err := os.Chdir("native"); err == nil {
		if err := run("cargo", "test"); err != nil {
			fmt.Printf("❌ Cargo test failed: %v\n", err)
			failed = true
		} else {
			fmt.Println("✅ Cargo unit tests passed.")
		}
		os.Chdir("..")
	}

	fmt.Println("\n[2/2] Running Flutter Tests...")
	if err := os.Chdir("app"); err == nil {
		if err := run("flutter", "test"); err != nil {
			fmt.Printf("❌ Flutter test failed: %v\n", err)
			failed = true
		} else {
			fmt.Println("✅ Flutter tests passed.")
		}
		os.Chdir("..")
	}
	fmt.Println("\n=== Test Suite Run Complete ===")
	if failed {
		os.Exit(1)
	}
}

func run(name string, args ...string) error {
	// Try local tools directory or standard global paths first if not in PATH
	flutterPath := "/opt/flutter/bin"
	if _, err := os.Stat("tools/flutter/bin"); err == nil {
		flutterPath, _ = os.Getwd()
		flutterPath += "/tools/flutter/bin"
	}

	if _, err := exec.LookPath(name); err != nil {
		if name == "flutter" {
			name = flutterPath + "/flutter"
		}
	}

	// Ensure specific tools are found
	if name == "wasm-pack" {
		home, _ := os.UserHomeDir()
		p := home + "/.cargo/bin/wasm-pack"
		if _, err := os.Stat(p); err == nil {
			name = p
		}
	}
	if name == "flutter_rust_bridge_codegen" {
		home, _ := os.UserHomeDir()
		paths := []string{home + "/.cargo/bin/flutter_rust_bridge_codegen", "/usr/local/bin/flutter_rust_bridge_codegen"}
		for _, p := range paths {
			if _, err := os.Stat(p); err == nil {
				name = p
				break
			}
		}
	}
	cmd := exec.Command(name, args...)

	// Ensure flutter is in PATH for tools that need it
	newPath := flutterPath + ":" + os.Getenv("PATH")
	cmd.Env = append(os.Environ(), "PATH="+newPath)

	cmd.Stdout = os.Stdout
	cmd.Stderr = os.Stderr
	fmt.Printf("Executing: %s %v\n", name, args)
	return cmd.Run()
}

func setup() {
	fmt.Println("Checking prerequisites...")

	checks := [][]string{
		{"flutter", "--version"},
		{"rustc", "--version"},
		{"cargo", "--version"},
		{"go", "version"},
	}

	for _, c := range checks {
		if err := run(c[0], c[1:]...); err != nil {
			fmt.Printf("Error: %s not found in PATH\n", c[0])
		}
	}

	if runtime.GOOS == "linux" {
		fmt.Println("\nTip: Ensure libgtk-3-dev and libgl-dev are installed via apt.")
	}
}

func generate() {
	fmt.Println("Generating bridge code...")
	err := run("flutter_rust_bridge_codegen", "generate")
	if err != nil {
		fmt.Printf("Generation failed: %v\n", err)
	}
}

// wasmBuildCommand builds the browser engine module.
//
// --no-default-features drops the flutter_rust_bridge bridge, which
// unconditionally starts a Web Worker pool on wasm and needs a
// SharedArrayBuffer-backed memory (nightly + -Z build-std). The browser uses the
// hand-written wasm-bindgen facade in native/src/web_api.rs instead, which also
// cuts the module from ~2.6 MB to ~330 KB.
//
// --target web (ES module) is correct: the Dart side dynamic-imports it and
// awaits the default init function.
func wasmBuildCommand(release bool) []string {
	args := []string{
		"build",
		"--target", "web",
		"--out-dir", "pkg",
		"--out-name", "native",
		"--no-default-features",
	}
	if release {
		args = append(args, "--release")
	}
	return args
}

// stageWasm copies the built module where `flutter build web` picks it up.
func stageWasm() error {
	os.Chdir("native")
	defer os.Chdir("..")

	if err := os.MkdirAll("../app/web/pkg", 0o755); err != nil {
		return fmt.Errorf("creating ../app/web/pkg: %w", err)
	}

	for _, f := range []string{"native.js", "native_bg.wasm", "package.json"} {
		data, err := os.ReadFile("pkg/" + f)
		if err != nil {
			return fmt.Errorf("reading pkg/%s: %w", f, err)
		}
		dst := "../app/web/pkg/" + f
		if err := os.WriteFile(dst, data, 0o644); err != nil {
			return fmt.Errorf("writing %s: %w", dst, err)
		}
	}
	return nil
}

// buildAndInstallEngine compiles the Rust engine and copies the shared library
// into the Flutter bundle.
//
// This step is mandatory and easy to forget: `flutter build linux` does NOT
// compile the Rust crate and does NOT copy the result. It leaves whatever
// libnative.so happens to be in the bundle directory, so an app can silently
// ship a months-old engine. flutter_rust_bridge's content-hash check is what
// catches that, and it fails with a message that does not mention build
// staleness at all.
func defaultDesktopTarget() string {
	switch runtime.GOOS {
	case "windows":
		return "windows"
	case "darwin":
		return "macos"
	default:
		return "linux"
	}
}

func engineLibPaths(target string, release bool) (srcRel, dstRel string) {
	profile := "debug"
	winProfile := "Debug"
	macProfile := "Debug"
	if release {
		profile = "release"
		winProfile = "Release"
		macProfile = "Release"
	}
	switch target {
	case "windows":
		return filepath.Join("target", profile, "native.dll"),
			filepath.Join("..", "app", "build", "windows", "x64", "runner", winProfile, "native.dll")
	case "macos":
		return filepath.Join("target", profile, "libnative.dylib"),
			filepath.Join("..", "app", "build", "macos", "Build", "Products", macProfile, "app.app", "Contents", "Frameworks", "libnative.dylib")
	default:
		return filepath.Join("target", profile, "libnative.so"),
			filepath.Join("..", "app", "build", "linux", "x64", profile, "bundle", "lib", "libnative.so")
	}
}

func buildAndInstallEngineForTarget(target string, release bool) bool {
	if err := os.Chdir("native"); err != nil {
		fmt.Printf("Error: %v\n", err)
		return false
	}
	cargoArgs := []string{"build"}
	profile := "debug"
	if release {
		cargoArgs = append(cargoArgs, "--release")
		profile = "release"
	}
	if err := run("cargo", cargoArgs...); err != nil {
		os.Chdir("..")
		fmt.Printf("Error: cargo build failed: %v\n", err)
		return false
	}

	src, dst := engineLibPaths(target, release)
	data, err := os.ReadFile(src)
	if err != nil {
		os.Chdir("..")
		fmt.Printf("Error: reading %s: %v\n", src, err)
		return false
	}

	if err := os.MkdirAll(filepath.Dir(dst), 0o755); err != nil {
		os.Chdir("..")
		fmt.Printf("Error: creating bundle lib directory: %v\n", err)
		return false
	}
	if err := os.WriteFile(dst, data, 0o755); err != nil {
		os.Chdir("..")
		fmt.Printf("Error: installing engine: %v\n", err)
		return false
	}
	os.Chdir("..")
	fmt.Printf("Installed Rust engine (%s/%s) -> %s (%d bytes)\n", target, profile, dst, len(data))
	return true
}

func buildAndInstallEngine(mode string) bool {
	return buildEngineProfile(true)
}

func buildEngineProfile(release bool) bool {
	return buildAndInstallEngineForTarget(defaultDesktopTarget(), release)
}

func buildWasm(release bool) bool {
	os.Chdir("native")
	err := run("wasm-pack", wasmBuildCommand(release)...)
	os.Chdir("..")
	if err != nil {
		fmt.Printf("Error: wasm build failed: %v\n", err)
		return false
	}
	if err := stageWasm(); err != nil {
		fmt.Printf("Error: staging wasm: %v\n", err)
		return false
	}
	return true
}

// verify runs the checks that ordinary unit tests cannot reach.
//
// The browser engine is wasm, and `flutter test` runs on the Dart VM where
// package:web and dart:js_interop do not exist. Without this, nothing enforces
// that the browser build still agrees with the engine the desktop build links.
func verify(target string) {
	fmt.Println("=== Quick-RTS Verification ===")

	ran := 0
	failed := 0

	if target == "all" || target == "linux" {
		ran++
		fmt.Println("\n[1/2] Desktop bundle ships the current Rust engine...")
		if !buildAndInstallEngine("editor") {
			failed++
		} else if err := verifyBundleEngine(); err != nil {
			fmt.Printf("❌ %v\n", err)
			failed++
		} else {
			fmt.Println("✅ Bundle engine matches the freshly built library.")
		}
	}

	if target == "all" || target == "web" {
		ran++
		fmt.Println("\n[2/2] Browser engine parity...")
		// The harness builds the Flutter bundle but not the engine module, so
		// stage it here or the bundle ships without a wasm engine.
		if !buildWasm(true) {
			failed++
		} else if err := run("node", "tools/verify_web.mjs"); err != nil {
			fmt.Printf("❌ browser verification failed: %v\n", err)
			failed++
		} else {
			fmt.Println("✅ Browser checks passed.")
		}
	}

	if failed > 0 {
		fmt.Printf("\n=== Verification FAILED (%d of %d checks) ===\n", failed, ran)
		os.Exit(1)
	}
	fmt.Printf("\n=== Verification passed (%d checks) ===\n", ran)
}

// verifyBundleEngine confirms the shipped libnative.so is byte-identical to what
// cargo just produced.
//
// `flutter build linux` neither compiles the Rust crate nor refreshes the
// library in the bundle, so an app can silently ship a months-old engine. This
// is the check that would have caught it.
func verifyBundleEngine() error {
	built, err := os.ReadFile("native/target/release/libnative.so")
	if err != nil {
		return fmt.Errorf("reading freshly built engine: %w", err)
	}
	shipped, err := os.ReadFile("app/build/linux/x64/release/bundle/lib/libnative.so")
	if err != nil {
		return fmt.Errorf("reading bundled engine: %w", err)
	}
	if len(built) != len(shipped) {
		return fmt.Errorf("bundled engine is %d bytes, freshly built is %d",
			len(shipped), len(built))
	}
	if string(built) != string(shipped) {
		return fmt.Errorf("bundled engine differs from the freshly built library")
	}
	return nil
}

func dev(target, mode string) {
	if target != "linux" && target != "web" {
		fmt.Printf("Unsupported target %q. Supported: linux, web.\n", target)
		return
	}

	generate()

	if target == "web" {
		fmt.Println("Building browser engine module (wasm-bindgen facade)...")
		if !buildWasm(false) {
			return
		}
	} else if !buildEngineProfile(false) {
		return
	}

	fmt.Printf("Running Flutter on %s (Mode: %s)...\n", target, mode)
	os.Chdir("app")
	run("flutter", "run", "-d", target, "--dart-define=MODE="+mode)
}

func check() {
	fmt.Println("=== Quick-RTS Diagnostic Health Check ===")
	fmt.Println("[1/3] Generating bridge code...")
	if err := run("flutter_rust_bridge_codegen", "generate"); err != nil {
		fmt.Printf("❌ Bridge generation failed: %v\n", err)
	} else {
		fmt.Println("✅ Bridge generation succeeded.")
	}

	fmt.Println("\n[2/3] Checking Rust codebase...")
	if err := os.Chdir("native"); err == nil {
		if err := run("cargo", "check"); err != nil {
			fmt.Printf("❌ Rust cargo check failed: %v\n", err)
		} else {
			fmt.Println("✅ Rust codebase passed checks.")
		}
		os.Chdir("..")
	}

	fmt.Println("\n[3/3] Analyzing Flutter app...")
	if err := os.Chdir("app"); err == nil {
		if err := run("flutter", "analyze"); err != nil {
			fmt.Printf("⚠️ Flutter analyze emitted warnings/errors: %v\n", err)
		} else {
			fmt.Println("✅ Flutter app passed analysis cleanly.")
		}
		os.Chdir("..")
	}
	fmt.Println("\n=== Diagnostic Check Complete ===")
}

func pkg(mode, target string) {
	if target != "linux" && target != "windows" && target != "macos" && target != "web" {
		fmt.Printf("Unsupported target %q. Supported: linux, windows, macos, web.\n", target)
		return
	}

	fmt.Printf("Packaging %s for %s...\n", mode, target)

	if target == "web" {
		if !buildWasm(true) {
			return
		}
		os.Chdir("app")
		run("flutter", "build", "web", "--release", "--no-wasm-dry-run", "--dart-define=MODE="+mode)
		os.Chdir("..")
		fmt.Println("\nPackaging complete. Artifacts in app/build/web/")
		return
	}

	// Must run before `flutter build`, which can initialize or overwrite bundle dirs.
	if !buildAndInstallEngineForTarget(target, true) {
		return
	}
	os.Chdir("app")
	run("flutter", "build", target, "--release", "--dart-define=MODE="+mode)

	// Re-install engine after `flutter build` so the bundle is guaranteed to ship
	// the freshly compiled shared library (`libnative.so`, `native.dll`, or `libnative.dylib`).
	if err := os.Chdir(".."); err == nil {
		if !buildAndInstallEngineForTarget(target, true) {
			return
		}
	} else {
		return
	}
	switch target {
	case "windows":
		fmt.Println("\nPackaging complete. Artifacts in app/build/windows/x64/runner/Release/")
	case "macos":
		fmt.Println("\nPackaging complete. Artifacts in app/build/macos/Build/Products/Release/app.app/")
	default:
		fmt.Println("\nPackaging complete. Artifacts in app/build/linux/x64/release/bundle/")
	}
}

// pkgCampaign builds a standalone game runtime and bundles a user-authored
// .rtscampaign package directly beside it so players can launch it out of the box.
func pkgCampaign(bundlePath, target string) {
	data, err := os.ReadFile(bundlePath)
	if err != nil {
		fmt.Printf("Error reading campaign bundle %s: %v\n", bundlePath, err)
		os.Exit(1)
	}
	pkg("game", target)

	name := filepath.Base(bundlePath)
	var dstDir string
	switch target {
	case "web":
		dstDir = filepath.Join("app", "build", "web", "campaigns")
	case "windows":
		dstDir = filepath.Join("app", "build", "windows", "x64", "runner", "Release", "campaigns")
	case "macos":
		dstDir = filepath.Join("app", "build", "macos", "Build", "Products", "Release", "app.app", "Contents", "Resources", "campaigns")
	default:
		dstDir = filepath.Join("app", "build", "linux", "x64", "release", "bundle", "campaigns")
	}
	if err := os.MkdirAll(dstDir, 0o755); err != nil {
		fmt.Printf("Error creating %s: %v\n", dstDir, err)
		os.Exit(1)
	}
	dst := filepath.Join(dstDir, name)
	if err := os.WriteFile(dst, data, 0o644); err != nil {
		fmt.Printf("Error bundling campaign into %s: %v\n", dst, err)
		os.Exit(1)
	}
	fmt.Printf("✅ Bundled custom campaign -> %s (%d bytes)\n", dst, len(data))
}
