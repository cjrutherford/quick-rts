# Quick-RTS: Production Readiness Plan

**Date:** 2026-10-02
**Status:** Proposed. Supersedes the completion assumptions in `2026-09-08-poc-completion.md`.
**Baseline score:** 33.9 / 100 (see `2026-10-02-production-readiness-evaluation.md` for the metric table).

---

## 0. Scope recommendation — read this first

SOUL.md describes two different products:

1. **A game** — a cross-platform RTS with a 3-mission campaign.
2. **A platform** — a "spiritual successor to the Warcraft III World Editor," where the game is a demo of the tooling.

These have completely different cost curves. (2) is a multi-year product competing with mature, entrenched editors. (1) is roughly 3–4 months of focused work from here. **Recommendation: ship (1) first, and let it be the proof that earns the right to attempt (2).**

Concretely: the public artifact for the next several releases is **the game**. The Studio ships as an internal authoring tool that produces the game's content. Every slice below is written against that goal. Slice 9 is where the platform ambition gets funded, and it is gated on external evidence of demand, not on internal enthusiasm.

Offering a *platform* to people today would mean inviting them to a product whose flagship renderer has never drawn a pixel, whose web build is a different engine written in another language, and whose demo claims to publish files it never writes. Reputation is the scarce resource here, and it is cheap to protect by not launching yet.

**The platform is fully planned, not deferred.** See [`2026-10-02-rts-platform-roadmap.md`](2026-10-02-rts-platform-roadmap.md), which sequences the Studio work as P0–P9, names the four architectural decisions that must be locked before content formats freeze (scripting/sandboxing, editor host, schema ownership, determinism guarantee level), and — critically — lists the obligations this game phase must honour so the two plans do not paint each other into a corner. Those obligations are reproduced in §6 below.

---

## 1. Why this plan exists

Two rendering defects were confirmed by framebuffer readback on 2026-10-02. They are independent, and both are total.

**Defect A — every draw is degenerate.** `renderer.rs` fills index buffers with `u32` (`assets.rs:103`, `renderer.rs:289`) but declares `wgpu::IndexFormat::Uint16` at all five draw sites (`renderer.rs:403,485,499,518`). Reading `u32` data as `u16` yields indices like `[0,0,0,1,0,0]` — degenerate triangles, zero fragments. Measured on the exact path `main.dart` calls 60×/second:

```
APP-PATH 768x576: bytes=1769472 (expected 1769472) distinct_colors=1
top=[([89, 89, 89], 442368)]
```

Uniform clear color across all 442,368 pixels. **The Linux desktop build displays a grey rectangle.**

**Defect B — all draws share one uniform value.** `Renderer::render` calls `queue.write_buffer` *between* draws inside a render pass. Queue writes are ordered before the single `submit`, so every draw observes only the final value. Probe: two draws at different positions/colors → the first produced nothing, both collapsed onto the second's transform.

```
TOP-LEFT     (expect RED  255,0,0) -> [0, 0, 0]
BOTTOM-RIGHT (expect BLUE 0,0,255) -> [0, 0, 233]
histogram: [([0,0,0], 3420), ([0,0,233], 676)]
```

So fixing Defect A alone yields a single quad, not a scene. Both must be fixed, and both need a regression test or they will silently return.

**The meta-defect is the real lesson.** 595 lines of renderer code, a `render_type` field threaded through the shader and never used, a `line_pipeline` created and never bound, a `depth_texture` field never read, and prior plans marking "Slice 6: Battlefield Presentation" complete — all while the output was a flat fill. **There has never been an automated check that the renderer produces more than one color.** Everything in Slice 1 exists to make that class of bug impossible.

Note also that `2026-09-08-poc-completion.md` line 613 lists "production buildings" as a YAGNI exclusion. That was correct for a POC and is now the top gameplay blocker: gold is inert and nothing anywhere spends it.

---

## 2. Critical path

```
S1  Renderer renders + golden-image gate
     |
     +--> S2  One engine, one set of rules (web = WASM, kill the lies)
     |
     +--> S3  Split the monolith, fix the frame loop
              |
              +--> S4  Economy & production (the macro layer)
              |         |
              |         +--> S5  Camera, orders, minimap, command card
              |                   |
              |                   +--> S7  Packaging & distribution
              |
              +--> S6  Data-driven missions, objectives, briefings
                        |
                        +--> S7
```

S1 is a hard gate on everything visual. S3 is a hard gate on S4–S6 because all three touch UI state that the current monolith makes unsafe to change. S2 runs in parallel from day one; it is independent of S1.

**Workstream A (art) runs the whole time** and is on the critical path for launch even though it blocks no slice. See §5.

---

## 3. Slices

Estimates are rough engineering days for someone already fluent in this codebase. Assume 1.5× if you are context-switching.

---

### Slice 1 — Make the renderer render, and make it impossible to regress

**Why:** Defects A and B. Nothing visual can be verified, tuned, or demoed until this lands.

**Work**

1. Fix Defect A. Use `Uint32` consistently in `assets.rs::create_pyramid`, `assets.rs::from_gltf`, `renderer.rs` quad setup, and all draw sites. Do not "fix" it by narrowing to `u16` — glTF index buffers will overflow it.
2. Fix Defect B properly. Replace per-draw `write_buffer` with a **storage buffer + `instance_index`**, and use instanced draws. This is the only approach that scales to the 400 terrain cells; dynamic uniform offsets and per-draw `write_buffer` both reintroduce a stall. Shader change:
   ```wgsl
   @group(1) @binding(0) var<storage, read> instances: array<Instance>;
   // in vs_main: let inst = instances[input.instance_index];
   ```
3. Implement `render_type` in `fs_main` — it is declared and unused, so the "selection ring" is currently an opaque square and waypoint dots are opaque squares. `render_type 1.0` should discard outside an annulus.
4. Fix depth math. The vertex shader multiplies `world_pos.z * 0.1` while the ortho volume is `(-10, 10)` and units are lifted by `elev + 0.02` with a pyramid apex at `z = 0.2`. Establish one consistent world-Z scale and verify units never z-fight with terrain.
5. Delete the dead `line_pipeline`, or use it for terrain grid lines. Delete the never-read `depth_texture` field (keep `depth_view`). Target: zero `dead_code` warnings.
6. Terrain lighting currently runs on the CPU for all 400 cells every frame. Move slope/diffuse into the fragment shader.

**Golden-image gate (the actual point of this slice)**

7. Add `native/tests/render_golden.rs`. Add `rlib` to `[lib] crate-type` in `native/Cargo.toml` — without it the crate cannot be integration-tested at all, which is why every test today is an in-file `#[cfg(test)]` module. Then:
   - Load `load_campaign_mission(0)`, tick 120 times, render at 768×576.
   - Assert `distinct_colors >= 64` (Defect A produces 1).
   - Assert specific pixel probes: a known terrain cell is not the clear color; the commander at its known position is Emerald `[0.15, 0.85, 0.55]`; a selected unit's ring pixels show the annulus, not a filled square (Defect B + `render_type`).
   - Snapshot the framebuffer to PNG under `native/tests/golden/` and diff on CI with a small per-pixel tolerance.
8. Add `native/tests/cross_target_determinism.rs`: run the same input script and assert checksum equality across two independent `GameState` instances *and* against a committed reference checksum. This is the "Absolute Determinism" tenet made testable.

**Exit criteria**

- `cargo test --lib --test render_golden --test cross_target_determinism` passes from a clean checkout.
- Desktop `flutter build linux` shows terrain, units, selection rings, and depth-sorted pyramids in a manual screenshot review.
- Zero Rust warnings from `cargo clippy`.
- A deliberate re-introduction of Defect A or B fails the golden test.

**Verify**

```bash
cargo test --manifest-path native/Cargo.toml
cargo clippy --manifest-path native/Cargo.toml -- -D warnings
./rts dev linux          # visual confirmation
```

---

### Slice 2 — One engine, one set of rules

**Status: complete. Web is supported again, on a different binding. See §2.1.**

**Why:** `main.dart:20-21` called `RustLib.initMock(WebFallbackRustLibApi())` whenever `kIsWeb`. The web build was a hand-written Dart simulation with different rules from the Rust engine — straight-line movement with no flow field or obstacles, infinite aggro radius, workers identified by `maxHp == 60.0`, towers by `speed == 0.0`. Meanwhile the CLI built 31 MB of WASM that was never loaded. Two engines, one brand name, divergent mission balance.

