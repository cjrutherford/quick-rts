# Quick-RTS: Proof-of-Concept Demo & Evaluation Script

This document provides a guided 3-minute evaluation walkthrough demonstrating that Quick-RTS satisfies the requirements of a **StarCraft/WarCraft-inspired RTS designer and publishing platform**.

---

## 1. Quick Verification & Test Execution

Run the complete diagnostic suite to verify determinism, multi-resource harvesting, asymmetric factions, and campaign battle simulation:

```bash
# Diagnostic analysis across Rust, FRB Bridge, and Flutter
./rts check

# Full automated test suite (18 Rust unit/sim tests + 8 Flutter integration tests)
./rts test
```

Expected Result: **100% passing tests** across both native ECS and Flutter UI layers.

---

## 2. 3-Map Asymmetric Campaign Walkthrough

Launch the standalone game runtime:
```bash
./rts dev linux game
```

### Mission 1: The Siege of Iron Pass
- **Enemy Faction:** Crimson Swarm (Zerg-like: fast, low HP, swarming melee strikers).
- **Player Assets:** Iron Vanguard infantry, Commander, and Construction Workers.
- **Resource Objectives:** Gold Mining (10 gold/cycle).
- **Tactical Loop:**
  1. Box-select workers and right-click the amber Gold Mine to begin steady resource accumulation.
  2. Select the Vanguard strike force and position them at the northern choke point.
  3. Crimson Swarm waves automatically acquire targets via 60 Hz proximity aggro and navigate toward the Vanguard line using precomputed Dijkstra flow fields.
  4. Repel the assault wave, advance into the Swarm base, and eradicate the Hive structure.
  5. Upon wiping out the Swarm forces, the **"VICTORY - SECTOR CLEARED!"** banner appears with the **"PROCEED TO MISSION 2"** action button.

### Mission 2: The Obsidian Spires
- **Enemy Faction:** Obsidian Order (Protoss-like: high shield/HP, devastating ranged towers).
- **Player Assets:** Reinforced Vanguard infantry with field Commander.
- **Resource Objectives:** Dual Economy — Gold Mine + Cyan Aether Rift (yielding 5 Aether/cycle).
- **Tactical Loop:**
  1. Assign split worker teams to harvest both Gold and Aether simultaneously to fund defensive reinforcements.
  2. Lead the assault on the Obsidian ridge using the high-HP Commander to draw turret fire.
  3. Flank and eliminate the Obsidian Sentinels before their plasma cannons break Vanguard formations.
  4. Upon victory, click **"PROCEED TO MISSION 3"**.

### Mission 3: Convergence at Crucible Vale
- **Enemy Factions:** **Simultaneous 3-Faction Clash** — Crimson Swarm flanking from the west while Obsidian Order fortifies the eastern plateau.
- **Player Assets:** Full Vanguard contingent defending the central valley.
- **Tactical Loop:**
  1. Rapidly mobilize dual-resource harvesting (Gold + Aether).
  2. The Swarm initiates rapid aggro flanks while Obsidian Sentinels advance with heavy artillery.
  3. Micro Vanguard units: focus fire priority targets, keep workers protected, and execute combined-arms pushes against both enemy outposts.
  4. Secure victory over both hostile factions to achieve **"CAMPAIGN VICTORY - THE VALE IS SECURED!"**.

---

## 3. RTS Designer & World Editor Walkthrough

Launch the Studio Editor:
```bash
./rts dev linux editor
```

### Key Designer Capabilities:
1. **Multi-Resource Spawning:**
   - Click **"Gold Mine"** in the toolbar and click on the map to spawn amber Gold deposits (1000 gold capacity).
   - Click **"Aether Rift"** and place cyan Aether nodes (500 aether capacity).
2. **Terrain & Obstacle Sculpting:**
   - Select **"Raise Terrain"** or **"Lower Terrain"** to sculpt elevation contours affecting unit line-of-sight and movement.
   - Select **"Paint Wall"** to draw unwalkable obstacle geometry; notice how unit pathfinding immediately routes around new walls using dynamic flow field recalculation.
3. **Scenario & Campaign Switching:**
   - Use the **SCENARIO** dropdown in the top toolbar to switch between *Mission 1: Siege of Iron Pass*, *Mission 2: The Obsidian Spires*, and *Mission 3: Crucible Vale*.
4. **Scene File Serialization (.rtsscene):**
   - Click **"SAVE SCENE"** in the toolbar. The full game state (units, positions, elevations, player gold, player aether) is serialized to disk in `.rtsscene` JSON format under `projects/default_project/scenes/`.
   - Edit the terrain, then click **"LOAD SCENE"** to restore the state with 100% fidelity.
5. **Publishing Standalone Games:**
   - Click **"PUBLISH GAME"** or run `./rts pkg linux game` to package a clean standalone binary containing the compiled simulation and custom map.

---

## 4. Verification Checklist

- [x] **Canonical Coordinate Math:** Orthographic screen-to-world mapping (`[-1.0, 1.0]`) synchronized across Rust WGPU renderer and Flutter gesture layers.
- [x] **3 Asymmetric Factions:** Iron Vanguard (Balanced/Human), Crimson Swarm (Swarm/Biomass), Obsidian Order (High-tech/Shielded).
- [x] **Dual Resource System:** Gold Mining and Aether Harvesting with active worker collection states.
- [x] **Autonomous Proximity Aggro:** Units autonomously detect, pursue, and engage enemies via flow fields.
- [x] **3-Mission Campaign:** Challenging and winnable playthrough against all 3 factions.
- [x] **Dual Distribution Modes:** Studio Editor (`MODE=editor`) and standalone Player (`MODE=game`).
- [x] **Automated Regression Suite:** 18 native unit tests and 8 Flutter integration tests passing.
