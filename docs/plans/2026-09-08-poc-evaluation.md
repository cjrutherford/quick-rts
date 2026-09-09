# Quick-RTS POC Evaluation

**Date:** 2026-09-08  
**Scope:** Score the current tree against a playable single-player proof of concept, list gaps, and define what “POC complete” means.  
**Evidence:** Source review of `native/src/{game,api,renderer,assets}.rs`, `app/lib/main.dart`, `tools/rts-cli/main.go`, `GEMINI.md`, `README.md`; `cargo test --lib` (7 passed); `flutter test test/app_e2e_test.dart` (1 passed).  
**Baseline:** No prior scorecard artifact exists in this workspace. Scores below are a first calibration, not a delta.

---

## Verdict

**POC readiness: 45 / 100.**  
**Product usefulness: 4.5 / 10.**  
**Engineering foundation: 6.5 / 10.**

The simulation core is further along than the playable product. Rust already has ECS units, flow-field movement, A* harvesting paths, auto-attack, gold, win/lose, snapshots, and a deterministic checksum. Flutter already has an editor shell, marquee select, scenario loader, and a CPU pixel path that can display frames.

That stack does **not** yet make a demo you can sit someone in front of and call an RTS. Click coordinates are in a different space than the renderer. Camera pan does not move the picture. Every unit is the same pyramid. Enemies stand still until a human selects them. “Game” vs “editor” is a dart-define that the UI never reads. Map save drops units. Web uses `dart:io`.

Green tests currently prove the sim math and that the Studio title renders. They do not prove a player can select a unit they can see.

---

## What “POC complete” means

A Linux desktop demo of **Siege of Iron Pass** (or Skirmish) that a stranger can play without an explanation of the engine:

1. Units on screen can be click-selected and box-selected.
2. Right-click issues a move the selected units actually follow.
3. Player units auto-attack nearby enemies; enemies aggro and fight back without being player-controlled.
4. Right-clicking a gold mine sends workers to harvest; gold goes up on a HUD.
5. Killing all enemies shows Victory and pauses. Losing all player combat units shows Defeat and pauses.
6. Editor can paint terrain, spawn player/enemy/mine, playtest, and save/load a **scene** (grid + elevation + units + gold).
7. `MODE=game` hides editor chrome and starts the selected scenario playing.
8. `./rts test` covers combat, harvest, world-space mapping, and win/lose — not only flow-field math and a title widget.

**Explicitly out of POC (YAGNI):** lockstep/rollback networking, glTF in the live renderer, fog of war, buildings/production, audio, mobile, zero-copy GPU, web packaging.

---

## Scorecard

Weights are product-first. CI/tests cannot raise a score unless they protect a user-visible capability.

| Dimension | Weight | Score /10 | Weighted | Why |
|---|---|---|---|---|
| Playable RTS loop | 25% | 3.0 | 0.75 | Combat/harvest/win exist in Rust; input mapping and idle enemies make the loop unplayable. |
| Simulation core | 20% | 6.5 | 1.30 | hecs, 60 Hz tick, flow fields, A*, avoidance, checksum, snapshot. No unit kinds, no AI, elevation ignored by nav. |
| Rendering | 10% | 4.0 | 0.40 | wgpu offscreen + CPU blit works. No depth buffer, camera unused, `render_type` unused, 400 per-cell buffer writes. |
| Editor tooling | 15% | 5.5 | 0.83 | Tools, inspector, scenarios, minimap exist. Save is grid-only. Load Data rejects the elevation format. Assets are cosmetic. |
| Game runtime / packaging | 10% | 2.0 | 0.20 | `MODE` is unused. `rts package` does not pass `--dart-define`. Publish writes a map file and claims success. |
| Cross-platform | 5% | 3.0 | 0.15 | Linux path is real. Web will hit `dart:io`. Android/iOS are Flutter scaffolds. |
| Architecture | 10% | 7.0 | 0.70 | Rust sim/render vs Flutter UI is respected. Bridge and `./rts` exist. UI is one 1909-line widget. |
| Test / release confidence | 5% | 4.0 | 0.20 | 7 Rust tests pass; Flutter test is a title check. No git, no CI, no combat/harvest/input tests. |
| **Total** | **100%** | | **4.53** | **45 / 100 POC readiness** |

---

## What is actually implemented

### Simulation (`native/src/game.rs`)

- 20×20 walkable grid + elevation field.
- Units as hecs entities with color, speed, optional `CombatStats`, `ResourceNode`, `Gatherer`, `Selected`, `Path`, `FlowTarget`.
- Flow-field group move (BFS integration + 8-neighbor vectors).
- Legacy A* paths still used for gatherers.
- Local overlap relaxation.
- Auto-attack when an enemy is in range 0.35.
- Harvest: 10 gold / second while within 0.15 of a mine; mines despawn at 0.
- Victory if no alliance-1 combatants; Defeat if no alliance-0 combatants.
- djb2 checksum over tick, gold, sorted unit poses.
- bincode snapshot of map + units (gatherer **mine entity is dropped** on restore).

