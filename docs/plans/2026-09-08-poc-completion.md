# Quick-RTS POC Completion Implementation Plan

> **For Claude:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Make a Linux-desktop single-player skirmish playable end-to-end: click what you see, move, fight, harvest, win/lose, save a scene, and ship a `MODE=game` shell.

**Architecture:** Keep simulation and rendering in Rust (`native/src`). Keep HUD/editor in Flutter (`app/lib`). Introduce one shared world-space contract: orthographic `[-1,1]×[-1,1]` map, camera as a 2D pan offset applied in both the wgpu view matrix and Dart hit-testing. Add a `UnitKind` component instead of spawning identical pyramids. Do not add networking, glTF in the live pass, buildings, fog, audio, or web/mobile packaging.

**Tech Stack:** Rust (hecs, glam, wgpu, pathfinding, flutter_rust_bridge 2.12), Flutter/Dart, Go `./rts` CLI.

**POC bar:** `docs/plans/2026-09-08-poc-evaluation.md`. Out of scope is listed there.

**Repo note:** This workspace currently has no `.git`. Task commit steps assume `git init` has been run; if not, skip commits and keep going.

---

### Task 1: World-space mapping tests (blocker)

**Files:**
- Create: `native/src/coords.rs`
- Modify: `native/src/lib.rs`
- Modify: `native/src/game.rs` (re-export `world_to_grid` helpers if needed)
- Test: `native/src/coords.rs` (`#[cfg(test)]`)

**Step 1: Write the failing tests**

```rust
// native/src/coords.rs
pub const MAP_WORLD_MIN: f32 = -1.0;
pub const MAP_WORLD_MAX: f32 = 1.0;

pub fn pixel_to_world(px: f32, py: f32, width: f32, height: f32, cam_x: f32, cam_y: f32) -> (f32, f32) {
    let ndc_x = (px / width) * 2.0 - 1.0;
    let ndc_y = 1.0 - (py / height) * 2.0;
    (cam_x + ndc_x, cam_y + ndc_y)
}

pub fn world_to_pixel(wx: f32, wy: f32, width: f32, height: f32, cam_x: f32, cam_y: f32) -> (f32, f32) {
    let ndc_x = wx - cam_x;
    let ndc_y = wy - cam_y;
    let px = (ndc_x + 1.0) * 0.5 * width;
    let py = (1.0 - ndc_y) * 0.5 * height;
    (px, py)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canvas_center_maps_to_camera() {
        let (x, y) = pixel_to_world(384.0, 288.0, 768.0, 576.0, 0.0, 0.0);
        assert!((x).abs() < 1e-4);
        assert!((y).abs() < 1e-4);
    }

    #[test]
    fn canvas_left_maps_to_world_minus_one() {
        let (x, _) = pixel_to_world(0.0, 288.0, 768.0, 576.0, 0.0, 0.0);
        assert!((x + 1.0).abs() < 1e-4);
    }

    #[test]
    fn round_trip_pixel_world() {
        let (wx, wy) = pixel_to_world(120.0, 80.0, 768.0, 576.0, 0.2, -0.1);
        let (px, py) = world_to_pixel(wx, wy, 768.0, 576.0, 0.2, -0.1);
        assert!((px - 120.0).abs() < 1e-3);
        assert!((py - 80.0).abs() < 1e-3);
    }
}
```

Also add a test that the **current Dart formula is not the contract** so we do not regress:

```rust
#[test]
fn rejects_perspective_frustum_scale() {
    // Old Flutter code used ndc * (11.0457/2). That must not be our contract.
    let (x, _) = pixel_to_world(0.0, 288.0, 768.0, 576.0, 0.0, 0.0);
    assert!((x + 1.0).abs() < 0.01);
    assert!(x.abs() < 2.0);
}
```

**Step 2: Run test to verify it fails**

Run: `cd native && cargo test --lib coords::tests --offline`

Expected: FAIL compiling (`mod coords` not in `lib.rs`) until the file is wired; then tests should pass because the functions are in the same file. If you split declaration vs tests, fail first.

Add to `native/src/lib.rs`:

```rust
pub mod coords;
```

**Step 3: Wire `GameState` grid helpers to the same constants**

In `game.rs`, `world_to_grid` / `grid_to_world` already assume `[-1,1]`. Do not change the mapping; add a comment pointing at `coords.rs`.

**Step 4: Run tests**

Run: `cd native && cargo test --lib coords:: --offline`

Expected: PASS