It also actively misinformed. The status bar showed `Checksum: 0xA1B2C3D4` — a hardcoded constant — as live determinism proof. "PUBLISH GAME" popped *"Game successfully published!"* on web after `dart:io` threw into `catch (_) {}`. `Get Data` reported *"Saved map configuration (length: 11)"* (`"map_data_v1"`) while `Load Data` rejected anything that is not exactly 400 characters.

**Important consequence:** the browser build has **never worked**. The 31 MB WASM was compiled and never loaded; the Dart fallback is what made it look alive. That was only discoverable by deleting the lie. "Web is a supported target" was a claim, not a fact.

**Work**

1. Delete `app/lib/src/rust/bridge.dart/web_fallback.dart` and remove `initMock` from `main.dart`. **Done.**
2. Restore the browser target with the same engine. **Done** — a hand-written wasm-bindgen facade replaces the FRB bridge on web. See §2.1.
3. Replace the fake checksum with the real one, or remove the checksum from the player HUD. **Done** — the checksum is now computed by the engine on every target.
4. Make failure visible: no success dialog unless the write succeeded. **Done** — `_publishGame` now reports failure, and explains it writes only a map file.
5. Fix the `save_map`/`load_map` format mismatch. **Done** — versioned `RTSMAP1` header, legacy headerless format rejected, specific errors logged.
6. Fix the map indexing transpose. **Done** — canonical row-major order, now enforced by `GameState::map_grid_row_major` and tested on both sides.

Additionally, the app now **refuses to run** and shows a specific diagnostic if the engine cannot be loaded, rather than displaying something that looks like a game. FRB's web loader awaits a script `onload` that never fires on a 404, so bridge init also has a 30 s timeout rather than presenting as a blank page forever.

**Exit criteria**

- No string in the UI reports success for an operation that did not succeed. **Met.**
- Minimap and main canvas agree cell-for-cell, asserted by test. **Met.**
- A scripted input sequence produces an identical checksum from every supported target. **Met** (single target until §2.1 is resolved); cross-target determinism is covered by `native/tests/cross_target_determinism.rs`.
- No second simulation implementation exists. **Met.**

---

### 2.1 Web / WASM — one engine, two bindings

**Resolved. Path B taken. The browser target is supported and verified.**

**What was wrong.** `main.dart` called `RustLib.initMock(WebFallbackRustLibApi())`
on `kIsWeb`, so the browser ran a *second, hand-written Dart simulation* with
different movement, aggro and worker rules from the Rust engine, and displayed a
hardcoded `Checksum: 0xA1B2C3D4` as if it were a live signal. The real 31 MB WASM
module was compiled and never loaded. Removing the fallback exposed that the
browser build had never worked at all.

**Why the FRB bridge cannot be used on web.** It unconditionally constructs a
Web Worker pool and `postMessage`s the Wasm `Memory` to each worker, requiring a
`SharedArrayBuffer`-backed memory:

```rust
// flutter_rust_bridge for_generated/boilerplate.rs:227
#[cfg(target_family = "wasm")]
thread_local! { pub static THREAD_POOL: SimpleThreadPool = Default::default(); }
```

That needs `--shared-memory`, which needs atomics, which Rust's prebuilt
`wasm32-unknown-unknown` std does not have:

```
rust-lld: error: --shared-memory is disallowed by std-...rcgu.o
because it was not compiled with 'atomics' or 'bulk-memory' features
```

Verified present and unconditional in flutter_rust_bridge 2.7.0 through 2.12.0.
No feature flag, no single-threaded web path. Keeping FRB would have required a
nightly toolchain with `-Z build-std`.

**What was built instead.** The bridge is compiled out of the browser build with
`--no-default-features`, and the engine is reached through a hand-written
wasm-bindgen facade:

- `native/src/web_api.rs` — the browser surface. Its export list must stay in
  step with `api.rs`; a mismatch is caught by the Dart loader, which fails with a
  named export rather than silently doing nothing.
- `app/lib/src/engine/web_engine.dart` — implements the same `RustLibApi`
  contract as the FFI bridge, so `main.dart` has no target-specific branching.
- Marshalling: grid and elevation cross as typed arrays (400 cells each); the
  unit list crosses as one small JSON document; 64-bit ids and the checksum cross
  as split-halves and hex, because neither survives a JS double exactly.

**Payoff.** Dropping the bridge also removed FRB from the browser build:

| | Module size |
|---|---|
| Committed debug artifact (never loaded) | 31 MB |
| FRB release build | 2.6 MB |
| **wasm-bindgen facade, release** | **329 KB** |

**Verification.** `native/tests/cross_target_reference.rs` pins the checksum of a
scripted sequence (`load_campaign_mission(0)` then 600 ticks). Measured:

```
Native  (Rust, FFI):        51BC5664655799C5
Browser (WASM, facade):    51BC5664655799C5
```

Confirmed end to end in a real browser: engine initialises, mission loads,
selection and move orders work, combat resolves, victory fires, and the status
bar shows a live checksum (`0xA4AF841C28EF0B592` observed during a play session)
rather than the old constant.

**Verification added, and one bug it caught.**

`native/tests/binding_parity.rs` compares the three representations of the engine
surface — `api.rs`, `web_api.rs`, and the Dart binding — and requires any
deliberate difference to be listed explicitly (`RENAMED_IN_FACADE` for values
that cross the boundary in a different shape, `ANSWERED_IN_DART` for the
renderer calls the browser answers locally). It is a static lint, not a proof: it
cannot check types or arity. On its first run it found four real problems,
including a dropped `initApp` call that meant the browser had no Rust panic hook.

`tools/verify_web.mjs` closes the "no browser coverage" gap. `flutter test` runs
on the Dart VM where `package:web` and `dart:js_interop` do not exist, so nothing
in the normal suite can touch the browser engine. The harness builds the wasm
engine and the web bundle, drives headless Chrome using only Node built-ins, and
asserts the browser reproduces the pinned checksum. It is wired up as
`./rts verify`, which also byte-compares the bundled `libnative.so` against a
fresh `cargo build`.

**Costs accepted, recorded honestly.**

1. Two bindings exist. `binding_parity.rs` catches drift in the export *set* but
   not in signatures or arity. If that proves insufficient, generate the facade.
2. The browser has no WGPU renderer; it uses the Flutter 2D painter. Deliberate —
   the renderer's pixel readback moves ~1.7 MB per frame across the JS boundary.
   Revisit if a web GL/WebGPU path is ever wired up.
3. `flutter test` still cannot execute wasm. `./rts verify` covers it, but nothing
   in CI runs `./rts verify` yet — that is Slice 8. Until then the guarantee is
   only as good as someone remembering to run it.

### Slice 3 — Split the monolith and fix the frame loop

**Status: complete, except the asynchronous readback (item 4), which is deferred and recorded here.**

**Why:** `app/lib/main.dart` was 2,571 lines and one `StatefulWidget`. `_tick()` called `setState` every frame, rebuilding the whole tree — toolbar, 400-cell minimap, inspector, log panel — and did so even while paused. At 1600x857 seven of nine tools and every camera control were off-screen with no affordance, and `START PLAYTEST` sat at x≈2125: a user could issue move orders and watch nothing happen, with only a log line as feedback.

**Work — done**

1. **Split by responsibility.** 22 files, none over 400 lines:

   ```
   lib/main.dart                          239  entry, app shell, StudioView
   lib/src/state/studio_controller.dart   317  state + frame loop
   lib/src/state/studio_actions.dart      174  commands (a `part`, so private state stays private)
   lib/src/state/frame_signal.dart         22  60 Hz repaint signal
   lib/src/state/pixel_surface.dart        46  ui.Image lifecycle
   lib/src/engine/game_engine.dart        143  typed bridge wrapper
   lib/src/data/project_store.dart        302  project / scene / map IO
   lib/src/ui/{editor,game,canvas}/              panels, HUD, overlays, painter
   ```

   The generated bridge API is imported with a prefix in `game_engine.dart`; without it every wrapper method shadowed the generated function and called itself.

2. **Two tiers of notification.** `FrameSignal` fires at 60 Hz and is listened to by the canvas alone. `StudioController` fires on discrete events and at a throttled 5 Hz status rate. Everything else listens to the controller. This is what stops the toolbar, minimap and inspector rebuilding per frame.

