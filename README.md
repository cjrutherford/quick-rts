# Quick-RTS Engine Proof of Concept

A highly portable, high-performance RTS engine built with **Rust** for simulation/rendering and **Flutter** for UI/Tooling.

## Status: in productionisation

This project is **not yet a finished game.** It is an RTS engine and authoring
Studio undergoing a documented push toward something releasable. See
[`docs/plans/2026-10-02-production-readiness-plan.md`](docs/plans/2026-10-02-production-readiness-plan.md)
for the slice-by-slice plan, and
[`docs/plans/2026-10-02-rts-platform-roadmap.md`](docs/plans/2026-10-02-rts-platform-roadmap.md)
for the longer-term platform plan.

`SOUL.md` and `GEMINI.md` are the vision documents. They describe the intended
destination, not the current state.

## Supported targets

| Target | Status | Notes |
|---|---|---|
| **Linux x86-64 desktop** | **Supported.** Primary target. Unified Rust WGPU 3D renderer active. Requires **Ubuntu 24.04 or newer** (glibc 2.39+, GCC 13+ libstdc++). |
| **Windows x64 / macOS arm64** | **Supported.** Native desktop runners packaged via GitHub Actions (`./rts package <mode> windows|macos`). |
| **Web (WASM + WebGPU / WebGL2)** | **Supported.** Same Rust simulation & WGPU 3D renderer via `wasm-bindgen`: uses hardware WebGPU when available and automatically falls back to **WebGL2** with zero browser flags on Linux Chrome, Firefox, and Safari. |
| Android / iOS | Planned; not built or tested yet. |

### Why Ubuntu 24.04 is the Linux floor

The floor is set by two different link-time requirements, and they are not the
same requirement:

- The **Rust engine** is rebuilt inside a pinned `rust:1-bookworm` container by
  `tools/build_portable_engine.sh`, so it only needs `GLIBC_2.34`.
- Flutter's **Linux runner executable** is produced by `flutter build linux` on
  the build machine and links against that machine's libstdc++, needing
  `GLIBCXX_3.4.32` -- GCC 13. Rebuilding the Rust side cannot lower this.

Ubuntu 24.04 is the oldest widely used distribution carrying GCC 13. Debian 12
is *not* supported: it ships glibc 2.36 and an older libstdc++, and the bundle
will not start there.

This is verified, not assumed. `tools/cleanroom_check.sh` installs only the
runtime libraries into a bare container, asserts no toolchain is present, checks
that every library `ldd` reports resolves, and confirms the app starts and
initialises its renderer:

```
./rts package game linux
./tools/build_portable_engine.sh
./tools/cleanroom_check.sh
```

It proves dependency closure and launch. It does not prove the game is playable
end to end -- that still needs a person.

### How the browser target works

If unit movement stutters, append `?performance=1` to the game URL and reload.
This uses simpler foliage and riflemen, a coarser terrain mesh and one sample per pixel.
Units keep their animations, contact shadows and selection rings. The renderer
lights meshes at their vertices, keeps team colors and skips procedural paint
patterns, polished reflections, cast shadows and outlines. Software renderers,
including Vulkan on the CPU, use this profile automatically. WebGL2 caches terrain lighting
and grain when the map changes. Fog of war and water ripples still update during play.
Remove the parameter and reload to restore automatic settings. The option lasts
only for that URL and leaves campaign progress unchanged.

The browser and desktop builds share the Rust simulation and use different bindings.

| | Desktop | Browser |
|---|---|---|
| Binding | `flutter_rust_bridge` (FFI) | wasm-bindgen facade |
| Rust entry point | `native/src/api.rs` | `native/src/web_api.rs` |
| Renderer | Rust WGPU 3D (`128×128` multi-biome terrain, 22 meshes, `1024×1024` atlas) | Same Rust WGPU 3D renderer (WebGPU with automatic WebGL2 fallback) |
| Build | `cargo build --release` | `wasm-pack build --target web --release --no-default-features` |

`flutter_rust_bridge` 2.x cannot be used in the browser: it unconditionally
starts a Web Worker pool and `postMessage`s the Wasm `Memory` to each worker,
which needs a `SharedArrayBuffer`-backed memory. Rust's prebuilt
`wasm32-unknown-unknown` standard library is not built with atomics, so the link
fails. That is present in every 2.x release and has no single-threaded path, so
the browser build compiles the bridge out with `--no-default-features` and uses
the hand-written facade instead. This needs only stable Rust.