**Step 5: Commit**

```bash
git add native/src/coords.rs native/src/lib.rs
git commit -m "test: lock orthographic pixel-to-world contract"
```

---

### Task 2: Apply the contract in Flutter and the renderer

**Files:**
- Modify: `app/lib/main.dart` (`_pixelToWorldX`, `_pixelToWorldY`, add inverse if needed)
- Modify: `native/src/renderer.rs` (`render`, view matrix)
- Test: `native/src/game.rs` (camera pan changes checksum only after renderer uses it — keep a unit test that `move_camera` mutates `camera_pos`)

**Step 1: Write a Rust test that camera pan is stored**

```rust
#[test]
fn move_camera_updates_camera_pos() {
    let mut game = GameState::new();
    game.move_camera(0.25, -0.1);
    assert!((game.camera_pos.x - 0.25).abs() < 1e-5);
    assert!((game.camera_pos.y + 0.1).abs() < 1e-5);
}
```

**Step 2: Run it**

Run: `cd native && cargo test --lib game::tests::move_camera_updates_camera_pos --offline`

Expected: PASS (already implemented). This is the lock.

**Step 3: Renderer uses camera**

In `Renderer::render`, replace:

```rust
let view = Mat4::IDENTITY;
let proj = Mat4::orthographic_rh(-1.0, 1.0, -1.0, 1.0, -10.0, 10.0);
```

with:

```rust
let view = Mat4::from_translation(Vec3::new(-game.camera_pos.x, -game.camera_pos.y, 0.0));
let proj = Mat4::orthographic_rh(-1.0, 1.0, -1.0, 1.0, -10.0, 10.0);
```

**Step 4: Flutter hit-testing matches ortho**

Replace `_pixelToWorldX` / `_pixelToWorldY` in `app/lib/main.dart`:

```dart
double _pixelToWorldX(double dx) {
  final ndcX = (dx / _width) * 2 - 1;
  return _camX + ndcX;
}

double _pixelToWorldY(double dy) {
  final ndcY = 1 - (dy / _height) * 2;
  return _camY + ndcY;
}
```

Delete the 11.0457 / 8.28427 comments.

**Step 5: Widget test for mapping**

In `app/test/app_e2e_test.dart`, extract the mapping into a tiny Dart function (do not keep it private-only). Prefer moving helpers to `app/lib/src/coords.dart`:

```dart
class WorldCoords {
  static Offset pixelToWorld(Offset pixel, Size canvas, Offset camera) {
    final ndcX = (pixel.dx / canvas.width) * 2 - 1;
    final ndcY = 1 - (pixel.dy / canvas.height) * 2;
    return Offset(camera.dx + ndcX, camera.dy + ndcY);
  }
}
```

Test:

```dart
test('pixel center maps to camera origin', () {
  final w = WorldCoords.pixelToWorld(const Offset(384, 288), const Size(768, 576), Offset.zero);
  expect(w.dx.abs(), lessThan(0.001));
  expect(w.dy.abs(), lessThan(0.001));
});
```

Run: `cd app && flutter test test/app_e2e_test.dart`

Expected: PASS, and the old frustum test would fail if someone restores 11.0457.

**Step 6: Commit**

```bash
git add app/lib/src/coords.dart app/lib/main.dart app/test/app_e2e_test.dart native/src/renderer.rs native/src/game.rs
git commit -m "fix: align Flutter picking and wgpu camera to ortho [-1,1]"
```

**Manual check:** `./rts dev linux` → Siege of Iron Pass → click a green pyramid on the left of the canvas → inspector shows a selection. Right-click the pass at center → selected units path dots appear toward the click.

---

### Task 3: Unit kinds

**Files:**
- Modify: `native/src/game.rs`
- Modify: `native/src/api.rs` (`UnitBridge`, `spawn_unit_aligned`, `load_scenario`)
- Modify: `app/lib/main.dart` (spawn tools, inspector)
- Test: `native/src/game.rs`

**Kinds (POC only):**

| Kind | Alliance default | HP | Damage | Range | Speed | Role |
|---|---|---|---|---|---|---|
| `Commander` | 0 | 160 | 14 | 0.40 | 1.8 | Player hero |
| `Worker` | 0 | 60 | 4 | 0.20 | 2.2 | Harvest + weak melee |
| `Infantry` | 0/1 | 100 | 10 | 0.35 | 2.0 | Standard |
| `Tower` | 1 | 220 | 12 | 0.55 | 0.0 | Stationary |
| `Mine` | 2 | n/a | 0 | 0 | 0 | `ResourceNode` |

