# Changelog

All notable changes to Quick-RTS are recorded here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## What the version numbers mean here

`0.x` is deliberate. This is pre-release software and the number says so:

- **D8** — a human keyboard-only playthrough — has not happened.
- **D10** — launching the packaged artifact in a clean container with only
  runtime dependencies — has not happened.

Until both are done, `1.0.0` would be a claim the project cannot support, so
the manifests are held at `0.1.0` and every release artifact is stamped
`status = "alpha"` in its manifest.

## [Unreleased]

### Added

- Campaign briefings now show mission names, progress and regional artwork. Basic Training shows step progress, and unit replies appear in teal to distinguish them from amber mission alerts.
- **Unit Chatter:** order cues now carry the acknowledging unit's faction `voice` and definition id (`unit`; both optional in the audio JSON), with per-faction variants (Vanguard radio click + chirp, Swarm chittering, Obsidian crystal chime). New distinct cues `order_stop` and `order_gather` (previously stop reused `order_hold` and gather reused `order_move`), plus UI cues `ui_select` (selection blip) and `ui_error` (low buzz for orders with nothing selected, refused placement, or failed training). Units gain optional text `barks` per order kind (move/attack/gather/stop/hold/select), shown as "Unit Name: line" with no immediate repeats and a 2.5 s global cooldown, and editable in the Unit Forge. Presentation-only: simulation state and checksums are unchanged.
- **Studio Authoring & Publishing Suite:** Unit Forge (live custom unit/structure authoring & production rules without recompiling), Unit Palette with editor-mode multi-faction selection, Story/Mission Designer, Campaign Sequencer, Undo/Redo, instant Playtest snapshot restore, and portable `.rtscampaign` (`RTSCAMP1`) export & runtime installation.
- **10-Mission Multi-Biome Showcase Campaign:** Expanded from 5 to 10 story-linked missions across 3 factions (Iron Vanguard, Crimson Swarm, Obsidian Order) and 6 distinct sculpted regional biomes (`temperate`, `badlands`, `swamp`, `obsidian`, `frost`, `ashlands`) with character-voiced mid-mission radio transmissions and multi-objective progression.
- **High-Craft 3D Visuals & Large-Map Scale:** Unified Rust WGPU 3D renderer across Desktop and WebGPU featuring a `1024×1024` mip-mapped procedural material atlas, 22 custom 3D meshes (including `PineTree` & `Boulder` environment props), `128×128` smooth terrain with recessed animated water/lava lakes and shoreline foam, 3-point unit studio lighting, realistic RTS map proportions (`MAX_ZOOM = 16.0`, `4.2×` mission framing), 60 Hz keyboard/edge scrolling, and a Game Mode tactical minimap & command rail.
- **Combat Balance & Verification Suite:** Added `native/tests/balance.rs` (14 headless combat, Fog of War, signature ability, Skirmish AI, and campaign viability tests) alongside full unit/structure stat rebalancing and 10-mission wave pacing.
- **Procedural Audio & Combat Juice:** Cross-platform zero-dependency audio synthesizer (WebAudio on Web, pure-Dart PCM WAV on Linux Desktop) driven by a deterministic Rust `AudioEvent` ring, plus multi-spark death explosions, unit `HitFlash` feedback, ground order-confirmation pings, 3D rally-point trails/beacons, living hover/stride motion, and HUD/Toolbar mute toggles.
- **RTS Tactical Depth (Phase 3):** 64×64 GPU-accelerated Fog of War vision masking (unexplored shroud / explored memory / active sight wired to `def.sight` in shader & minimap), RTS Control Groups (`Ctrl+1..9` assign, `1..9` recall, double-tap center camera, clickable HUD bar), Attack-Alert camera jump (`Space` + minimap alert ring), signature faction mechanics (Tank & Colossus splash damage, Commander `+20%` tactical damage aura, Solar Paladin `+18 HP` radiant heal pulse, idle Harvester automatic building repair), and an autonomous Skirmish AI wave director.
- **Automatic WebGL2 Fallback (Zero Browser Flags):** Converted the WGPU instanced rendering pipeline from a vertex-stage storage buffer (`var<storage, read>`) to `VertexStepMode::Instance` vertex attributes with `first_instance == 0` buffer slicing and `Limits::downlevel_webgl2_defaults()`, enabling full 3D rendering in unflagged Linux Chrome, Firefox, and Safari while still preferring hardware WebGPU when available. Added `--webgl2` unflagged Chrome verification to `tools/verify_web.mjs` and CI.
- **Cross-Platform Packaging & GitHub Pages Landing Site:** Added Windows (`x64`) and macOS (`arm64`) desktop runners, cross-platform release workflow (`.github/workflows/release.yml`), and GitHub Pages landing page + live browser builds (`.github/workflows/pages.yml`, `site/index.html`).
- **Basic Training & Controls Reference:** Guided 14-step interactive tutorial on Mission 1 (camera, zoom, selection, box select, move, control groups, attack, stop/hold, gathering, building, training, alerts/minimap) that advances when the player performs each control, with a "Guided Basic Training" toggle on the briefing; plus an always-available controls reference (`F10`, HUD and briefing "Controls" buttons).
- **Team Accent Colours:** Unit and structure skins now carry an accent mask (atlas alpha) so bodies render in a desaturated faction material while trim, banners, ridges and crystal cores show the team colour (player azure, hostile crimson, second hostile amber), with a zoom-scaled accent boost so allegiance stays readable at whole-map zoom.
- **Portable Player Saves:** Versioned `RTSSAVE1` save document (per-campaign progress, tutorial flag, settings) behind a `SaveStore` abstraction — `localStorage` on Web, per-user app-data file on desktop — with automatic migration from legacy `project.json` progress and Export/Import from the controls reference.
- **Global Controls Cheat Sheet:** The controls reference is now reachable from every screen (editor toolbar, game HUD, briefing, mission complete, victory/defeat, engine-unavailable) via a "?" button or `F10` / `?` anywhere, with context-aware Gameplay, Editor and Menus sections verified against the real bindings.