Cross-target determinism is asserted by
`native/tests/cross_target_reference.rs`: a scripted sequence must produce the
same checksum natively and in a browser.

The application **refuses to run** and shows a specific diagnostic if the
simulation engine cannot be loaded, rather than displaying something that looks
like a game. This previously masked a broken web build, which appeared to work
only because it silently ran a separate Dart simulation.

## Architecture Overview
- **Simulation Core (Rust):** Deterministic 60 Hz ECS (`hecs`), flow-field and A* pathfinding, flat armor mitigation, per-unit attack intervals, true 3-faction combat, marching `WaveRaider` mission waves, economy/supply/production queues, and cross-target state checksumming.
- **Rendering Pipeline (Rust + WGPU):** Unified 3D renderer across Desktop and WebGPU with `128×128` smooth multi-biome terrain, recessed animated water & volcanic lava lakes, 6 regional biome themes, 22 custom 3D meshes (including flora & boulders), a `1024×1024` procedural material atlas, contact shadows, selection rings, and combat tracers.
- **Authoring Studio & Game Runtime (Flutter/Dart):** Dual `editor` / `game` profiles featuring terrain/biome sculpting, Unit Palette, Unit Forge (live custom unit authoring), Story/Mission Designer, Campaign Sequencer, portable `.rtscampaign` (`RTSCAMP1`) export/install, Undo/Redo, instant Playtest, and a 10-mission showcase campaign across 3 factions.
- **Bridge (`flutter_rust_bridge` / `wasm-bindgen`):** Parity-tested native FFI and browser WASM bindings with automated cross-target checksum verification.

## The RTS CLI Tool
The project includes a built-in automation tool `./rts` in the root directory. This is the **primary way** to build, run, and package the project.

### 1. Initial Setup
Check your environment and detect local SDKs:
```bash
./rts setup
```
*Prerequisites: Flutter SDK, Rust (1.89+), Go, and standard build tools (clang, libgtk-3-dev, etc.)*

### 2. Development
```bash
# Editor on Linux Desktop (WGPU renderer)
./rts dev linux editor

# Standalone game runtime
./rts dev linux game

# In a browser (builds the wasm engine, then serves)
./rts dev web editor
```

### 3. Packaging & Distribution
The engine supports two runtime profiles: `editor` (full tooling) and `game` (standalone runtime).

```bash
./rts package editor linux    # -> app/build/linux/x64/release/bundle/
./rts package game linux
./rts package game web        # -> app/build/web/
```

## Advanced: Manual Operations

```bash
# Bridge Generation
flutter_rust_bridge_codegen generate

# Manual Desktop Build
cd app && flutter build linux --release
```

## Verification

```bash
# Rust: unit, determinism, render-regression and serialization tests
cargo test --manifest-path native/Cargo.toml

# Flutter: analyzer and tests
cd app && flutter analyze && flutter test

# Everything the CLI wraps
./rts check && ./rts test
```

The render tests read back the actual GPU framebuffer and assert it is not a flat
fill. They were added after the renderer shipped two independent defects that
made it draw nothing at all; see the production plan, §1.

### Parity checks that unit tests cannot reach

Two things escape `flutter test`:

- **The browser engine is wasm.** `package:web` and `dart:js_interop` do not
  exist on the Dart VM, so nothing in the normal suite can touch it.
- **`flutter build linux` does not compile the Rust crate.** It leaves whatever
  `libnative.so` happens to be in the bundle directory, so an app can silently
  ship a months-old engine.

`./rts verify` closes both:

```bash
./rts verify        # both
./rts verify web    # browser parity only
./rts verify linux  # bundle-engine freshness only
```

It builds the wasm engine, builds the web bundle, drives a headless Chrome with
no npm dependencies, and asserts that the browser reproduces the checksum pinned
in `native/tests/cross_target_reference.rs`. It also byte-compares the bundled
`libnative.so` against a fresh `cargo build`.

Binding drift between the two engine surfaces is caught at compile time by
`native/tests/binding_parity.rs`, which compares `api.rs`, `web_api.rs` and the
Dart binding and requires any deliberate difference to be listed explicitly.

## Project Structure

The Flutter application is split so no file exceeds 400 lines:

```
lib/main.dart                          entry point and app shell
lib/src/state/studio_controller.dart   state + the frame loop
lib/src/state/studio_actions.dart      commands
lib/src/state/frame_signal.dart        60 Hz repaint signal (canvas only)
lib/src/engine/game_engine.dart        typed wrapper over the bridge
lib/src/data/project_store.dart        project / scene / map IO
lib/src/ui/editor/                     toolbar, panels, inspector, minimap, status bar
lib/src/ui/game/                       HUD and outcome overlay
lib/src/ui/canvas/                     viewport and 2D painter
```

The canvas listens to a dedicated 60 Hz signal; everything else listens to the
controller, which notifies on discrete events and at a throttled 5 Hz status
rate. A paused, idle studio performs no engine work and triggers no rebuilds.

### Economy

Units and structures are **data**, not code: `native/content/units.json` is
embedded and parsed once, and everything is addressed by a stable string ID.

- **Supply** comes from the buildings you own and is spent on the units you
  train. Units a scenario hands you are free.
- **Production** is a per-building queue. Gold is charged when you order, the
  unit appears at the rally point when the timer ends, and cancelling refunds
  what you have not spent.
- **Harvesting is a delivery loop.** A worker fills up at a mine, walks to a
  refinery, and only then is the gold yours. Lose the refinery mid-trip and the
  load is gone.
- Refusals are named. Asking for a unit you cannot afford, or one that would
  exceed supply, tells you which rule blocked it instead of doing nothing.

The **PRODUCTION** tab in the right rail holds supply, the build list and every
queue. Placement previews are validated by the engine, so the ghost cannot
promise something the build then refuses. Escape cancels.

### Missions

Missions are **documents**, not code. `native/content/missions/*.json` declares
spawns, resources, terrain, objectives, timed triggers, briefing text and the
player's economy. Adding a campaign means adding a file.

```json
{
  "format": "RTSMISSION1",
  "id": "mission_1_siege_of_iron_pass",
  "objectives": [
    { "type": "hold_zone", "label": "Hold the Iron Pass",
      "zone": { "x0": -0.5, "y0": -0.1, "x1": 0.5, "y1": 0.35 },
      "required": 3, "seconds": 150 }
  ],
  "triggers": [
    { "action": "spawn_wave", "at_second": 30, "label": "Wave 1",
      "wave": { "spawns": [
        { "def_id": "swarm_spawnling", "x": 0.5, "y": 0.5, "count": 6 } ] } }
  ]
}
```

Missions support `eliminate`, `hold_zone`, `survive`, `reach`, `escort` and `spend`.
Hold timers reset when fewer than the required number of mobile allies remain
in the area. Losing a convoy before delivery ends the mission. Elimination
requires defeating scheduled reinforcements belonging to the target factions.

**Play Campaign** opens the briefing, which names the objective before you start.
During play, click the current order to center the camera on its destination.
Keep troops or towers at headquarters when the column moves out. Losing
headquarters ends the mission even when the convoy has already arrived.

In the Basin you can stop the two pumps in either order. At the Nexus the
roads release different groups of travelers. In the Citadel, return the key
to the outer gate after opening both breaches. The final broadcast requires
four troops at the controls after the garden road opens.

The voice button beside the sound effects control mutes spoken orders, radio
messages and unit replies. Turning it back on repeats active orders. The
[bundled voice cast](tools/voices/README.md) plays in the browser and through
`ffplay` on desktop. Custom lines use browser speech synthesis, `spd-say` on
Linux or `say` on macOS.

Run `cargo test --release --manifest-path native/Cargo.toml --test campaign_orders -- --nocapture`
to replay the [ten mission balance checks](docs/reports/campaign-playtest.md).

- `/app`: Flutter source code, C++ Linux runner, and Dart bridge definitions.
- `/native`: Rust source code, WGPU renderer, ECS simulation, and pathfinding logic.
- `/native/tests`: Integration tests (render regression, determinism, serialization, cross-target reference).
- `/app/lib/src/engine/web_engine.dart`: Browser-side binding to the wasm engine.
- `/tools`: Source code for the `rts` CLI and other development utilities.
- `flutter_rust_bridge.yaml`: Configuration for the bridge code generator.
- `rts`: The compiled automation tool.
- `GEMINI.md` / `SOUL.md`: Architecture mandates and the vision document.