### Rendering (`native/src/renderer.rs`, `shader.wgsl`)

- wgpu GLES (desktop) / WebGPU|GL (wasm) offscreen target.
- Terrain as 400 colored quads with slope shading.
- Units as procedural pyramids; selection as a larger quad.
- CPU `render_to_bytes` path used by Flutter.
- `Mesh::from_gltf` exists and has a unit test; the live renderer never calls it.
- `line_pipeline` is dead code.
- Fragment shader ignores `render_type` (rings/waypoints are not rings).
- View matrix is identity; `camera_pos` is unused.
- No depth attachment.

### Flutter (`app/lib/main.dart`)

- Studio chrome: left (maps/assets/logs), canvas, right inspector, toolbar, status bar.
- Tools: select, spawn player/enemy/mine, paint/erase walls, raise/lower elevation.
- Marquee overlay + `selectArea` bridge call.
- Play/pause tick gate (`_isPlaying`).
- Scenario dropdown: Siege of Iron Pass, Skirmish, Mining Camp.
- Gold, checksum, selected count on the status bar.
- Victory/Defeat banner (sim keeps ticking).
- `MODE` compile-time constant is **never read**.
- `_useZeroCopy` is forced false after init.
- World mapping assumes a 45° perspective frustum ~11×8 units, not the renderer’s ortho `[-1,1]`.

### Bridge / CLI

- FRB API covers spawn, select, move, paint, scenarios, checksum, snapshot, bytes, GL texture id.
- `./rts` can setup/check/test/gen/dev/package.
- `dev` passes `--dart-define=MODE=...`; `package` does not.
- Snapshot APIs are generated in Dart and unused by the Studio UI.

### Tests (verified 2026-09-08)

- `cargo test --lib`: 7 passed (flow field, group move, snapshot, lockstep checksum, siege status, glTF parse).
- `flutter test test/app_e2e_test.dart`: 1 passed (finds `QUICK-RTS STUDIO`).
- No tests for combat damage, harvesting, pixel↔world mapping, camera, or game-mode chrome.

---

## Missing or incomplete (POC-blocking first)

### Blockers

1. **Pixel ↔ world contract is wrong.** Flutter `_pixelToWorldX/Y` scales NDC by ~5.52; renderer ortho is `[-1,1]`. Clicking a unit on the left of the canvas sends ~(-5.5, y). Selection radius is 0.15. Most visible units cannot be selected or ordered.
2. **Camera is a lie.** Dart pan updates `_camX/_camY` and `handle_input("camera_move")` mutates `camera_pos`, but `Renderer::render` uses `Mat4::IDENTITY`.
3. **No enemy agency.** Alliance-1 units only fight if something walks into range. They never acquire or chase. A playtest of Iron Pass is “walk into red pyramids.”
4. **No unit kinds.** Commander, workers, infantry, “guard towers” are the same spawn with the same HP/damage/speed/mesh. Scenario flavor is comments only.
5. **`MODE=game` does nothing.** Packaging a “game” still ships the full editor. `rts package` never passes the dart-define anyway.
6. **Scenes do not persist units.** `save_map` / `.rtsmap` is walkability + elevation. Reloading a “battle” loses every entity.
7. **Win/lose is half-wired.** Banner shows; tick continues; empty map after Clear Units is immediately Defeat (`player_count == 0`).

### Major gaps (in POC, not blockers for first click)

8. Snapshot restore drops `Gatherer.target_mine`.
9. “Load Data” requires exactly 400 characters; current save format is grid + newline + 400 floats.
10. World HP bars missing; inspector-only combat feedback.
11. Shader `render_type` unused; selection rings are squares.
12. No depth buffer; pyramids draw in entity order.
13. Zero-copy path: hardcoded off, and `updateTexture` returns null while Dart requires `true`.
14. Asset library never binds to units or the GPU.
15. Publish Game copies a map string into a hardcoded Linux bundle path and shows a success dialog regardless.
16. Harvest still uses A* while army move uses flow fields.
17. Elevation is visual only; pathfinding is 2D walkability.
18. Entire UI in one StatefulWidget; web uses `dart:io` (`File`, `Directory`).
19. No git repository in this workspace.

### Roadmap items correctly deferred

- Flow fields: implemented in Rust (GEMINI marks this done). Keep.
- glTF live rendering: loader exists; **do not** block POC on swapping pyramids for models.
- Marquee selection: Flutter overlay + `select_area` exist; blocked in practice by the coordinate bug.
- Rollback/lockstep networking: checksum + snapshot are the right primitives; **out of POC**.

---

## Recommended sequence

1. Fix the world-space / camera contract until click-select and right-click-move work on what you see.
2. Add unit kinds + idle-enemy aggro so a playtest produces a fight.
3. Persist scenes (map + units + gold) and pause on victory/defeat.
4. Honor `MODE=game` and pass it through `rts package`.
5. World HP bars + depth buffer + ring shader (presentation, still in POC).
6. Tests for combat, harvest, mapping, game chrome. Then stop.

See `docs/plans/2026-09-08-poc-completion.md` for task-level implementation.
