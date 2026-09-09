# Quick-RTS: Soul Document & Platform Manifesto

> **"The spiritual modern successor to the Warcraft III World Editor and Battle.net Custom Games ecosystem—built for the next generation of RTS creators."**

---

## 1. The Vision & Purpose

**Quick-RTS** is not merely an RTS game, nor is it just another game engine. It is a **complete RTS Designer and Publishing Platform** designed to democratize real-time strategy game development.

In the golden era of real-time strategy, *StarCraft* (StarEdit) and *WarCraft III* (World Editor) unleashed unprecedented creativity. Entire genres—from Tower Defense (TD) and Auto-Chess to the modern MOBA (*Defense of the Ancients*)—were born from accessible authoring tools built on top of a rock-solid, deterministic RTS simulation foundation.

Quick-RTS revives that creative renaissance for the modern multiplatform era:
- **For Designers & Creators:** A visual, intuitive Studio for authoring maps, sculpting terrain, defining custom units, scripting multi-mission campaigns, and playtesting instantly in a unified workspace.
- **For Players:** A lightweight, high-performance, cross-platform runtime that plays custom skirmishes, multi-map campaigns, and community mods with zero friction on Desktop, Web, and Mobile.
- **For the Community:** A standardized packaging and publishing pipeline where campaigns and game mods are self-contained, shareable, and instantly distributable.

---

## 2. Core Pillars

```
+-------------------------------------------------------------------------+
|                          QUICK-RTS PLATFORM                             |
+------------------------------------+------------------------------------+
|          THE DESIGNER              |          THE SIMULATION            |
|       (Flutter / Dart UI)          |        (Rust / WGPU Native)        |
|  - World & Terrain Sculpting       |  - Deterministic ECS (hecs)        |
|  - Unit & Faction Object Database  |  - Flow Field & Navigation Grids   |
|  - Campaign & Mission Sequencer    |  - Spatial Partitioning & Collision|
|  - Visual Trigger & Event Logic    |  - Offscreen WGPU 3D Renderer      |
|  - Project & Asset Management      |  - Lockstep Checksum Engine        |
+------------------------------------+------------------------------------+
|                         THE PUBLISHING SUITE                            |
|             (Cross-Platform Packaging & Distribution)                   |
|  - Self-Contained Campaign Bundles (.rtsproj, .rtsscene)                |
|  - Standalone Game Runtime Player (MODE=game)                           |
|  - Multi-Mission Progression & Victory Hand-off                         |
|  - Web (WASM/WebGPU) and Desktop (Native Linux/macOS/Windows) Targets   |
+-------------------------------------------------------------------------+
```

### Pillar I: The Rust Simulation Engine (Deterministic & Blazing Fast)
All simulation state, spatial queries, pathfinding, and hardware rendering live in pure, high-performance Rust (`native/`).
- **Fixed-Timestep Simulation:** Strict 60 Hz simulation loop guaranteed to be deterministic across platforms.
- **Scalable Pathfinding:** Grid-based flow fields (BFS integration + vector field) enabling hundreds of units to navigate simultaneously without frame drops.
- **State Checksumming & Snapshots:** Real-time state hashing and bincode serialization for replay recording, state rewind, and lockstep multiplayer netcode.
- **Multi-Backend 3D Renderer:** WGPU pipeline targeting modern graphics backends (Vulkan, Metal, OpenGL, WebGPU).

### Pillar II: The Flutter Designer Studio (Expressive & Creator-First)
All authoring tools, HUDs, inspectors, and menus are built in Flutter (`app/`).
- **Instant Playtest Loop:** Seamless switching between edit mode and live playtest in under a single frame without scene reloading.
- **Terrain Sculpting & Heightmaps:** Brush-based height alteration, obstacle painting, and pass creation.
- **Object & Faction Editor:** Visual inspection and tuning of unit stats (HP, attack range, cooldowns, movement speed, factions, roles).
- **Campaign Sequencer:** Tooling to arrange scenes into linear or branching multi-map campaign packages.
- **Asset Library:** Integrated management of 3D models (glTF), textures, icons, and audio.