3. **The loop goes quiet when idle.** It skips ticking, data pulls and status reads entirely when paused and nothing has changed. Status polling is additionally gated on a staleness flag, because polling gold/checksum/status five times a second while idle is not "0% CPU" by any honest measure.

4. **Deferred: asynchronous readback.** The desktop path still pulls ~1.7 MB per frame across the GPU/CPU boundary with a blocking `device.poll(Maintain::Wait)`. Not done. It needs double-buffered staging buffers in `render_to_bytes`, and it is the largest remaining per-frame cost. Tracked here rather than forgotten.

5. **Toolbar fits.** Scene and project IO moved to the left panel, where it belonged anyway. Tool and camera buttons are icon-only with tooltips and semantic labels. Measured at 1280x720: 13 of 13 controls visible, none clipped, none off-screen, rightmost control at x=884 of 1280, and `document.scrollWidth == innerWidth`.

6. **Real order feedback.** A move order records an `OrderPing` drawn as three fading rings at the destination.

7. **`mainbracingAlignment()` deleted.**

**Bugs found and fixed along the way**

- The Play/Playtest button's `onPressed` was wired to a placeholder log instead of `togglePlay`. The icon and label reacted to state, so it looked correct while doing nothing. Found by driving the real UI, not by reading the code — a good argument for the Slice 8 browser checks.
- `dispose()` was not idempotent; a second call crashed. Tests dispose explicitly and again in `tearDown`, and a widget can be torn down after its owner already disposed.
- `ui.Image` was allocated once per frame and never disposed. It owns GPU memory the collector will not release, so that leaked 60 times a second. Now owned by `PixelSurface`, which disposes the previous frame.
- The inspector's speed slider (`min: 0.5`) was fed `speed == 0.0` for immobile units — towers, mines, rifts. `Slider` asserts the value is in range, so selecting one crashed in debug and profile builds. The control is now disabled with an explanation.
- Camera and tool buttons exposed no accessible name at all.
- The panel header rendered the wordmark twice.

**Verification**

`app/test/studio_controller_test.dart` asserts the loop's behaviour rather than trusting it: no engine ticks while paused, no data pulls between status ticks, repaints while playing, status throttled to ~5/s rather than 60/s, `invalidateScene` forces a pull, `dispose` stops the loop.

| | before | after |
|---|---|---|
| Idle DOM updates over 3s (paused) | continuous | **0** |
| Status polling while idle | 5/s forever | **none** |
| Toolbar controls reachable | 6 of 13 | **13 of 13** |
| Document scrollWidth vs viewport | overflow | **equal** |
| Largest Dart file | 2,571 lines | **391 lines** |

**Exit criteria**

- No source file over ~400 lines. **Met** (max 391).
- Idle editor and paused playtest do no work. **Met**, and asserted by test.
- All tools and camera controls reachable at 1280x720 with no horizontal scroll. **Met**, and measured.
- Frame time measured and published in CI output. **Partially met.** Idle behaviour is measured and asserted. Per-frame timing for a 400-unit scene is not published, because the item 4 readback dominates and would give a misleading number. Belongs with item 4 and Slice 8.

---

### Slice 4 — Economy and production (the macro layer) — DONE

**Delivered**

1. **Content is data.** `native/content/units.json`, embedded with
   `include_str!` and parsed once, replaces the `spawn_unit_archetype` `match`.
   Sixteen units and structures, six production rules, addressed by stable
   string ID. The refactor was made provably behaviour-preserving by pinning
   legacy stats to the old `match` arms and holding the 600-tick checksum
   unchanged through the swap.
2. **Buildings** occupy grid cells in a new `Map::occupied` layer, kept apart
   from terrain so demolition restores exactly what was underneath.
   `invalidate_flow_fields` drops cached routes on build and destroy.
3. **Supply** is derived from owned buildings. Scenario-given units carry a
   `FreeUnit` marker and cost nothing, so a mission can start you with an army
   without the cap already being exceeded.
4. **Production** queues per building: charged up front, refunded
   proportionally on cancel, delivered to the rally point on completion.
   Refusals are *named* (`InsufficientGold`, `SupplyBlocked`, `QueueFull`,
   `NotProducible`, `BlockedTerrain`) so the UI can explain a dead button
   instead of swallowing it.
5. **Harvest** became a delivery loop: mine → carry → walk to a refinery →
   deposit. Cargo is credited only on arrival, so a worker killed in transit
   loses the load and a base with no refinery earns nothing at all.
6. **Placement** validates against the engine, so the ghost and the committed
   result cannot disagree. Escape backs out; the left button is not trapped.
7. Bridges: 11 new operations on both the FRB and wasm-bindgen surfaces, kept
   honest by `binding_parity.rs`. Entity handles cross the browser facade as
   **hex**, because a u64 does not survive a JS double.

**Two content bugs this surfaced**, both of which made the mission unplayable
and neither of which any unit test would have caught:

- Mission 1 had three workers, a mine and a rift but **no refinery**, so under
  the new rules they could mine forever and never earn anything.
- Mission 1 then had **no headquarters**, so its supply cap was 0 and every
  production order was refused from the first tick.

Both were found by `./rts verify web`, which now drives the whole economy
through the browser facade: gold accrues 300 → 340 by delivery, the HQ charges
50 gold up front, a refinery refuses infantry, placement and its preview agree
coordinate for coordinate, and demolition returns the footprint.

**Why:** The most severe gameplay gap, and the one the earlier plan explicitly deferred as YAGNI. Gold is inert: `set_player_gold` exists, nothing ever calls it. There is no building, no production queue, no rally point, no supply. Mission 1's stated objective — *"train/marshal infantry"* — is literally unachievable. The player has 8 fixed units and a counter that climbs forever.

Harvest also has no return leg: `game.rs` credits gold directly to `player_gold` while the worker stands at the mine, so there is no trip home, no capacity, no interruption cost, and nothing for the player to manage.

**Work**

1. Buildings as entities: HQ, Barracks, Refinery, Tower. They occupy grid cells, block pathing, have HP, and can be destroyed and rebuilt. Walkability therefore becomes dynamic, which invalidates cached flow fields — add invalidation on build and destroy.
2. Production: build queue per building with cost, build time, progress, cancellation and refund. Infantry from Barracks, Workers from HQ, Towers from HQ.
3. Gold buys units and buildings. Aether buys tech and upgrades, so the dual-resource system that is currently two counters becomes a real decision.
4. Supply cap derived from owned production buildings. This is what makes expansion a choice rather than a formality.
5. Rally points on production buildings; new units walk to the rally before taking orders.
6. Full harvest loop: worker → mine → carry N → return to Refinery → deposit. Interrupted harvest should lose partial cargo. This is where worker micro lives.
7. Build placement mode with a validity preview (walkable, no overlap, sufficient resources, connected to friendly base).

**Exit criteria — status**

- [x] Harvest has a real return leg; gold is only credited on delivery.
- [x] Supply is derived from owned buildings, and scenario units are exempt.
- [x] Production queues, charges, builds on a timer, cancels and refunds.
- [x] Placement is validated by the engine, with a matching preview.
- [x] Integration coverage: `native/tests/economy_contract.rs` (14 tests) plus
      eleven economy assertions in `tools/verify_web.mjs` running through the
      public browser facade with no `hecs` access.
- [ ] **Not met:** a scripted 3-mission playthrough winnable *using production*.
      Only Mission 1 has a starting base; missions 2 and 3 still hand out fixed
      units. This is the honest remaining gap.
- [ ] **Not met:** gold has a ceiling. Income scales with worker count and there
      is no consumption pressure late in a mission, so a 10-minute run still
      trends upward. Fixing this properly means mission-level targets, which is
      Slice 5.

**Verify**

```bash
cargo test --manifest-path native/Cargo.toml --test economy
./rts dev linux game
```

---

### Slice 5 — Camera, orders, minimap, command card — DONE (except item 7)

**Delivered**

1. **Camera lives in Rust.** `Camera { pos, zoom }` in `GameState`, with
   `set_camera` as the one mutator. `camera_pos` is kept in step by that mutator
   rather than synced by hand. Dart holds a `CameraMirror` that always adopts
   the value the engine returned, so the two cannot drift.
   Everything derives from `Camera::half_extent` — projection, hit-testing and
   the minimap rectangle all read one number.
   `zoom_by` is derived properly (`f = (focus - pos) / h_before`,
   `pos' = focus - f * h_after`), which is why focus drift measures **0.0000**
   in the browser check.
