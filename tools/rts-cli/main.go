package main

import (
	"fmt"
	"os"
	"os/exec"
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
	case "package":
		if len(os.Args) < 3 {
			fmt.Println("Usage: rts package [editor|game] [linux|web]")
			return
		}
		mode := os.Args[2]
		target := "linux"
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
	fmt.Println("  rts dev [linux|web]   - Run in development mode")
	fmt.Println("  rts package [editor|game] [linux|web] - Package for distribution")
}

func testAll() {
	fmt.Println("=== Running Quick-RTS Test Suites ===")
	fmt.Println("[1/2] Running Native Rust Unit Tests...")
	if err := os.Chdir("native"); err == nil {
		if err := run("cargo", "test"); err != nil {
			fmt.Printf("❌ Cargo test failed: %v\n", err)
		} else {
			fmt.Println("✅ Cargo unit tests passed.")
		}
		os.Chdir("..")
	}

	fmt.Println("\n[2/2] Running Flutter Integration Tests...")
	if err := os.Chdir("app"); err == nil {
		if err := run("flutter", "test", "test/app_e2e_test.dart"); err != nil {
			fmt.Printf("❌ Flutter test failed: %v\n", err)
		} else {
			fmt.Println("✅ Flutter integration tests passed.")
		}
		os.Chdir("..")
	}
	fmt.Println("\n=== Test Suite Run Complete ===")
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
	if name == "wasm-pack" {
		home, _ := os.UserHomeDir()
		wasmPath := home + "/.cargo/bin/wasm-pack"
		if _, err := os.Stat(wasmPath); err == nil {
			name = wasmPath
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

func dev(target, mode string) {
	generate()
	if target == "web" {
		fmt.Println("Building WASM for web...")
		os.Chdir("native")
		run("wasm-pack", "build", "--target", "web")
		os.Chdir("..")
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
	fmt.Printf("Packaging %s for %s...\n", mode, target)
	
	if target == "web" {
		os.Chdir("native")
		run("wasm-pack", "build", "--target", "web", "--release")
		os.Chdir("..")
		os.Chdir("app")
		run("flutter", "build", "web", "--release", "--no-wasm-dry-run", "--dart-define=MODE="+mode)
	} else {
		fmt.Println("Building release native Rust library...")
		if err := os.Chdir("native"); err == nil {
			run("cargo", "build", "--release")
			os.Chdir("..")
		}
		os.Chdir("app")
		run("flutter", "build", "linux", "--release", "--dart-define=MODE="+mode)
		fmt.Println("\nPackaging complete. Artifacts in app/build/linux/x64/release/bundle/")
	}
}