**Step 1: Failing test**

```rust
#[test]
fn spawn_kind_assigns_distinct_stats() {
    let mut game = GameState::new();
    game.clear_units();
    let worker = game.spawn_kind(UnitKind::Worker, -0.5, -0.5, 0);
    let tower = game.spawn_kind(UnitKind::Tower, 0.4, 0.4, 1);
    let w = game.world.get::<&CombatStats>(worker).unwrap();
    let t = game.world.get::<&CombatStats>(tower).unwrap();
    assert_eq!(w.max_hp, 60.0);
    assert_eq!(t.max_hp, 220.0);
    assert_eq!(game.world.get::<&Unit>(tower).unwrap().speed, 0.0);
}
```

**Step 2: Run to fail**

Run: `cd native && cargo test --lib game::tests::spawn_kind_assigns_distinct_stats --offline`

Expected: FAIL (`UnitKind` / `spawn_kind` missing)

**Step 3: Minimal implementation**

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitKind { Commander, Worker, Infantry, Tower, Mine }

pub fn spawn_kind(&mut self, kind: UnitKind, x: f32, y: f32, alliance: u8) -> hecs::Entity { /* stats table above */ }
```

Keep `spawn_unit(x,y,alliance)` as a wrapper: alliance 0 → Infantry, 1 → Infantry, 2 → Mine, so existing tests keep working.

Update `load_scenario("Siege of Iron Pass")` and `GameState::new()`:

- 1 Commander at (-0.8, -0.8)
- 3 Workers at (-0.7, -0.7)
- 4 Infantry at (-0.6, -0.7)
- 2 Towers at (0.2, 0.2) and (0.4, 0.4)
- 5 Infantry garrison at (0.7, 0.7)
- 2 Mines

Expose `kind` on `UnitBridge` as `u8` (0..4). Flutter spawn tools: player button spawns Infantry (shift/worker later is YAGNI — add a worker spawn tool next to it).

**Step 4: Tests pass**

Run: `cd native && cargo test --lib --offline`

Expected: 8+ passed, including old siege test (update its spawn calls if it still uses `spawn_unit` only — counts still work).

**Step 5: Commit**

```bash
git commit -am "feat: distinct unit kinds for commander, worker, infantry, tower, mine"
```

---

### Task 4: Enemy aggro AI

**Files:**
- Modify: `native/src/game.rs` (`tick`)
- Test: `native/src/game.rs`

**Behavior (POC):** Each tick, for alliance 1 combatants with `speed > 0` and no `FlowTarget`/`Path`: if a player unit is within aggro radius 0.7, set a `FlowTarget` toward that player. Towers (`speed == 0`) never move; they still auto-attack in range.

**Step 1: Failing test**

```rust
#[test]
fn idle_enemy_chases_player_in_aggro() {
    let mut game = GameState::new();
    game.clear_units();
    game.spawn_kind(UnitKind::Infantry, -0.2, 0.0, 0);
    let enemy = game.spawn_kind(UnitKind::Infantry, 0.2, 0.0, 1);
    let start = game.world.get::<&Unit>(enemy).unwrap().position;
    for _ in 0..45 {
        game.tick();
    }
    let end = game.world.get::<&Unit>(enemy).unwrap().position;
    assert!(end.x < start.x - 0.02, "enemy should walk toward player");
}