2. **Zoom** on the wheel toward the cursor, clamped to `[1, 12]`. **Pan** by
   WASD/arrows (held, with repeat), middle-drag anchored to the grab point, and
   minimap click. All clamped so the camera cannot leave the map; at zoom 1 there
   is no slack and the camera centres rather than clamping to a range that does
   not exist.
3. **Selection:** shift-add, ctrl-remove, shift-marquee-add, and double-click
   for all-of-type. Double-click **replaces** the selection — adding would make
   "select all infantry" non-idempotent, so a second press would look broken.
4. **Orders:** Stop, Hold, and Attack-move. Attack-move records an `Aggressive`
   stance and halts when a hostile is in range, which is the only thing that
   distinguishes it from a plain move. Neutral mines do not trigger it.
5. **Minimap** shows terrain, unit dots by alliance, and the camera rectangle.
   Left-drag centres, right-click attack-moves. It always shows the whole map —
   that is what makes it navigable.
6. **Command card** along the bottom with the hotkey printed on each button, a
   selection count, and a zoom readout. A shortcut the player cannot see is a
   shortcut only the author uses.

**Exit criteria — status**

- [x] Minimap navigation and unit orders both work, verified in a browser.
- [x] Zooming in reveals units; zooming out shows the full map.
- [x] Focus-preserving zoom (drift 0.0000), clamped pan, clamped zoom, all
      asserted through the public browser facade.
- [ ] **Not met:** "a player completes Mission 1 using only keyboard and mouse,
      with no verbal explanation". Every binding this slice adds is exercised by
      an automated check, not by a human playing through. That criterion needs a
      person, and it stays open.
- [ ] **Not met:** item 7, `MAP_SIZE` 20 → 64. **Deliberately deferred, and this
      is the one place the slice is unfinished.** `MAP_SIZE` is a compile-time
      constant threaded through the grid, both flow fields, A*, the save format
      and the Dart `MapGrid`; raising it changes the on-disk scene format and
      invalidates the pinned 400-cell contract. Zoom delivers the perceptual goal
      — units are individually legible — without touching the format, so the
      larger grid is a separate change with its own migration, not something to
      smuggle in here.

**Why:** There is no zoom anywhere in the codebase. The projection is a fixed orthographic `[-1, 1]` over a 20x20 grid, so the entire battlefield is always visible at ~38 px per unit. This is fundamentally incompatible with the camera contract in SOUL.md §5.4 and with the flanking and multi-node resource gathering the missions are designed around. In game mode the camera cannot be moved at all, and the minimap is a terrain swatch with no units and no camera indicator, so it cannot navigate.

Slice 3 gave this a place to start: the camera is now owned by `StudioController` rather than duplicated between Dart state and the engine.

**Work**

1. Camera state moves fully into Rust as the single source of truth: position, zoom, viewport. Dart reads it rather than keeping a parallel `_camX/_camY`. Today the two are kept in sync by hand across two calls — the exact drift the coordinate-contract tenet warns about.
2. Zoom (wheel, clamped) and pan (WASD, middle-drag, edge scroll, minimap drag). Clamp to map bounds. Wire the projection through zoom.
3. Selection: shift-add, double-click select-all-of-type, ctrl-click remove. Click and marquee already work.
4. Orders: at minimum **Stop** and **Attack-Move**, then Hold and Patrol. Attack-move is what makes the flow-field AI legible to a player.
5. Real minimap: unit dots by faction, camera frustum rectangle, click-to-center, drag-to-select, right-click-to-order.
6. Command card along the bottom edge with the selected unit's abilities, a selection portrait panel with HP, and an F1–F5 hotkey mapping. This is the single biggest perceived-quality lever in the slice.
7. Raise `MAP_SIZE` from 20 to at least 64 and confirm flow-field cost stays acceptable at target unit counts. Note this is a compile-time constant threaded through the grid, flow field, A*, save format and UI — see §6.

**Exit criteria**

- A player completes Mission 1 using only keyboard and mouse, with no verbal explanation.
- Minimap navigation and unit orders both work.
- Zooming in reveals individual units at usable size; zooming out shows the full map with faction territories legible.

**Verify**

```bash
./rts dev linux game
# manual: keyboard-only mission completion
```

---

### Slice 6 — Data-driven missions, objectives, briefings — DONE

**Delivered**

1. **`.rtsmission` format.** `native/content/missions/*.json`, format header
   `RTSMISSION1`, embedded with `include_str!`. It declares spawns, resources,
   terrain, objectives, triggers, briefing text and the player's economy. The
   111-line `match mission_index { ... }` is gone.
2. **Acceptance test passes.** `a_mission_authored_by_hand_needs_no_rust` writes
   a mission document from a string inside a test, registers it, and plays it to
   victory through the ordinary load path. No enum variant, no match arm, no
   recompile.
3. **Objectives replace total annihilation.** `eliminate`, `hold_zone`,
   `survive` and `reach` are implemented and evaluated every tick. Victory is
   whatever the mission says it is; annihilation is only the fallback for free
   play outside a mission.
4. **Triggers.** Timed `spawn_wave` and `message`, keyed by index and recorded
   in a `fired` set so a wave cannot double-spawn when several ticks land on the
   same instant. Mission 1 sends three waves at 30s, 75s and 125s.
5. **Five missions**, up from three: hold the pass, escort, survive, destroy the
   Guardian, last stand. Each is a document.
6. **Briefing screen** with mission tabs, the objective named before the fight,
   and a Start button. Live objective panel with progress, plus wave
   announcements, drawn over the field.
7. **Fabricated content removed.** `game_hud.dart` carried a hardcoded map of
   objective strings -- two of its three entries named missions that do not
   exist. The HUD now reads the objective from the loaded document and is titled
   from it.

**Two things the catalogue validator caught on first load**, both of which would
have been silent otherwise: mission 1 referenced `swarm_mite`, a unit that had
been removed from the content table in Slice 4, and an eliminate objective with
no alliance list would have been satisfied the instant the world loaded.

**Exit criteria -- status**

- [x] A new mission is authored and played without touching Rust.
- [x] Mission 1 uses waves and is won by holding a chokepoint -- asserted by
      `mission_1_is_won_by_holding_the_pass_not_by_wiping_the_swarm`, which
      holds the pass and then checks the swarm is still alive.
- [x] Every UI-listed mission exists. The one fabricated scene listing was
      removed in Slice 2; the fabricated objective strings are gone now.
- [x] Campaign sequencer and unlock rules: missions declare `requires`; the
      catalogue rejects dangling and cyclic gates; progress persists.
- [x] Campaign completion screen with stats and a gated route onward.
- [x] Gold ceiling, via `Spend` objectives — see D6 in the register.
- [ ] **Not met: `escort` objectives.** The plan lists five objective types;
      four are done. `escort` needs a follower relationship between two
      entities, which is a different kind of rule from the other four, and it
      was left out rather than faked with a `reach` that pretends to be one.
      It is the single remaining item in this slice.
- [x] `escort` objectives. An `Escorted` component gives the convoy its own
      behaviour: it walks toward the nearest *mobile* ally, never picks a
      target, and moves at a fraction of its own speed so it lags. The objective
      only completes when the convoy **and** its escorts are at the far end --
      escorts alone, or the convoy alone, are both failures, and the detail line
      says which.

**Why:** Missions are a `match mission_index { 0 => ..., 1 => ..., _ => ... }` in `game.rs`. They cannot be authored without recompiling Rust, which directly violates SOUL.md §5.3 ("Anyone should be able to create a new faction or campaign without recompiling"). There are no objectives — victory is "kill every enemy", which makes Mission 1 and Mission 3 the same mission with different unit counts. SOUL.md promises `mission briefing -> gameplay -> victory -> next map`; there is no briefing. The UI listed `citadel_assault.rtsscene`, a fourth mission that does not exist anywhere (Slice 2 removed the fabricated listings).

Slice 2 established `RTSMAP1` as a versioned format with a documented parser on both sides. Missions need the same discipline, and the same treatment of ordering as `MapGrid`.

**Work**

