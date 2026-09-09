# Quick-RTS: Architecture & Mandates

> **Reference Document:** See [SOUL.md](file:///home/cjrutherford/workspace/quick-rts/SOUL.md) for the overarching Platform Manifesto, vision, and long-term roadmap.

## Platform Identity & Core Principles
Quick-RTS is an **RTS Designer and Publishing Platform** inspired by the Blizzard RTS heritage (*StarCraft*, *WarCraft III* World Editor, and Battle.net custom games ecosystem). The platform is architected around a strict division between simulation/rendering and tooling/user-experience:

- **Rust for Heavy Lifting:** All simulation logic (deterministic ECS, pathfinding/flow-fields, spatial queries, combat resolution) and 3D hardware rendering (WGPU) live exclusively in the `native/` Rust crate.
- **Flutter for the Authoring Studio & UI Shell:** All visual designer tools, terrain palettes, unit inspectors, scenario managers, HUD overlays, and standalone player shells are built in Flutter/Dart (`app/`).
- **Determinism First:** The Rust simulation enforces a fixed 60 Hz timestep loop, deterministic math, and continuous state checksumming to support lockstep networking, replay playback, and state rewind.
- **Dual-Distribution Runtime:** Support for both `editor` mode (full Studio workspace) and `game` mode (lightweight standalone game runtime).
- **Multiplatform Portability:** Primary targets are Linux Desktop (Native GLES) and Web (WASM/WebGPU/WebGL), with architectural support for Windows/macOS and Mobile (Android/iOS).

## Technical Implementation
- **Bridge:** Uses `flutter_rust_bridge` (FRB v2) for high-speed FFI and WASM bindings. Prefer `sync` calls for fast state queries and `async` for heavy operations.
- **Rendering:** Uses `wgpu` with OpenGL/GLES on Linux Desktop for direct texture sharing via `FlTextureGL`, and CPU-mapped fallback buffers for broad compatibility.
- **ECS Simulation:** Uses `hecs` for lightweight, cache-friendly unit and entity management.
- **Navigation:** Multi-agent Flow Fields (BFS integration + 8-way vector field) for scalable group movement, supplemented by A* search for dedicated single-agent operations.
- **Persistence & Packaging:** Scene serialization (`.rtsscene` / JSON / Bincode) encapsulating terrain walkability, heightmaps, entity placements, and scenario variables into portable packages.

## Development Workflow
1. **Modify Rust API:** Update `native/src/api.rs` and underlying simulation/renderer modules.
2. **Generate Glue:** Run `./rts gen` to generate bridge Dart/Rust code.
3. **Run Diagnostics:** Run `./rts check` to validate bridge generation, Rust compiler checks, and Flutter analysis.
4. **Implement UI & Tools:** Update `app/lib/main.dart` or related widgets.
5. **Run Tests:** Run `./rts test` to verify Rust unit tests and Flutter integration tests.
6. **Validate Runtime:** Run `./rts dev linux editor` or `./rts dev linux game`.