### Fixed

- **Combat Mechanics:** Wired `armor` mitigation (`max(1.0)` floor) and per-unit `attack_interval` fire rates in `CombatStats`, enabled true 3-faction mutual hostility (Swarm vs. Obsidian vs. Vanguard), tagged scripted `Trigger::SpawnWave` units as `WaveRaider`s so assault waves march across the map, and released `map.occupied` footprint cells when structures are destroyed in combat.
- **Worker Delivery & Camera Polarity:** Fixed corner-delivery pathing around buildings and corrected `W`/`S` and `Up`/`Down` north/south camera pan polarity.
- **CI & Verification Gates:** Resolved all Rust Clippy `-D warnings` and Rust/Dart formatting checks, hardened `no_defect_b_collapsed_instances` against ground contact shadow quads so `verify_render_gate.sh` catches collapsed instancing reliably, and updated `tools/verify_web.mjs` for full 57/57 browser + cross-target determinism (`AE351435DAE322EC`) passes.

## [0.1.0] - 2026-10-03

First tagged build. Pre-release.

### Added

- **Rust-owned simulation with a Flutter renderer.** Game state, economy,
  combat, pathing and objectives live in Rust; both Linux and web builds draw
  it with the Flutter 2D renderer. The engine is the source of truth and the
  UI is a mirror, not the other way round.
- **Data-driven content.** Units, buildings, the economy tables and all five
  campaign missions load from JSON. Adding a mission or a unit does not
  require a Rust change.
- **Five objective types**: `eliminate`, `hold`, `survive`, `reach`, `spend`
  and `escort`. The escort objective binds a convoy to its escorts: it follows
  the nearest mobile ally, never takes an order, and only completes when the
  convoy *and* its escorts arrive together.
- **Economy**: supply-capped population, production queues with refunds,
  worker harvesting with delivery, and a placement system that rejects illegal
  ground by asking the engine rather than guessing.
- **Camera and orders**: WASD, middle-drag and wheel zoom, selection
  modifiers, Stop / Hold / Attack-move, and a navigable minimap.
- **Campaign progression**: five missions gated by an explicit `requires` DAG,
  persisted per project, with a briefing, a live objective readout and a
  completion screen.
- **Structured engine diagnostics.** The engine keeps a bounded log of typed
  events — severity, category, simulation frame — and drains it as JSON into
  the in-app studio log. Failures the engine used to print to a terminal the
  player does not have are now visible in the app.
- **`./rts release`**: stages `build/release/<version>/` with SHA-256 digests
  and a manifest. It refuses to run on a dirty tree, on disagreeing version
  numbers, or without a CHANGELOG entry for the version being released.

### Fixed

- **Silent scene loss.** `save_scene` and `save_snapshot` ended in
  `unwrap_or_default()`, so a serialisation failure produced an empty payload
  that Dart wrote to disk and reported as a successful save. Both now fail
  loudly, and Dart refuses to write an empty document.
- **Escort convoy deadlocks.** The convoy's nearest ally was itself, which
  parked it permanently in its own footprint.
- **Fabricated campaign content.** Placeholder mission names in the Dart layer
  and both bindings were replaced with the real names from the mission files.

### Known issues

- Desktop blocks on `device.poll(Maintain::Wait)` per frame. The frame loop is
  split so idle frames do no engine work, but the blocking poll remains.
- `./rts release` has never been run against a clean container.
- The campaign has not been played start to finish by a person.