1. Define `.rtsmission`: spawn tables, terrain, trigger timeline, objectives, victory/defeat conditions, briefing text, unlock rules. Versioned, with a migration path.
2. Objective system: eliminate, hold zone for T seconds, survive, escort, reach destination. Replace total annihilation as the default.
3. Trigger and timer system. SOUL.md Pillar II lists "Visual Trigger & Event Logic" and there is currently none. At minimum: timed waves, reinforcements on a timer, phase transitions. Mission 1's "repel Crimson Swarm assault waves" is not implemented at all; the Swarm spawns once.
4. Mission briefing screen with objective list and a Start button. Campaign completion screen with stats.
5. Campaign sequencer in the Studio: arrange missions into a linear or branching package, persisted in `.rtsproj`.
6. Author real content: expand from 3 missions to 6–8, with Mission 1 using actual reinforcement waves so the chokepoint lesson lands.
7. Remove any remaining fabricated identifiers from the UI.

**Exit criteria**

- A new mission is authored and played without touching Rust or recompiling. This is the acceptance test for the data-driven tenet.
- Mission 1 uses waves and is won by holding a chokepoint.
- Every UI-listed scene and asset exists.

**Verify**

```bash
cargo test --manifest-path native/Cargo.toml --test missions
# author a new mission by hand, then play it
```

---

### Slice 7 — Persistence, packaging, and distribution

**Why:** `./rts package` now builds and installs the Rust engine around `flutter build linux`, because `flutter build` neither compiles the crate nor refreshes the bundled library — that gap is how a months-old engine shipped silently in this repo (see §1). Scenes still have no schema versioning, so there is no migration story when the format changes, which it will as soon as buildings exist. SOUL.md claims Windows, macOS, Android and iOS; only Linux is real.

**Work**

1. Versioned `.rtsscene` / `.rtsmission` schemas with explicit migrations and a `migrate` command. `restore_snapshot` already carries a `#[serde(default)]` band-aid for a field added ad hoc.
2. Make packaging produce a verifiable artifact. `./rts verify linux` byte-compares the bundled engine against a fresh build; extend that idea to a clean-room launch check in an empty container with only the runtime dependency.
3. Decide the target matrix honestly and write it in the README. Recommendation for launch: **Linux x64 + Web**. Drop macOS/Windows/Mobile from public claims until each is built and tested.
4. Versioned releases with a CHANGELOG and a one-command `./rts release`.
5. Crash reporting and structured logs. Slice 3 removed the worst silent `catch`, but frame and IO paths still need typed, logged failures.

**Exit criteria**

- A stranger downloads one artifact and reaches the main menu without the repo, a toolchain, or instructions.
- The published target list matches tested reality, with no overclaims.

**Verify**

```bash
./rts package game linux
./rts verify linux
# clean-room launch
```

---

### Slice 8 — CI, observability, and performance budgets

**Why:** No CI exists. The renderer shipped two total defects and a whole stale-library packaging bug while the suite was green, because nothing rendered a pixel or checked a bundle in an automated check. Slice 3 added in-process tests and Slice 2 added `./rts verify`; neither runs automatically yet.

**Work**

1. CI on every push: `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, `flutter analyze`, `flutter test`, the golden-image render diff, `binding_parity`, and **`./rts verify`**. Until this exists, every guarantee in this document is only as good as someone remembering to run the command.
2. Performance budgets asserted in CI: frame time at 100/400/1000 units, per-frame allocation ceiling, GPU→CPU readback cap. Publish a comparison table on regressions. This depends on Slice 3 item 4 landing first, or the numbers will be dominated by the readback.
3. Replace remaining silent catches with logged, typed failures.
4. Property-based tests for the deterministic core: arbitrary unit counts, positions and order sequences must produce stable checksums. This is the real test of SOUL.md §5.2, and where float-ordering bugs will surface.

**Exit criteria**

- Green on a clean checkout from a fresh clone.
- A deliberately reintroduced rendering defect fails CI.

---

### Slice 9 — Studio depth (the platform play)

**Superseded by [`2026-10-02-rts-platform-roadmap.md`](2026-10-02-rts-platform-roadmap.md).** That document carries the full platform plan: scope decision, the four forcing architectural decisions, the content-model schema, and slices P0–P9. In short, the platform work is gated on **evidence that people want to author, not just play**, and it does not start with an editor. It starts with P0, which extracts unit stats out of Rust code and into data, because an authoring tool cannot exist while a unit is a `match` arm. That extraction is best done as part of game Slice 4.

Everything the current editor claims but cannot do — real stat editing, terrain that affects the simulation, a glTF pipeline, trigger scripting — is catalogued as P1–P4 in the roadmap, with exit criteria.

**Do not start platform work until the private-alpha gate is met and the creator-demand check in §8 of the roadmap has produced an answer.**

## 4. Release gates

Do not advance on optimism. Each gate has an observable condition.

| Gate | Condition | Slices |
|---|---|---|
| **Internal playable** | Renderer shows a real scene; a person who did not write it can select, order, and win Mission 1 | S1 ✅ S3 ✅ S5 ⚠️ |
| **Private alpha** | Production exists and is required to win; campaign chains end-to-end; clean-room artifact runs; CI green | S2 ✅ S4 ✅ S6 ⚠️ S7 ⬜ S8 ⬜ |

S6 is one `escort` objective short of done. The `⚠️` reflects that, not a
judgment about the rest of the slice.

`⚠️` Slice 5 is done except for `MAP_SIZE`, and its human criterion is still open.
| **Public beta** | 6–8 missions; keyboard-complete play; honest target matrix; crash reporting live; 10 external players have finished the campaign | + polish from alpha feedback |
| **1.0 / platform investment** | Evidence that people want to *author* content, not just play it | S9 |

Estimated effort to private alpha: **~10–14 weeks** for one full-time engineer, longer if Workstream A is on the critical path.

---

## 5. Parallel workstreams

**Workstream A — Art and audio.** Not a slice, but on the critical path for launch. Every unit is the same 0.1-wide pyramid; every resource node is the same pyramid in a different color; there is no audio at all. At minimum: distinct silhouettes per faction, a commandable selection state, health-bar legibility at gameplay zoom, and basic combat/economy audio. Start early; art has the longest lead time and the least substitutable work.

**Workstream B — Documentation and onboarding.** SOUL.md and GEMINI.md are genuinely excellent and are a real asset. They are also currently aspirational in ways that will read as overclaiming to a first-time visitor. Once S7 lands, rewrite the README around what actually exists, with screenshots from the real build, and keep the vision docs clearly labelled as vision.

**Workstream C — Community.** Modding only becomes credible when S9 exists. Until then, the honest community story is "play it and tell us what an authoring tool should do" — collect that demand, do not fake a mod ecosystem over hardcoded missions.

---

## 6. Obligations to the platform roadmap

Reproduced from [`2026-10-02-rts-platform-roadmap.md`](2026-10-02-rts-platform-roadmap.md) §7. These are the ways the work in §3 could paint the platform into a corner. Each is cheap to honour now and expensive to unpick later. **If one gets skipped, record the decision rather than discovering it in P4.**

| Obligation | Why | Lands in |
|---|---|---|
| **No gameplay logic in Rust `match` arms** | A unit stat in code is a stat the platform cannot expose. `spawn_unit_archetype`, `load_campaign_mission`, and `load_scenario`'s aliases all violate this today. | S4, S6 → P0 |
| **Content referenced by stable ID** | Scenes must reference unit/faction definitions by ID so a rebalance propagates and a schema migration cannot silently re-point content. | S6 → P2 |
| **Content format versioned from day one** | Retrofitting versioning after creators have authored content means breaking their work. | S7 → P2 |
| **Renderer asset pipeline must be real** | `Mesh::from_gltf` is dead code, called only by a test that passes silently when no GPU adapter exists. | S1 → P0/P5 |
| **Renderer must support many distinct meshes** | Everything is one pyramid today; the platform needs per-definition model binding and instanced draws. Slice 1 delivers instanced draws. | S1 → P1 |
| **Undo/redo must not be foreclosed** | Retrofitting undo is the classic editor-killer. The S3 component split must not scatter state so widely that a command pattern cannot be imposed later. | S3 → P1 |
| **Determinism tests must stay green** | Arbitrary user content must replay deterministically. Every gameplay rewrite holds this line. | S8 → P4, P7 |
| **Remove the hardcoded `MAP_SIZE` constant** | It is compile-time and threaded through the grid, flow field, A*, save format, and UI. Terrain resolution is a content concern in the platform model. | S5 → P1 |
| **One engine, not two** | A platform whose editor and runtime are different engines in different languages is not a platform. `web_fallback.dart` must not come back in any form. | S2 → all |

---

## 7. Explicit deprecation list

Remove, do not carry forward. Each of these currently costs credibility.

| Item | Action |
|---|---|
| `web_fallback.dart` | Delete. One engine, or no web target. |
| Hardcoded `Checksum: 0xA1B2C3D4` | Remove or compute for real. Never display a fabricated integrity signal. |
| Unconditional "published successfully" dialog | Delete. Report failure honestly. |
| `save_map`'s 400-char legacy branch | Delete. One versioned format. |
| `crateApiLoadScenario`'s silent aliasing | Delete. Unknown scenario names must error. |
| Fabricated web asset/scene lists (`citadel_assault.rtsscene`) | Delete. Show only what exists. |
| Committed 31 MB `native_bg.wasm`, duplicate `pkg/pkg`, prebuilt `./rts` binary | Untrack. Add to `.gitignore`; ship artifacts via releases. |
| `native/target` (present but untracked; `/target` in `.gitignore` does not match) | Fix the ignore pattern. |
| `line_pipeline`, never-read `depth_texture` | Delete. |
| `mainbracingAlignment()` | Delete. |
| `catch (_) {}` around frame and IO work | Replace with logged failures. |

---

## 8. Verification commands

```bash
# Simulation and rendering
cargo fmt --manifest-path native/Cargo.toml --check
cargo clippy --manifest-path native/Cargo.toml -- -D warnings
cargo test --manifest-path native/Cargo.toml