#[test]
fn tower_does_not_chase() {
    let mut game = GameState::new();
    game.clear_units();
    game.spawn_kind(UnitKind::Infantry, -0.1, 0.0, 0);
    let tower = game.spawn_kind(UnitKind::Tower, 0.2, 0.0, 1);
    let start = game.world.get::<&Unit>(tower).unwrap().position;
    for _ in 0..30 { game.tick(); }
    let end = game.world.get::<&Unit>(tower).unwrap().position;
    assert!((end - start).length() < 0.001);
}
```

**Step 2: Run to fail**

Expected: chase test FAIL (enemy stays put)

**Step 3: Implement aggro after movement, before combat**

Do not order enemies that already have `FlowTarget`. Do not give player units free AI.

**Step 4: Combat test**

```rust
#[test]
fn melee_kills_in_range() {
    let mut game = GameState::new();
    game.clear_units();
    game.spawn_kind(UnitKind::Infantry, 0.0, 0.0, 0);
    game.spawn_kind(UnitKind::Worker, 0.05, 0.0, 1);
    for _ in 0..300 { game.tick(); }
    let enemies = game.world.query::<&CombatStats>().iter().filter(|(_, s)| s.alliance == 1).count();
    assert_eq!(enemies, 0);
    assert_eq!(game.check_game_status(), GameStatus::Victory);
}
```

**Step 5: Commit**

```bash
git commit -am "feat: enemy aggro chase and combat kill test"
```

---

### Task 5: Harvest test + worker gather default

**Files:**
- Modify: `native/src/game.rs`
- Test: `native/src/game.rs`

**Step 1: Failing test**

```rust
#[test]
fn worker_harvests_gold_from_mine() {
    let mut game = GameState::new();
    game.clear_units();
    game.player_gold = 0;
    let worker = game.spawn_kind(UnitKind::Worker, -0.2, 0.0, 0);
    game.spawn_kind(UnitKind::Mine, 0.0, 0.0, 2);
    game.world.insert_one(worker, Selected).unwrap();
    game.move_selected(0.0, 0.0);
    for _ in 0..180 { game.tick(); } // 3 seconds
    assert!(game.player_gold >= 10);
}
```

**Step 2: Run to fail if gatherer path/range is broken; fix range so a worker standing on a mine harvests.**

**Step 3: Commit**

```bash
git commit -am "test: worker harvests gold from a mine"
```

---

### Task 6: Scene persistence (map + units + gold)

**Files:**
- Modify: `native/src/game.rs` (`save_map`/`load_map` OR new `save_scene`/`load_scene`)
- Modify: `native/src/api.rs`
- Modify: `app/lib/main.dart` (`_saveMapPackage`, `_loadMapPackage`, Load Data)
- Test: `native/src/game.rs`

**Decision:** Do not overload the 400-char grid string. Add `save_scene() -> String` (JSON) and `load_scene(data) -> bool`. Keep `save_map` for grid+elevation so old `.rtsmap` files still load as terrain-only.

JSON shape:

```json
{
  "version": 1,
  "gold": 300,
  "grid": "...400 chars...",
  "elevation": [0.0, ...],
  "units": [
    {"kind": "Infantry", "x": -0.6, "y": -0.7, "alliance": 0, "hp": 100}
  ]
}
```

**Step 1: Failing test**

```rust
#[test]
fn save_load_scene_round_trip_units_and_gold() {
    let mut game = GameState::new();
    game.clear_units();
    game.player_gold = 777;
    game.spawn_kind(UnitKind::Commander, -0.3, 0.1, 0);
    let json = game.save_scene();
    game.player_gold = 1;
    game.clear_units();
    assert!(game.load_scene(&json));
    assert_eq!(game.player_gold, 777);
    assert_eq!(game.world.query::<&Unit>().iter().count(), 1);
}
```

**Step 2: Implement with `serde_json` (add to `native/Cargo.toml`).**

On load, `clear_units` then respawn from the array. Do not try to preserve hecs entity ids.

**Step 3: Flutter**

- Save package writes `save_scene()` to `maps/$name.rtsmap` (or `.rtsscene` — prefer `.rtsscene` and keep loading both).
- Load tries scene JSON first, then legacy grid format.
- Fix Load Data: if text contains `{`, call `load_scene`; if two lines, `load_map`; if 400 chars, legacy grid.

**Step 4: Snapshot gatherer**

Store mine as world position in snapshot/scene, not entity id. On restore, rebind nearest `ResourceNode` within 0.15.

**Step 5: Commit**

```bash
git commit -am "feat: scene JSON persists units, gold, and terrain"
```

---

### Task 7: Win/lose pause and empty-map status

**Files:**
- Modify: `native/src/game.rs` (`check_game_status`)
- Modify: `app/lib/main.dart` (`_tick`)
- Test: `native/src/game.rs`

**Step 1: Tests**

```rust
#[test]
fn empty_map_is_playing_not_defeat() {
    let mut game = GameState::new();
    game.clear_units();
    assert_eq!(game.check_game_status(), GameStatus::Playing);
}

#[test]
fn defeat_requires_had_player_units() {
    // After last player combatant dies while an enemy remains -> Defeat
}
```

Rule: **Defeat** only if `enemy_count > 0 && player_count == 0`. **Victory** only if `player_count > 0 && enemy_count == 0`. Otherwise **Playing**. Neutral-only maps stay Playing.

**Step 2: Flutter**

When `_gameStatus` becomes VICTORY or DEFEAT, set `_isPlaying = false`. Do not auto-restart.

**Step 3: Commit**

```bash
git commit -am "fix: pause on victory/defeat; empty map is not a loss"
```

---

### Task 8: Game vs editor shell

**Files:**
- Modify: `app/lib/main.dart` (read `mode`)
- Modify: `tools/rts-cli/main.go` (`pkg`)
- Test: `app/test/app_e2e_test.dart`

**Game mode (`MODE=game`):**

- Hide left panel, right inspector, tool palette, publish, asset library.
- Keep canvas, gold HUD, selected count, victory banner, play/pause optional (auto-start `_isPlaying = true`).
- Load Siege of Iron Pass (or last packaged scene) on boot.
- Right-click move + box select still work.

**Step 1: Flutter test with `--dart-define=MODE=game` is awkward in `flutter test`. Instead:**

```dart
testWidgets('game chrome hides studio title tools when isEditor is false', ...);
```

Refactor `RtsStudioView({this.isEditor = true})` and `MyApp` picks `mode != 'game'`.

**Step 2: CLI**

In `pkg()`:

```go
run("flutter", "build", "linux", "--release", "--dart-define=MODE="+mode)
```

Same for web if you touch it (web is out of POC; skip).

**Step 3: Manual**

`./rts dev linux game` → no “QUICK-RTS STUDIO” header, sim running, gold visible.

**Step 4: Commit**

```bash
git commit -am "feat: MODE=game hides editor chrome and auto-starts playtest"
```

---

### Task 9: Presentation — HP bars, depth, selection rings

**Files:**
- Modify: `native/src/shader.wgsl`
- Modify: `native/src/renderer.rs`
- Test: visual / screenshot optional; shader compile is the bar (`cargo test --lib`)

**In POC:**

1. Add a depth attachment (`Depth32Float`) to the offscreen pass. Enable depth test/write on the solid pipeline; disable depth write on rings/waypoints.
2. In `fs_main`, if `unit.render_type > 0.5`, discard fragments outside a ring (`length(uv-0.5) > 0.5 || length(uv-0.5) < 0.35`).
3. Draw a thin HP quad above each combat unit (green/red by alliance, width = hp/max_hp).

Do **not** implement zero-copy. Leave `_useZeroCopy = false`. Optionally fix `updateTexture` to return `true` but do not flip the default.

**Commit:**

```bash
git commit -am "feat: depth buffer, ring selection, world HP bars"
```

---

### Task 10: Closeout tests and demo script

**Files:**
- Modify: `app/test/app_e2e_test.dart`
- Modify: `tools/rts-cli/main.go` only if test list needs another file
- Create: `docs/plans/poc-demo-script.md`

**Flutter tests (mocked API is fine for chrome; mapping tests are pure Dart):**

- Title present in editor, absent when `isEditor: false`.
- Gold label visible in both.
- `WorldCoords` center/corners.

**Rust:** `cargo test --lib --offline` must include mapping, kinds, aggro, harvest, scene round-trip, empty-map, combat.

**Demo script (human, 3 minutes):**

1. `./rts dev linux`
2. Click a green unit on the left. Inspector shows Commander/Worker/Infantry.
3. Box-select the squad. Right-click the pass. Units walk.
4. Start Playtest. Red units aggro. HP bars drop. Gold rises if workers are sent to a mine.
5. Save scene `poc_demo`. Reload after Clear Units.
6. `./rts dev linux game` — no editor chrome, match plays.

**Commit:**

```bash
git commit -am "test: POC closeout coverage and demo script"
```

---

## Slice order and dependencies

```
Task 1 coords tests
    -> Task 2 Flutter + camera (blocker)
        -> Task 3 unit kinds
            -> Task 4 aggro
            -> Task 5 harvest
        -> Task 6 scene save
        -> Task 7 win/lose
            -> Task 8 game mode
        -> Task 9 presentation
            -> Task 10 closeout
```

Tasks 4 and 5 can proceed in parallel after Task 3. Task 6 is independent of AI after kinds exist.

## Stop conditions (YAGNI)

Do not start: networking, glTF in `Renderer::render`, fog, production buildings, sound, Android/iOS layout, wasm `dart:io` shims, GPU zero-copy, flow-field rewrite, splitting `main.dart` except as needed to test `isEditor`.

## Verification commands

```bash
cd native && cargo test --lib --offline
cd app && flutter test test/app_e2e_test.dart
./rts check
./rts dev linux
./rts dev linux game
```
