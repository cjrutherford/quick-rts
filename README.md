# Quick-RTS Engine Proof of Concept

A highly portable, high-performance RTS engine built with **Rust** for simulation/rendering and **Flutter** for UI/Tooling.

## Architecture Overview
- **Simulation Core (Rust):** Deterministic ECS-based logic (`hecs`), A* pathfinding, and fixed-timestep updates.
- **Rendering Pipeline (Rust + WGPU):** Multi-backend 3D rendering (Vulkan, OpenGL, Metal, WebGPU).
- **Frontend & UI (Flutter/Dart):** Cross-platform application shell, HUD, and editor tooling.
- **Bridge (flutter_rust_bridge):** High-speed FFI and WASM glue for communication between Dart and Rust.
- **Performance:** Zero-copy GPU texture sharing on Desktop; CPU-mapped fallback for Web.

---

## The RTS CLI Tool

The project includes a built-in automation tool `./rts` in the root directory. This is the **primary way** to build, run, and package the project.

### 1. Initial Setup
Check your environment and detect local SDKs:
```bash
./rts setup
```
*Prerequisites: Flutter SDK, Rust (1.89+), Go, and standard build tools (clang, libgtk-3-dev, etc.)*

### 2. Development
Run the project in development mode. This automatically handles bridge generation and WASM compilation (for web):
```bash
# Run on Linux Desktop (Native)
./rts dev linux

# Run in Browser (WASM)
./rts dev web
```

### 3. Packaging & Distribution
The engine supports two primary distribution modes: `editor` (full tooling) and `game` (standalone runtime).

#### Linux Desktop
```bash
# Package the Editor
./rts package editor linux

# Package the standalone Game
./rts package game linux
```
*Outputs: `app/build/linux/x64/release/bundle/`*

#### Web (WASM)
```bash
# Package the Editor for Web
./rts package editor web

# Package the standalone Game for Web
./rts package game web
```
*Outputs: `app/build/web/`*

---

## Advanced: Manual Operations

If you need to run operations manually without the CLI tool:

### Bridge Generation
```bash
flutter_rust_bridge_codegen generate
```

### Manual Web Build (Rust side)
```bash
cd native && wasm-pack build --target web --release
```

### Manual Desktop Build (Flutter side)
```bash
cd app && flutter build linux --release
```

---

## Project Structure
- `/app`: Flutter source code, C++ Linux runner, and Dart bridge definitions.
- `/native`: Rust source code, WGPU renderer, ECS simulation, and pathfinding logic.
- `/tools`: Source code for the `rts` CLI and other development utilities.
- `flutter_rust_bridge.yaml`: Configuration for the bridge code generator.
- `rts`: The compiled automation tool.
- `GEMINI.md`: Core architectural mandates and technical roadmap.
