# Quick-RTS: POC Implementation Plan & Operational Slices

**Date:** 2026-09-09  
**Target:** Single-player playable POC of the **Quick-RTS Designer & Publishing Platform** featuring a **3-Map Campaign against 3 Asymmetrical Factions**, concluding in an automated E2E test of a challenging, winnable campaign run-through.  
**Guiding Architecture:** [SOUL.md](file:///home/cjrutherford/workspace/quick-rts/SOUL.md) and [GEMINI.md](file:///home/cjrutherford/workspace/quick-rts/GEMINI.md)  
**Strategy:** "One objective at parity at a time." Every slice must leave the codebase in a compilable, test-covered, runnable, and user-accessible state.

---

## The 3 Benchmark Factions

| Faction | Role & Alliance | Signature Mechanics & Stats | Visual Signature |
|---|---|---|---|
| **Iron Vanguard** | Player (`alliance = 0`) | High-durability Commander hero (160 HP, 14 dmg), versatile Infantry (100 HP, 10 dmg), efficient Workers (60 HP, gathering). | Emerald / Teal `[0.2, 0.8, 0.3]` |
| **Crimson Swarm** | Enemy (`alliance = 1`) | High-speed swarmers (speed 2.4, 70 HP, 8 dmg, rapid attack cooldown 0.8s), aggressive proximity pursuit. | Crimson / Vermilion `[0.9, 0.2, 0.2]` |
| **Obsidian Order**| Enemy (`alliance = 2`) | Heavy armored sentinels (140 HP, 12 dmg) & Guardian Towers (220 HP, 14 dmg, range 0.55, stationary). | Obsidian / Amethyst `[0.6, 0.2, 0.8]` |
| *Neutral Resource*| Neutral (`alliance = 3`)| Gold Mines (1000 gold nodes, unaligned). | Amber / Gold `[0.95, 0.75, 0.15]` |

---

## The 3-Mission Campaign Progression

1. **Mission 1: Siege of Iron Pass (Vanguard vs. Crimson Swarm)**
   - *Map:* Mountain ridge with narrow central chokepoint `(0.0, 0.0)`.
   - *Objective:* Establish gold harvesting at the southern mine, hold the chokepoint against Crimson Swarm assault waves, and eliminate the Swarm hive.
2. **Mission 2: The Obsidian Spires (Vanguard vs. Obsidian Order)**
   - *Map:* High-elevation fortified plateau guarded by 3 Obsidian Guardian Towers and heavy sentinel squads.
   - *Objective:* Expand to an eastern gold mine, flank the heavy defenses, and neutralize the Obsidian Citadel.
3. **Mission 3: Convergence at Crucible Vale (Vanguard vs. Swarm & Obsidian Order)**
   - *Map:* Multi-elevation 3-way conflict zone with Swarm swarming from the northwest and Obsidian Towers entrenched in the northeast.
   - *Objective:* Winnable, but difficult: balance worker defense against mobile Swarm flanking attacks while systematically breaking down heavy Obsidian fortifications to achieve total victory.

---

## Dependency Graph & Execution Order

```mermaid
graph TD
    S1[Slice 1: Viewport & Interaction Parity] --> S2[Slice 2: Unit Archetypes & 3-Faction Asymmetry]
    S1 --> S3[Slice 3: Worker Harvesting Loop]
    S2 --> S4[Slice 4: 3-Map Campaign Scenarios & Persistence]
    S3 --> S4
    S4 --> S5[Slice 5: Standalone Game Runtime & Campaign Shell]
    S5 --> S6[Slice 6: Battlefield Presentation & Win/Loss Closure]
    S6 --> S7[Slice 7: Automated E2E 3-Map Campaign Test & Demo Script]
```

---

## Operational Slices for Subagents

### Slice 1: Viewport & Interaction Parity (World-Space & Camera Contract)
> **Parity Objective:** Fix the coordinate projection and camera translation contract so picking, box-selecting, and camera panning work with 100% precision between Flutter and the WGPU renderer.

- **Files Touched:**
  - Create: `native/src/coords.rs`
  - Modify: `native/src/lib.rs`
  - Modify: `native/src/renderer.rs` (render pass view matrix)
  - Create: `app/lib/src/coords.dart`
  - Modify: `app/lib/main.dart` (`_pixelToWorldX/Y`)
  - Test: `native/src/coords.rs`, `app/test/app_e2e_test.dart`
- **Subagent Instructions:**
  1. Define canonical orthographic bounds `[-1.0, 1.0]` in `native/src/coords.rs`.
  2. Implement bidirectional conversion functions: `pixel_to_world(px, py, w, h, cam_x, cam_y)` and `world_to_pixel(...)`.
  3. Write unit tests in `native/src/coords.rs` verifying canvas corners, canvas center, camera offsets, and round-trip conversion.
  4. In `native/src/renderer.rs`, update `Renderer::render` to incorporate `game.camera_pos`:
     `let view = Mat4::from_translation(Vec3::new(-game.camera_pos.x, -game.camera_pos.y, 0.0));`
  5. In `app/lib/src/coords.dart` and `app/lib/main.dart`, remove the hardcoded perspective ratios (`11.0457/2`, `8.28427/2`) and replace with the canonical orthographic formula matching `coords.rs`.
  6. Add Dart unit tests in `app/test/app_e2e_test.dart` asserting that canvas center maps to `(camX, camY)` and bounds map to `[-1, 1]`.
- **Runnable & User-Accessible Verification:**
  - Run: `./rts check` and `cd native && cargo test --lib coords::`
  - Launch: `./rts dev linux`
  - Verification: Left-clicking any visible unit anywhere on the screen immediately highlights it in the inspector; dragging a marquee box encloses and selects all units inside it; right-clicking issues move orders to the exact clicked coordinates.

---

### Slice 2: 3-Faction Asymmetry & Tactical Combat Aggro (Micro Parity)
> **Parity Objective:** Implement the 3 benchmark factions (`Iron Vanguard`, `Crimson Swarm`, `Obsidian Order`) and unit archetypes (`UnitKind`) with distinct colors, asymmetric stats, and proximity pursuit AI.

- **Files Touched:**
  - Modify: `native/src/game.rs`
  - Modify: `native/src/api.rs` (`UnitBridge`, `spawn_unit_aligned`)
  - Modify: `app/lib/main.dart` (inspector, faction filters, spawn tools)
  - Test: `native/src/game.rs`
- **Subagent Instructions:**
  1. Define `Faction` enum (`Vanguard`, `Swarm`, `Obsidian`, `Neutral`) and `UnitKind` enum (`Commander`, `Worker`, `Infantry`, `Tower`, `Mine`) in `native/src/game.rs`.
  2. Implement `spawn_unit_archetype(&mut self, faction: Faction, kind: UnitKind, x: f32, y: f32) -> hecs::Entity`:
     - Vanguard Infantry: 100 HP, 10 dmg, speed 2.0, green.
     - Vanguard Commander: 160 HP, 14 dmg, speed 1.8, gold/green.
     - Vanguard Worker: 60 HP, 4 dmg, speed 2.2, gathering capabilities.
     - Swarm Infantry: 70 HP, 8 dmg, cooldown 0.8s, speed 2.4, crimson.
     - Obsidian Sentinel: 140 HP, 12 dmg, speed 1.6, purple.
     - Obsidian Tower: 220 HP, 14 dmg, range 0.55, stationary (speed 0.0), purple.
     - Gold Mine: 1000 gold, neutral resource.
  3. In `game.tick()`, implement intelligent faction aggro AI:
     - Non-player combat units scan for hostiles within aggro radius (Swarm = 0.75, Obsidian = 0.60).
     - Mobile units issue `FlowTarget` orders toward the nearest hostile.
     - Stationary towers do not chase, but prioritize targets in their 0.55 range.
  4. Expose faction and kind info on `UnitBridge` for Flutter UI.
  5. Write unit tests for faction stat differentials, swarm speed, tower immobility, and combat kill resolution.
- **Runnable & User-Accessible Verification:**
  - Run: `cd native && cargo test --lib`
  - Launch: `./rts dev linux`
  - Verification: Spawning Swarm units produces fast crimson attackers that chase Vanguard units; spawning an Obsidian Tower creates a fortified, high-range sentry.

---

### Slice 3: Worker Harvesting Loop & Resource Economy (Macro Parity)
> **Parity Objective:** Deliver an autonomous worker gathering and gold accumulation loop with mine depletion.

- **Files Touched:**
  - Modify: `native/src/game.rs` (`tick`, `move_selected`)
  - Modify: `native/src/api.rs` (`get_player_gold`, `set_player_gold`)
  - Modify: `app/lib/main.dart` (HUD status bar gold counter)
  - Test: `native/src/game.rs`
- **Subagent Instructions:**
  1. In `native/src/game.rs`, ensure that when a unit of kind `Worker` is right-clicked onto a `ResourceNode` (Gold Mine), it assigns the `Gatherer` component targeting the mine.
  2. In `game.tick()`, process active gatherers within harvesting distance (0.20) of their assigned mine:
     - Tick harvest cooldown (1.0s cycle).
     - Decrement mine `gold_remaining` by 10.
     - Increment `player_gold` by 10.
     - Despawn exhausted mines when `gold_remaining == 0`.
  3. Write unit tests in `native/src/game.rs` verifying worker gold harvesting over 180 ticks and mine despawning upon depletion.
  4. Ensure the Flutter status bar reflects real-time `player_gold` updates from the bridge.
- **Runnable & User-Accessible Verification:**
  - Run: `cd native && cargo test --lib`
  - Launch: `./rts dev linux`
  - Verification: Selecting a worker and right-clicking a gold mine causes the worker to travel to the mine; gold visibly increments every second on the HUD; depleted mines vanish.

---

### Slice 4: 3-Map Campaign Scenarios & Scene Persistence (Authoring & Modding Parity)
> **Parity Objective:** Author all 3 campaign missions, implement full `.rtsscene` JSON persistence (grid, elevation, units, factions, gold), and enable seamless mission loading.

- **Files Touched:**
  - Modify: `native/src/game.rs` (`save_scene`, `load_scene`, `load_campaign_mission`)
  - Modify: `native/src/api.rs` (`save_scene`, `load_scene`, `load_mission`)
  - Modify: `app/lib/main.dart` (Mission Selector dropdown, Save/Load Map Package)
  - Create: `projects/default_project/campaign.json`
  - Test: `native/src/game.rs`
- **Subagent Instructions:**
  1. Add `serde_json` to `native/Cargo.toml`.
  2. Implement `load_campaign_mission(index: usize)`:
     - Index 0: **Mission 1 (Siege of Iron Pass)**: Vanguard vs Swarm.
     - Index 1: **Mission 2 (The Obsidian Spires)**: Vanguard vs Obsidian Order with 3 Guardian Towers.
     - Index 2: **Mission 3 (Convergence at Crucible Vale)**: 3-way showdown against both Swarm and Obsidian forces.
  3. Implement `save_scene(&self) -> String` and `load_scene(&mut self, json: &str) -> bool`, fully preserving `Faction` and `UnitKind`.
  4. Author `projects/default_project/campaign.json` referencing all 3 missions.
  5. Add Rust round-trip tests verifying all 3 missions load with valid initial setups, factions, and gold balances.
- **Runnable & User-Accessible Verification:**
  - Run: `cd native && cargo test --lib`
  - Launch: `./rts dev linux`
  - Verification: Using the Scenario dropdown in Flutter Studio lets you switch between all 3 campaign missions; editing and clicking "Save Map Package" saves the full scene to `.rtsscene`.

---

### Slice 5: Standalone Game Runtime & Campaign Progression Shell (Publishing Parity)
> **Parity Objective:** Build a clean standalone campaign player shell that handles mission transitions ("Next Mission" on Victory) and terminates in Campaign Victory.

- **Files Touched:**
  - Modify: `app/lib/main.dart` (`MyApp`, `RtsStudioView`, campaign flow)
  - Modify: `tools/rts-cli/main.go` (`pkg`, `dev`)
  - Test: `app/test/app_e2e_test.dart`
- **Subagent Instructions:**
  1. In `app/lib/main.dart`, pass `isEditor: mode != 'game'` into `RtsStudioView`.
  2. In `MODE=game`:
     - Hide all editor toolbars, palettes, logs, and inspectors.
     - Display a streamlined RTS Game HUD: Mission Title, Objective Banner, Gold Counter, Unit Counter, Minimap.
     - When a mission ends in Victory, show a "Mission Complete" modal with a **"Proceed to Next Mission"** button (or auto-advancing after 3 seconds).
     - When Mission 3 is completed, display the final **"Campaign Victory: The Vale is Secured!"** screen.
     - If defeated, offer a "Retry Mission" button.
  3. In `tools/rts-cli/main.go`, update `pkg()` to pass `--dart-define=MODE=game`.
  4. Write Flutter widget tests asserting campaign flow and standalone HUD visibility.
- **Runnable & User-Accessible Verification:**
  - Run: `./rts dev linux game`
  - Verification: Standalone game launches directly into Mission 1 with no editor chrome; completing Mission 1 prompts progression to Mission 2, then Mission 3.

---

### Slice 6: Battlefield Presentation & Tactical Feedback (Polish Parity)
> **Parity Objective:** Deliver visual depth sorting, circular faction selection rings, overhead health bars, and match pause on victory/defeat.

- **Files Touched:**
  - Modify: `native/src/shader.wgsl` (circular selection ring shader)
  - Modify: `native/src/renderer.rs` (Depth buffer attachment, health bar billboards)
  - Modify: `native/src/game.rs` (`check_game_status`)
  - Modify: `app/lib/main.dart`
  - Test: `native/src/game.rs`
- **Subagent Instructions:**
  1. In `native/src/renderer.rs`, add a `Depth32Float` attachment to ensure units, terrain slopes, and rings depth-test cleanly without artifacting.
  2. In `native/src/shader.wgsl`, implement circular selection ring rendering with fragment discards.
  3. In `native/src/renderer.rs`, render an overhead billboard quad above damaged units with width scaled to `hp / max_hp` and colored by alliance.
  4. In `native/src/game.rs`, refine win/loss rules:
     - Victory: Hostiles remaining == 0 && Player combatants > 0.
     - Defeat: Player combatants == 0 && Hostiles remaining > 0.
  5. Pause the simulation loop on match resolution.
- **Runnable & User-Accessible Verification:**
  - Run: `cd native && cargo test --lib`
  - Launch: `./rts dev linux`
  - Verification: Units display crisp circular rings; damaged units have dynamic health bars; match pauses upon victory or defeat.

---

### Slice 7: Automated E2E 3-Map Campaign Test & Demo Script
> **Parity Objective:** Create an automated, challenging, winnable end-to-end campaign playthrough test verifying progression across all 3 maps and factions, plus a human evaluation demo script.

- **Files Touched:**
  - Modify/Create: `native/tests/campaign_e2e_test.rs` (or in `game.rs` integration suite)
  - Modify: `app/test/app_e2e_test.dart`
  - Create: `docs/plans/poc-demo-script.md`
- **Subagent Instructions:**
  1. In `native/tests/campaign_e2e_test.rs`, write `test_demo_campaign_full_playthrough()`:
     - **Mission 1:** Load Mission 1. Dispatch workers to mine. Marshal Vanguard infantry and Commander to hold pass. Repel Crimson Swarm assault waves. Advance into Swarm base and destroy hive. Assert `GameStatus::Victory`.
     - **Mission 2:** Advance to Mission 2. Harvest eastern mine. Focus fire on Obsidian Guardian Towers with Commander tanking. Eliminate Obsidian Sentinels. Assert `GameStatus::Victory`.
     - **Mission 3:** Advance to Mission 3. Defend Vanguard base against simultaneous Swarm flanking and Obsidian assaults. Manage economic scaling and strategic army splitting. Execute winnable but difficult tactical victory over both factions. Assert final Campaign Victory.
  2. Verify that naive/idle play loses (confirming the campaign is genuinely difficult), but proper tactical micro/macro wins.
  3. Update `docs/plans/poc-demo-script.md` with complete 3-minute human evaluation instructions.
- **Runnable & User-Accessible Verification:**
  - Run: `./rts test`
  - Run: `./rts check`
  - Verification: The complete test harness passes 100%, proving that all 3 factions, 3 maps, and the entire campaign loop are fully functional and winnable.

---

## Next Action
Once you confirm this updated plan, we can begin execution with **Slice 1 (Viewport & Interaction Parity)**.