### Pillar III: The Publishing & Modding Platform (Distribute Anywhere)
- **Self-Contained Mod/Campaign Packages:** Multi-map campaigns, scenarios, terrain, unit definitions, and scripts packaged into clean, portable files.
- **Two First-Class Runtime Profiles:**
  - `editor`: Full Studio workspace for authors (palette, inspector, scene hierarchy, campaign sequencer, debug logs, simulation controls).
  - `game`: Stripped-down, minimal-overhead standalone player shell executing campaigns seamlessly (mission briefing -> gameplay -> victory -> next map -> campaign victory).
- **Cross-Platform Target Matrix:** First-class compilation to Native Desktop (Linux/Windows/macOS) and Web (WASM/WebGPU/WebGL).

---

## 3. The 3 Benchmark Factions & Asymmetry Standard

To prove the platform's multi-faction architecture, Quick-RTS implements three distinct factions with authentic tactical asymmetry:

1. **The Iron Vanguard (Player / Terran-like Alliance):**
   - *Identity:* High-tech, disciplined expeditionary force.
   - *Signature Mechanics:* Resilient Commander hero unit with high survivability and command presence; versatile standard Infantry; high-efficiency Harvester Workers.
   - *Visual Signature:* Emerald / Teal aesthetic.

2. **The Crimson Swarm (Hostile Faction 1 / Zerg-like Brood):**
   - *Identity:* Fast, relentless biological swarm.
   - *Signature Mechanics:* High movement speed (2.4+), lower individual health, rapid attack cooldowns, aggressive auto-aggro swarming and flanking behavior.
   - *Visual Signature:* Crimson / Vermilion aesthetic.

3. **The Obsidian Order (Hostile Faction 2 / Protoss/Undead-like Cyber-Constructs):**
   - *Identity:* Heavy, crystalline, technologically superior defense network.
   - *Signature Mechanics:* High armor and hit points; long-range static Guardian Towers (range 0.55); devastating single-target kinetic strikes; deliberate, stoic advance.
   - *Visual Signature:* Obsidian / Amethyst aesthetic.

---

## 4. The Showcase 3-Map Demo Campaign

The benchmark for POC completion is an authorable, exportable, and fully playable **3-Mission Campaign** that tests the player's micro, macro, and tactical decision-making against all three factions:

* **Mission 1: Siege of Iron Pass (Vanguard vs. Crimson Swarm)**
  - *Objective:* Establish a mining perimeter at the southern pass, train/marshal infantry, and repel aggressive Crimson Swarm assault waves pushing through the narrow mountain chokepoint.
  - *Lesson:* Basic navigation, worker economy, and chokepoint defense.

* **Mission 2: The Obsidian Spires (Vanguard vs. Obsidian Order)**
  - *Objective:* Infiltrate a fortified plateau dominated by Obsidian Guardian Towers and heavy defenders. Requires flanking, multi-node resource gathering, and focused fire.
  - *Lesson:* Range management, static defense cracking, and economic expansion.

* **Mission 3: Convergence at Crucible Vale (Vanguard vs. Swarm & Obsidian Order)**
  - *Objective:* A climactic three-way battlefield. The Vanguard must balance defense against relentless Swarm flanking while simultaneously dismantling the entrenched Obsidian base.
  - *Challenge:* Winnable but demanding; tests worker management under pressure, hero survivability, and split-front combat.

---

## 5. Platform Tenets & Architecture Mandates

1. **Separation of Concerns:**
   - Simulation state, math, and rendering are strictly confined to `native/`.
   - User interaction, UI widgets, tooling palettes, and campaign management live in `app/`.
   - The two communicate exclusively through `flutter_rust_bridge` (FRB) FFI/WASM boundaries.

2. **Absolute Determinism:**
   - Two runs with the same input stream must yield identical checksums at every tick.
   - Simulation logic must avoid non-deterministic float ordering, unsorted hashmap iterations, or platform-dependent random seeds.

3. **Data-Driven Game Design:**
   - Units, factions, missions, and campaigns must be defined via serializable schemas (JSON/Bincode) authored in the Studio.
   - Anyone should be able to create a new faction or campaign without recompiling the Rust engine.

4. **Zero-Friction Ergonomics:**
   - Clicking what you see on the screen must select what you see.
   - Screen-to-world coordinate projections, camera translations, and viewport transforms must adhere to a single unified contract between Dart and Rust.

5. **Every Slice Deployable & Verified:**
   - No dead code or placeholder shims. Every milestone must be compilable, test-covered, and immediately runnable via `./rts dev` or `./rts dev linux game`.