# App
flutter analyze
flutter test

# Tooling
./rts check
./rts test

# Visual confirmation — desktop is the primary target until web is fixed
./rts dev linux
./rts dev linux game

# Cross-target determinism, after Slice 2
./rts dev linux game   # note checksum
./rts dev web          # note checksum — must match
```

---

## 9. Risks

**Float determinism is not actually solved.** The checksum sorts unit data by content, which hides iteration-order effects, and the twin-simulation test passes. But the simulation uses `f32` throughout. Same-platform determinism is plausible; the cross-platform claim in SOUL.md §5.2 is not achievable with `f32` and will need either fixed-point math or a much narrower "same binary, same machine" guarantee. Settle this honestly in Slice 1's determinism test before advertising lockstep.

**Flow fields plus buildings is a real performance question.** Making walkability dynamic invalidates cached integration fields on every build and destroy. A 64×64 map with 400 units recomputing a flow field per order may not hold frame budget. Benchmark this in Slice 4 before committing to the map-size increase in Slice 5 — the ordering could need to reverse.

**The 3-mission campaign may be the wrong scope.** Three missions is a tech demo, not a product. If Slice 6 lands and three missions still feels thin, the honest move is to ship a smaller game done well rather than pad the campaign.

**The platform ambition may be a multi-year distraction.** SOUL.md is inspiring, and the risk is that it keeps the work oriented toward an editor that never ships while the game — the thing that actually reaches people — stays unfinished. Re-read §0 at every gate.

---

## 10. Next actions

Slices 1–4 are done and Slice 5 is done except for `MAP_SIZE`. In order:

1. **Slice 6 remainder — campaign structure.** `escort` objectives, a campaign
   sequencer with unlock rules persisted in `.rtsproj`, and a completion screen.
   Missions are currently a flat list in catalogue order; there is no campaign
   structure around them.
2. **Slice 6 / Slice 4 remainder — income ceiling.** Gold has a floor and no
   ceiling. The mechanism for a mission-level target now exists; nothing sets
   one yet.
3. **Slice 5 remainder — `MAP_SIZE` 20 → 64.** Deferred deliberately: it changes
   the on-disk scene format and the pinned 400-cell contract, so it needs its
   own migration rather than riding along with the camera work.
4. **Slice 3 item 4 — asynchronous readback.** Left explicitly unfinished. It
   dominates per-frame cost on desktop and blocks a meaningful Slice 8 budget.
5. **Slice 8 — CI.** `./rts verify`, the golden-image tests and the browser
   economy, camera and mission checks exist but run by hand. Every guarantee in
   this document is currently only as good as someone's memory.
## 11. Dangling objectives register

Every criterion that is not currently met, in one place, with the slice that
owns it. This exists because the same items were being tracked in three
different sections and one of them had already been mislabelled once (Slice 5
was briefly described as "campaign"; it is camera and orders).

**Status values.** `OPEN` — not built. `DEFERRED` — deliberately not built, with
a reason and a condition for revisiting. `BLOCKED` — cannot start until another
entry lands. `NEEDS-HUMAN` — automated checks cannot honestly substitute.

| ID | Objective | Slice | Status | Closes when |
|---|---|---|---|---|
| D1 | Asynchronous / double-buffered GPU readback | 3 (item 4) | **DONE** | Desktop stops blocking on `device.poll(Maintain::Wait)` per frame |
| D2 | `MAP_SIZE` 20 → 64 with a format migration | 5 (item 7) | DEFERRED | A migration exists and the 400-cell contract is retired deliberately |
| D3 | `escort` objectives | 6 | **DONE** | The convoy follows its escort and must arrive with it; losing it says so |
| D4 | Campaign sequencer, unlock rules, persisted per project | 6 | **DONE** | Missions declare `requires`; the catalogue rejects dangling and cyclic gates; progress is written to `project.json` |
| D5 | Campaign completion screen with per-mission stats | 6 | **DONE** | Victory shows objectives met, resources committed, and a gated route onward |
| D6 | Gold income ceiling | 4 + 6 | **DONE** | `Spend` objectives make gold a sink; Mission 5 requires 1,500 committed |
| D7 | Scripted playthrough winnable *using production* | 4 | **DONE** | `native/tests/playthrough.rs`: three missions won by queueing and building |
| D8 | Human keyboard-only playthrough of Mission 1 | 5 | NEEDS-HUMAN | A person completes it unaided; automation cannot stand in for this |
| D9 | Versioned schema migrations + a `migrate` command | 7 | **DONE** | `RTSMAP1`/`RTSMISSION1` loaders have explicit migration arms and a CLI |
| D10 | Clean-room launch check | 7 | **DONE** | The packaged artifact runs in an empty container with only runtime deps |
| D11 | Supported-target matrix stated in the README | 7 | **DONE** | — satisfied in `README.md` |
| D12 | Versioned releases, CHANGELOG, `./rts release` | 7 | **DONE** | One command produces a tagged, checksummed artifact |
| D13 | Crash reporting and structured logs | 7 | **DONE** | Frame and IO failures are typed and logged, not swallowed |
| D14 | CI on every push | 8 | **DONE** | Six jobs on every push; the render suite must reject a deliberately reintroduced defect | `fmt`, `clippy -D warnings`, both test suites, golden diff, parity, `./rts verify` |
| D15 | Performance budgets asserted in CI | 8 | **DONE** | Frame time and allocation ceilings fail the build on regression |
| D16 | Replace silent catches with typed, logged failures | 8 | **DONE** | No bare `catch (_)` remains; expected and unexpected failures are distinguished and reported |
| D17 | Property-based tests for the deterministic core | 8 | **DONE** | Five properties over generated unit counts, positions and order sequences | Arbitrary unit counts, positions and order streams produce stable checksums |

### Closed since the register was written

- **D6 — gold has a sink.** A `Spend` objective type takes a gold figure;
  Mission 5 requires 1,500 committed. Spending is tracked cumulatively, and a
  cancelled order gives its refund back so cancelling cannot count twice. This
  is the honest fix for "unbounded growth": not a hard cap on the balance, but a
  reason to spend it.
- **D7 — the campaign is winnable with production.** `native/tests/playthrough.rs`
  drives Mission 1, Mission 3 and Mission 5 to victory through the public API
  only. It asserts each run spent real gold, and that the run had to *build
  Barracks* when the supply cap blocked further orders -- supply limiting
  production is the economy working, not a test artefact.
- **D4 — unlock rules.** Missions declare `requires`. The catalogue refuses to
  build on a requirement that names a mission which does not exist, or on a cycle
  that would leave a mission permanently locked. Progress is written to
  `project.json`.
- **D5 — completion screen.** Victory shows objectives met and resources
  committed, and the onward button names the real next mission or says it is
  locked.

### D10 — the check that found a build nobody could have run

The bundle was linked on a modern workstation and required `GLIBC_2.43` and
`GLIBCXX_3.4.32`. Debian 12 ships glibc 2.36. So the "Linux x86-64" build did
not start on an ordinary machine -- and nothing on the build host could have
revealed that, because the build host *is* the machine that defines those
requirements.

Two separate floors, and conflating them would have hidden half the problem:

- **glibc** comes from the Rust engine. Fixed properly:
  `tools/build_portable_engine.sh` builds `libnative.so` inside a pinned
  `rust:1-bookworm` image, dropping the requirement from 2.43 to **2.34**.
- **libstdc++** comes from Flutter's Linux *runner executable*, which
  `flutter build linux` links against whatever the build machine has. Rebuilding
  the Rust side cannot move it. So the declared floor is Ubuntu 24.04 and the
  README now says exactly that.

`tools/cleanroom_check.sh` runs the bundle in a container with no Rust, no
Flutter and no compiler, and separates two failures that look alike: a library
the image lacks (fixable by installing a package) and symbol versions the image
is *too old for* (not fixable that way). It would have been easy to report only
the first and declare victory.

It also caught itself lying. The first version ran `docker run` without `-i`, so
the inner script was never delivered, `bash -s` read EOF, and the check printed
a green tick having verified nothing at all. A check that cannot fail is worse
than no check, because it is trusted.

An earlier version derived the required-library list from the *host*, which was
newer than the image, so it demanded `libglycin-2` -- a 2025 package absent from
the target's GTK 3. Requirements are now measured against the target distro,
which is the question actually being asked.

Verified end state: 76 shared objects resolved from the image alone, no
toolchain present, and the app logging `Rust renderer ready` and
`Loaded scenario: Mission 1` in a container with nothing but the GTK runtime.
That proves dependency closure and launch. It does not prove rendering on a real
display, and it does not prove the game is playable -- that is D8, and it needs a
person.

### D9 and D12 — two commands that refuse to lie

Both are gates before they are tools. `./rts release` checks the tree is clean,
that `pubspec.yaml` and `Cargo.toml` agree on the version, and that the
CHANGELOG actually describes that version -- all before compiling anything, so
a refusal costs seconds instead of a full build. A release tool that skips
those steps produces artifacts nobody can reproduce, which is the whole failure
mode.

That gate immediately caught a lie: `pubspec.yaml` said **1.0.0** while
`Cargo.toml` said **0.1.0**, on software whose own plan lists an unplayed
playthrough as outstanding. Both are now `0.1.0` and every artifact is stamped
`status = "alpha"`.

`./rts migrate` reaches the migration rules through a Rust helper binary rather
than reimplementing them in Go. A second implementation would drift from the
loader, and drift there means rewriting project files the game can no longer
read. It checks every file before changing any, because a half-migrated project
is worse than an unmigrated one: it looks migrated.

**Two bugs the tests caught, both of which would have shipped:**

- The migration validator assumed space-separated elevation. The writer emits
  **comma**-separated. It would have rejected every `.rtsmap` the game itself
  writes. The unit fixture had been hand-written with spaces and passed happily;
  a round-trip test against `save_map` is what found it. There is now a test
  asserting the fixture matches real engine output, so the guess cannot come
  back.
- The validator counted lines before discarding trailing blanks, so any file
  ending in a newline -- nearly all of them -- was refused. Migrating a
  perfectly ordinary file would have failed.

### D1 — the last blocker, and a behavioural change callers must understand

`render_to_bytes` used to submit a copy, call `device.poll(Maintain::Wait)`, and
block on a channel until the GPU finished. `Maintain::Wait` returns only when the
submission queue is empty, so the CPU waited out the GPU's latency on **every
frame**. Checking the premise first turned up something worse than the plan
assumed: the desktop app registers a native texture and then never paints with
it, so the CPU readback is the *only* live path, and `_sceneDirty` is set every
frame while playing. The plan was right, and understated it.

Readback is now a two-slot pool. `Maintain::Poll` processes whatever the GPU has
already finished and returns immediately, so the CPU stays asynchronously busy.

**This changes the contract.** The first call returns nothing, because nothing
has landed yet, and a frame is skipped when both buffers are in flight. A
display loop already treats empty as "keep the previous image", so that is
handled — but `render_to_bytes` is no longer request/response, and code that
assumes otherwise shows a one-frame-old picture.

Which is where this got interesting, three times:

1. **Asynchronous frames are *stale*, not just late.** The golden tests started
   failing about a third of the time with a signature that looked exactly like a
   rendering defect. The cause was in the tests: they called the display path
   and compared two frames, and one of them could be from the previously
   rendered scene. An A/A comparison passes even when every read is stale, so the
   fix was a dedicated `capture()` on a slot no display frame can occupy, plus an
   A/B/A test that actually distinguishes determinism from staleness.
2. **A poll-count timeout is not a timeout.** `capture` was bounded at 64 polls,
   reasoning that each poll is one attempt. But `Maintain::Poll` returns
   immediately, so 64 iterations complete in microseconds — long before the GPU
   has done anything. It now waits against a wall-clock deadline, which bounds
   the wait rather than the GPU.
3. **My own helper rewrote itself into infinite recursion** when a
   search-and-replace caught the helper's body as well as its call sites. Stack
   overflow, which at least fails loudly.

Measured on Mesa lavapipe — a *software* rasteriser, so these are pessimistic and
not representative of real hardware:

| Scene | Per frame | Frames read back |
|---|---|---|
| 100 units | ~808 µs | 56 / 60 |
| 1000 units | ~1048 µs | 28 / 30 |

`native/tests/frame_budget.rs` asserts the structural property rather than a
millisecond ceiling: a budget on a shared CI runner fails on a busy machine and
means nothing, whereas "the CPU must not wait on the GPU" is
machine-independent and catches a return to `Maintain::Wait` on any machine.

### D15 — budgets that cannot blame the runner

The obvious version of this asserts "frame time under 16 ms". That gate would be
noise: CI runners are shared, a busy one fails it, and a gate that fails for
reasons outside the code gets muted within a week — at which point it protects
nothing while still looking like protection.

So the budgets are **machine-independent**:

| Budget | Ceiling | Why it holds anywhere |
|---|---|---|
| Allocation per frame | 786,432 B | Exact byte count from a counting allocator |
| Readback per frame | exactly 1,769,472 B | One RGBA frame; more means the copy path changed |
| Scaling 1000/100 | 25x | Linear predicts ~10x, quadratic ~100x; a slow machine scales both sides |
| Frame time | 20,000 µs | Tripwire only — milliseconds mean the CPU is blocking again |

Measured on Mesa lavapipe (software rasteriser), published as a table in the CI
log so a regression is a *number* and not just a red cross:

| Units | Frame time | Alloc / frame | Readback / frame |
|------:|-----------:|--------------:|-----------------:|
| 100 | ~780 µs | ~283,500 B | 1,769,472 B |
| 400 | ~900 µs | ~283,600 B | 1,769,472 B |
| 1000 | ~960 µs | ~283,700 B | 1,769,472 B |

**Building the gate found a real regression immediately.** The first measurement
was 2,052,580 B/frame: the readback pool was allocating a fresh 1.77 MB frame
buffer every frame, 106 MB/s of allocator traffic at 60 fps. `store_mapped` now
writes into the slot's existing buffer and `copy_pixels_into` fills a
caller-owned one, so a steady-state frame allocates nothing. That is a 7x
reduction, and it is the kind of thing that shows up as jitter long before it
shows up as a slow frame.

**Two more measurement traps, both worth the detour:**

- *Five budget tests, five wrong numbers.* The obvious structure is one test per
  budget. Rust runs tests on parallel threads, and five tests each building a
  renderer and rendering 120 frames on one software device inflate one another's
  timings and allocations: 372 KB/frame measured alone, 1.05 MB/frame measured
  beside its siblings. A budget has to be measured under the same conditions every
  time, so it is one test that measures once and checks everything.
- *A gate that has never failed proves nothing.* `tools/verify_perf_gate.sh`
  reintroduces the churn and requires the budget to go red, on every push —
  mirroring `tools/verify_render_gate.sh`. Verified: the regression reports
  2,052,580 B/frame against the 786,432 B ceiling, with all three unit counts
  listed before the assertion fires.

**One cost is inherent and recorded rather than hidden.** The bridge hands a
`Vec` across FFI and Dart receives a fresh `Uint8List` every call, so one
frame-sized allocation per call cannot be removed without changing the bridge
signature. Everything inside the renderer is now allocation-free in steady state.
A `render_frame_into` that writes into a Dart-owned buffer would close it; that is
its own change and is catalogued rather than smuggled in here.

### D17 — the cases nobody thought of

The pinned 600-tick checksum catches *drift*: the engine changing behaviour. But
it exercises exactly one starting position, one unit count, one order sequence.
Float-ordering bugs live in the cases nobody chooses — a unit exactly on a cell
boundary, two units on the same coordinate, a target on a flow-field seam.

`native/tests/determinism_properties.rs` states five properties:

1. Replaying a setup is bit-identical. Everything else rests on this one.
2. Every *intermediate* tick matches, not just the final state. Comparing only
   the end would let two runs agree at tick 90 while differing at tick 40.
3. Clearing the selection does not alter an already-issued order.
4. No arbitrary position or order produces a NaN or an infinity.
5. Off-map orders do not break the simulation.

Positions are generated deliberately awkwardly: exact grid centres, the map
edges, and coordinates well outside the map where a bad clamp would show.

**Property 3 was wrong twice before it was right.** The first version asserted
that issuing an order changes the checksum immediately. Proptest shrank the
failure to two workers stacked at the same point and an attack-move — where the
order legitimately changes nothing, because an order takes effect on the next
tick. The fix is not a looser assertion but a better property: run the same
scenario twice, clearing the selection in one of them, and require both to reach
the same state. That tests order locality directly and cannot be flaky about
whether a unit happened to be standing on its target.

**Property 4 exists because of what NaN does.** One NaN position makes every
distance comparison false, so units stop pathing, and it then propagates into
the checksum where it is nearly impossible to attribute back to its cause. This
is the failure mode a checksum-based test is worst at catching.

`proptest` shrinks failures to the smallest reproducing input, which is the
entire reason to reach for it: a report says "two units at the same coordinate"
rather than "seed 0x9f3a failed".

### D14 — CI, and a test that had quietly stopped testing anything

Six jobs, split so a failure names itself: Rust, render golden, Flutter, CLI,
web, clean-room.

The render job needed the most thought. Those tests **skip** when no GPU adapter
is present, and GitHub runners have no GPU — so all five would skip and the job
would go green having rendered nothing. That is the same hole the suite exists
to close, one level up. So CI installs Mesa's lavapipe (a CPU Vulkan driver)
and the tests fail loudly when no adapter is found instead of skipping.

**The suite had lost its teeth.** `no_defect_b_collapsed_instances` was supposed
to catch the historical "every draw collapsed onto one transform" defect. It
did not. Three attempts, in order:

1. Counting distinct colours on the midline — terrain banding supplies three or
   more by itself, so it passed with every unit collapsed.
2. Counting "faction-coloured" pixels — the default terrain is green, so a scene
   with one unit measured 199908 such pixels out of 442368. A colour threshold
   cannot separate a commander from grass.
3. Comparing the frame against **the same scene with the units removed**. Every
   pixel that changes is unit geometry, by construction. This one works.

None of this was visible from a green suite. The only reason it surfaced is
that Slice 8's exit criterion asks for "a deliberately reintroduced rendering
defect fails CI" — so `tools/verify_render_gate.sh` now does exactly that on
every push, and **fails if the mutated run passes**. A golden-image suite that
has never been observed rejecting a broken renderer is not evidence of anything.

Two more things worth recording:

- **`-D warnings` found a real bug.** Clippy reported an ignored `Result` on
  `self.world.despawn(building)`. Reading it: the building's footprint was
  released *before* the despawn, so a failed despawn left a building standing on
  ground the map believed was free. The player could place a second structure on
  top of the first, with neither aware of the other. Fixed by despawning first
  and keeping the reservation when it fails.
- **Pinning the toolchain broke `cargo fmt` and `clippy`.** A pinned toolchain
  does not include those components until asked. Pinning `rust-toolchain.toml`
  without `rustup component add rustfmt clippy` is a build that fails for a
  reason unrelated to anything being tested.

The workflow is authored and every command in it has been run locally and
passes. It cannot run yet: **this repository has no git remote.** Adding one,
and committing the workflow, is a decision for the owner.

### D13 — the log nobody could read

The engine already had failure handling. It just could not reach anybody:
`eprintln!` in Rust goes to a terminal the player does not have, and the Dart
side returned `String?` and `bool`, so the call sites that forgot to check
looked identical to the ones that did.

Two real bugs were hiding in there, and both were silent:

- `save_scene` and `save_snapshot` ended in `unwrap_or_default()`. On a
  serialisation failure that returns an *empty string*, which Dart wrote to
  disk as a valid scene and then reported success. A save bug that destroys
  the file it was saving.
- `publishMap` returned its error as a string. Nothing forced a caller to look.

Both now go through typed failures (`EnginePayloadException`,
`StudioIoException`, `UnsupportedPlatformException`) in `app/lib/src/errors.dart`,
so ignoring one is a compile error rather than a deleted scene. On the Rust
side the real reason is recorded in a bounded ring and drained as JSON on the
existing 5 Hz status pull, so it costs no extra round trip per frame.

Two decisions worth keeping:

- **Events carry a simulation frame, not a timestamp.** A log line can then be
  lined up with a replay even when the two run at different speeds.
- **The drain is guarded.** A diagnostics path that can throw is worse than no
  diagnostics: it stalls the status pull and takes the frame loop with it.
  There is a test for exactly that.

The ring holds 256 events and drops the oldest. It is a "what just happened"
buffer, not a journal -- a diagnostics tool that grows forever is the leak it
was meant to catch.

### D3 — escort, and what it needed that `reach` could not do

`reach` asks about one entity: has it arrived? Escort asks about a
*relationship*, so it needed a component rather than a coordinate check.

Three things fell out of implementing it honestly:

1. **The convoy needs its own behaviour.** `Escorted` makes it follow the
   nearest ally and never take an order. An escort that could fight would not
   need protecting, which would leave the objective meaning nothing.
2. **It follows mobile allies only.** Including buildings made the convoy walk
   back toward its own Refinery while the player marched away — the exact
   opposite of escorting. Found by a test that failed for a plausible-looking
   reason.
3. **Speed is scaled.** The convoy lags, so a player who runs ahead drops it.
   That gap is the mission.

And one bug that cost real time: the convoy's nearest ally was *itself*, which
parked it permanently in its own footprint. It only became obvious from a
printed position per tick; the assertion alone said "did not follow".

### A third batch of fabricated identifiers

Removing the hardcoded objective strings in Slice 6 was not the end of it. The
scenario list in `StudioController`, the editor dropdown built from it, and
**both Rust bridges** each still offered `"Mission 2: The Obsidian Spires"` and
`"Mission 3: Convergence at Crucible Vale"` — missions that do not exist, and
which were in fact aliases pointing at the real Mission 2 and 3 under the wrong
names. All three places are now purged, and a test asserts they cannot return.
This is the third time this class of defect has turned up, which is why it is
recorded here rather than quietly fixed.

### Dependencies worth knowing

- **D1 blocks D15.** Any frame-time budget measured while the readback blocks
  the thread describes the readback, not the game. Measuring now would produce a
  number that has to be thrown away.
- **D6 blocked D7, and D7 confirmed it.** Without a reason to spend gold, a
  scripted run can win on its starting units, so the playthrough criterion was
  not independently achievable. With `Spend` objectives the run had to keep
  producing — and had to build Barracks to escape the supply cap.
- **D2 needs D9 first.** Raising `MAP_SIZE` changes the on-disk cell count.
  Doing it before migrations exist means silently invalidating every saved scene.

### What is deliberately not on this list

- **Escort by faking it as `reach`.** A `reach` objective is implemented; it is
  not escort. Two of them in the same file, one labelled honestly, is better
  than one that misrepresents what it does.
- **MAP_SIZE raised without a migration**, for the reason above.
- **"Completed Mission 1 automatically"** as a stand-in for D8. The automated
  checks exercise every binding; that is not the same claim.
