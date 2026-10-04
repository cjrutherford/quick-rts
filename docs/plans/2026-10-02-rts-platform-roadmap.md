# Quick-RTS Platform Roadmap

**Date:** 2026-10-02
**Status:** Proposed. Companion to `2026-10-02-production-readiness-plan.md` (the game), which this document supersedes the "Slice 9" placeholder in.
**Scope:** Everything required to turn Quick-RTS from *a game that happens to be editable* into *a platform other people author on*.

---

## 0. Relationship to the game plan

The game plan and this plan are one program, sequenced.

The game is **Platform Vertical #1**: the first piece of content authored with platform tooling, and the first thing that forces the platform architecture to be real rather than aspirational. Every platform requirement below is either built directly by the game slices or becomes load-bearing because of them.

This is not a courtesy framing — it is the only version of this plan that survives contact with a schedule. A platform built after the game, with no content to validate it, will be a well-architected editor that authors nothing interesting.

```
GAME PHASE  (production-readiness-plan.md)
  S1 renderer      ─┐
  S2 one engine    ─┤
  S3 split monolith├──► builds the platform's substrate:
  S4 economy       ─┤   • working renderer + asset pipeline substrate
  S5 camera/orders ─┤   • data-driven content schema (S6)
  S6 .rtsmission   ─┤   • real stat data instead of a match arm (S4)
  S7 persistence   ─┤   • component architecture (S3)
  S8 CI/perf       ─┘   • determinism guarantees (S8)
                              │
                              ▼
PLATFORM PHASE  (this document)  P0–P9
```

**The single most important consequence:** the game phase must not hardcode anything the platform will need to be data. See §7, "Obligations the game phase must honour." If `2026-10-02-production-readiness-plan.md` Slice 6 lands missions as a Rust `match`, the platform is dead on arrival, and that is cheap to prevent now and expensive to unpick later.

---

## 1. "Platform" means three different products. Pick one.

SOUL.md uses the word for all three. They have wildly different costs and should not be bundled.

| Candidate | Description | Honest cost |
|---|---|---|
| **P-A. Authoring tool** | A Studio for making maps, units, and campaigns; a runtime that plays them. Mods distributed as files. | 12–18 months |
| **P-B. Content platform** | P-A plus a hosted registry, discovery, ratings, versioning, accounts, and a curated workshop. | 24–36 months |
| **P-C. Multiplayer service** | P-A plus lockstep multiplayer, matchmaking, ladder, replays. | +12–18 months, and gated on real determinism |

**Decision: P-A first, P-C opportunistically, P-B last and only if P-A produces outside authors.** P-B is a business, not a feature set, and it should not be on the roadmap until there is a corpus of user content to distribute. Recommending against P-B for now is not caution — it is the correct sequencing; a workshop with ten maps is worse than no workshop.

---

## 2. Why this could win, and why previous attempts failed

This section exists because platform roadmaps are usually wish lists, and the honest reasons previous "modern WC3 editor" projects died are knowable.

**What is genuinely available now that was not in 2010:**

- The WC3 and StarEdit ecosystems are effectively frozen on 32-bit-era native toolchains. There is a large population of creators who want to author RTS content and cannot bring themselves to install a 20-year-old editor.
- Browser-based authoring is now practical where it was not.
- Cross-platform distribution (Windows, macOS, Linux, web, mobile) removes the platform tax that made WC3 mods Windows-only.
- The economics of a small focused studio/team favour a narrow, good tool over a general engine.

**Why attempts fail — the actual pattern:**

1. **The tooling never catches up with the players.** The game is fun enough to have players and the editor is not good enough to have creators. This is the most common failure and it is why the editor must be a first-class product, not a debug panel bolted onto the game.
2. **The editor is designed for the author's mental model, not the creator's.** WC3's trigger editor is famously powerful and famously hostile. Making something *capable* is not the same as making something *learnable*.
3. **Content authoring outruns content quality.** If the tool makes it trivial to publish mediocre junk, reputation collapses. WC3 survived this by gatekeeping; a modern platform has no equivalent.
4. **Scope.** Every one of these projects dies of ambition rather than of a specific hard technical problem.

**The credible positioning:** *the modern, cross-platform RTS editor that assumes you already know what an RTS is.* Not a Unity alternative, not a general engine — a narrow tool with excellent defaults for RTS content, that a WC3 veteran can be productive in within an hour and that runs in a browser. Narrow beats broad.

**Kill criterion for the platform phase:** if 3 creators cannot each author and publish a complete mission without developer help, the editor is not a platform and the model is wrong. Instrument this from the first external author.

---

## 3. Decisions that must be locked before content formats freeze

These four are **forcing constraints**. Each one invalidates work done in the wrong order, so each must be decided deliberately during P0, not discovered in P6.

### D1. Scripting and sandboxing model

If authors write scripts, those scripts execute in your engine. This is the platform's largest security and architectural liability, and it is not deferrable because it constrains the content schema, the runtime, and the distribution format simultaneously.

Candidates:

| Option | Upside | Downside |
|---|---|---|
| **Embedded Lua** | Small, fast, enormous existing author base, easy to sandbox with a curated API surface | Weak typing, host must expose everything, slower to get right |
| **Own DSL + interpreter** | Full control over the API surface, best possible error messages, easiest to sandbox | You are writing a language; years of work |
| **WASM sandbox** | Excellent isolation, reuses the toolchain, no new language | Authoring UX is poor without a visual layer, WASM toolchain barrier for creators |
| **No scripting; data-driven triggers only** | Zero security surface, no language to build, ships fastest | Hard ceiling on expressiveness — probably disqualifying for the WC3 comparison |

**Recommendation:** a **visual trigger graph that compiles to a restricted instruction set**, plus a sandboxed Lua escape hatch for advanced authors. This is the WC3 model, which is battle-tested, and it means the visual layer is the primary authoring experience rather than an afterthought bolted onto a text language. Deciding this late is the single most likely way to lose a year.

### D2. Editor host: desktop, web, or both

Desktop-only (WC3's choice) is dramatically easier: real filesystem, precise input, no browser limits, `wgpu` performance. Web-only is the distribution play but costs you file access, performance headroom, and numeric precision in a 2D grid editor.

**Recommendation:** **desktop-first, web runtime.** Author on desktop; players run anywhere, including web. Revisit a web editor only if creators demonstrably want browser authoring over desktop. Designing for a web editor you never build means crippling the desktop one.

### D3. Content schema ownership and versioning

Who defines the unit stat block, and what happens to a `.rtsproj` authored in 2027 when the schema has moved?

**Recommendation:** a **versioned, migration-capable schema owned by the engine, with a stable identity for each definition.** Content references definitions by stable ID, not by index or name, so a schema migration cannot silently re-point a mission's units. The engine owns a migration chain; the Studio always writes current-version content and offers to migrate older content on open. `2026-10-02-production-readiness-plan.md` Slice 7 already owes you the versioning substrate — extend it here rather than replacing it.

### D4. Determinism guarantee level

SOUL.md §5.2 claims cross-platform determinism and lockstep netcode. The simulation is `f32` throughout. Same-machine, same-binary determinism is achievable and testable; **cross-platform** determinism with `f32` is not, without fixed-point math or a substantial refactor.

**Recommendation:** state the guarantee you can actually keep — *"identical results on the same platform and build; verified by checksum tests"* — and treat cross-platform lockstep as a separate research project gated on evidence it is needed. Do not advertise a guarantee you cannot test.

---

## 4. The content model

The heart of the platform. This is what makes content authorable without recompiling, which SOUL.md §5.3 promises and the current codebase does 0% of.

Every definition is **data in a versioned file**, referenced by stable ID. Nothing gameplay-relevant is a Rust `match` arm. The current `spawn_unit_archetype` is a 90-line match over `(Faction, UnitKind)` tuples with stat tuples inline — that entire function becomes data.

```
.rtsproj                        project: content list, metadata, schema version
  units/
    vanguard_commander.rtsunit      definition (not an instance)
    crimson_swarmling.rtsunit
    obsidian_tower.rtsunit
    ...
  factions/
    vanguard.rtsfaction             player slots, color, relations matrix
  scenes/
    m01_iron_pass.rtsscene          terrain, placed instances, triggers, camera
    m02_obsidian_spires.rtsscene
  campaigns/
    iron_campaign.rtscampaign       ordered or branching mission graph
  triggers/
    shared.rtstrigger               reusable trigger graph fragments
  assets/
    models/, textures/, audio/
```

A **unit definition** carries stats, a model binding, an ability list, and role tags — every field SOUL.md Pillar II names explicitly and the current inspector exposes two of:

```
kind, faction, role            commander / worker / infantry / structure / support
hp, armor, shield
speed, turn_rate
damage, attack_range, attack_cooldown, damage_type
abilities[]                   attack, gather, build, rally, heal, ...
sight_range, aggro_profile
model, scale, selection_sound
```

An **instance** in a scene references a definition by ID and carries only placement data (position, rotation, owner, triggers). Changing the Vanguard commander rebalances every mission that used it — which is the whole point of an object database, and is what makes WC3 mods composable.

**Ability system.** Combat is currently hardcoded in `GameState::tick`. A platform needs abilities as data with a resolved event pipeline (cast → effect → damage). This is a genuine rewrite of the combat step, not an extension, and it is the largest single engineering item in the platform phase. Budget it accordingly.

**Prefab / stamp system.** WC3's most valuable authoring feature: save a selection as a reusable stamped object. A creator who has built a working defensive formation must be able to stamp it. This is cheap to build and disproportionately valuable to creators — do not skip it.

---

## 5. Platform slices

Rough engineering weeks for a small team. Every slice is gated on the previous.

---

### P0. Lock the decisions (§3) and stand up the platform skeleton

Choose D1–D4 in writing. Create `docs/platform/` holding the schema RFCs. Move the current `spawn_unit_archetype` match into `native/src/content/units.rs` as **literal JSON/TOML authored unit definitions loaded at startup**, with the existing unit tests as regression protection. Nothing else in the platform is possible while unit stats are code.

**Exit:** a new unit can be added by dropping a file into a content directory and editing a scene to reference it. No recompilation. A test asserts a JSON-defined unit matches the stats the old hardcoded path produced.

---

### P1. Authoring substrate — terrain, selection, transform, undo

The tier-1 primitives every editor needs and the current editor lacks entirely.

1. **Undo/redo.** Currently zero. This is table stakes for any authoring tool and it is architecturally constraining: it forces a command pattern across terrain edits, object transforms, property changes, and trigger edits. Design it early and apply it uniformly. Retrofitting undo into a tool that was not built for it is one of the classic editor-death spirals.
2. **Terrain.** Real heightmap resolution (target 256×256, not 20×20), smooth sculpt brushes, multi-channel texture painting, ramps/portals between elevation bands, passability derived from slope rather than painted by hand. The current elevation field affects nothing in the simulation — this fixes that.
3. **Selection and transform.** Box select with union/subtract modes, move, rotate, scale, grid and angle snapping, multi-object transforms. Current placement is axis-aligned 2D only.
4. **Layers and groups.** Named groups, visibility, lock, and selection filtering.
5. **Undo must cover all of the above** before this slice exits.

**Exit:** an author can sculpt a heightmap, paint it, place and transform objects, and undo every action in the session.

---

### P2. Content model and file formats

`§4` schemas implemented end to end: units, factions, scenes, campaigns, prefabs. Versioned with migrations. Stable ID references. Author-facing validation with **specific, actionable error messages** — "entity 41 references unit_id `vanguard_cmmdr`, which does not exist in this project" beats a stack trace, and this is where the WC3-trigger-editor lesson gets applied deliberately.

**Exit:** a complete mission round-trips through save/load/migrate with byte-stable identity; invalid content fails validation with located, human-readable errors.

---

### P3. Trigger system

The defining capability of a WC3-class platform. Data-first, with the visual graph as the primary UX per D1.

1. Trigger graph model: events → conditions → actions, with sequencing, loops, locals, and variable scoping.
2. Visual editor: nodes, wires, typed ports, inline validation, live preview of a trigger's effect on a paused scene.
3. Compile to the restricted instruction set from D1. No arbitrary host access.
4. Reusable fragments (the `.rtstrigger` files in §4).
5. Sandboxed Lua escape hatch with a curated, documented API.

This slice makes missions like Mission 1's *reinforcement waves* authorable rather than hardcoded — which retroactively makes the game phase's Slice 6 far more valuable, and is why P3 matters more than it first appears.

**Exit:** an author builds a timed reinforcement wave, a conditional victory trigger, and a custom ability effect — with no code.

---

### P4. Ability and simulation extensibility

The combat rewrite. Hardcoded combat in `GameState::tick` becomes a resolved ability pipeline. Buffs, status effects, damage types and armor, a tech tree, and research. Determinism preserved and tested throughout — this is the slice most likely to break checksum stability, so the property-based tests from game-phase S8 become a hard gate, not a nice-to-have.

**Exit:** an author creates a new ability with a novel effect and the checksum tests still pass.

---

### P5. Runtime and mod distribution

1. Standalone player loads arbitrary user packages with no editor present.
2. **Security.** A mod package is untrusted input. Sandboxed per D1, signed or at minimum capability-restricted, with a documented threat model. Treat loading a stranger's mod as equivalent to loading a stranger's file — because it is.
3. Package format: self-contained, versioned, verifiable. A mod must not be able to read the user's filesystem or network.
4. Content directory with a documented layout, plus an in-game browser over local packages.

**Exit:** a mod authored by someone with no access to this repository loads and plays correctly in a clean-room install.

---

### P6. Campaign authoring and runtime UX

Campaign sequencer in the Studio: arrange scenes into linear or branching graphs, define unlock conditions and carry-over state. Runtime: briefing → play → results → next mission, with save/resume. Real briefing and results screens, which SOUL.md promises and the current build does not have.

**Exit:** a branching campaign is authored and completed end to end without code.

---

### P7. Replays, saves, and time travel

The checksum and snapshot primitives already exist in Rust and are genuinely good. Turn them into a product: replay recording/playback, save/resume at any point, and rewind. Deterministic replay of arbitrary user content is a real differentiator and is only possible because the engine was built deterministic from the start — this is the strongest technical asset the platform has.

**Exit:** a recorded match of a user-authored mission replays to an identical checksum on a different machine running the same build.

---

### P8. Editor UX to creator-grade

The failure mode from §2 is tooling quality, so budget for it honestly rather than treating it as polish.

Onboarding and a real first-run experience; a documented tutorial mission; searchable, cross-referenced authoring docs; undo history browser; find-and-replace across a project; live validation panel; consistent keyboard shortcuts throughout; performance at target project sizes.

**Exit:** a creator with RTS knowledge but no prior experience in this tool authors a complete mission in under two hours. That is the platform's actual acceptance test.

---

### P9. Multiplayer and services — gated, not scheduled

Do not begin on a date. Begin on evidence.

- **Multiplayer** is gated on P4 landing without determinism regressions and on someone actually asking for it. Lockstep over the existing checksum model is plausible; rollback is a much larger project. Note that D4 means the guarantee is same-build, so matchmaking must pin builds.
- **Registry, accounts, ratings, comments** are gated on P5 producing outside content. A workshop is only worth building once there is a corpus, and it introduces moderation, moderation tooling, and abuse handling — an ongoing operational cost, not a feature.

---

## 6. Platform gates

| Gate | Condition | Slices |
|---|---|---|
| **Data-driven core** | Units, factions, and scenes are pure data; adding one needs no recompile | P0–P2 |
| **Authoring complete** | Terrain, transform, undo, triggers, abilities — all authorable by a third party | P1–P4 |
| **Distribution** | A mod from an unknown author loads and plays in a clean room, safely | P5–P6 |
| **Creator-validated** | 3 external creators each publish a complete mission unaided | P7–P8 |
| **Platform** | Sustained outside authoring, and a clear demand signal for the next tier | P8 |
| **Service** | Evidence of demand for multiplayer or a hosted registry | P9 |

---

## 7. Obligations the game phase must honour

These are the ways the currently-in-flight work could paint the platform into a corner. Each is a requirement on `2026-10-02-production-readiness-plan.md`.

| Obligation | Why | Lands in |
|---|---|---|
| **No gameplay logic in Rust `match` arms** | A unit stat in code is a unit stat the platform cannot expose. `spawn_unit_archetype`, `load_campaign_mission`, and `load_scenario`'s aliases all violate this. | Game S4, S6 → P0 |
| **Content referenced by stable ID** | Scenes must reference unit/faction definitions by ID so a rebalance propagates and a schema migration cannot silently re-point content. | Game S6 → P2 |
| **Content format versioned from day one** | Retrofitting versioning after creators have authored content means breaking their work. | Game S7 → P2 |
| **Renderer asset pipeline must be real** | `Mesh::from_gltf` is currently dead code, called only by a test that passes silently without a GPU adapter. An asset platform needs it wired into the render path. | Game S1 → P0/P5 |
| **Renderer must support many distinct meshes** | Everything is one pyramid today. The platform needs per-definition model binding and instanced draws. | Game S1 → P1 |
| **Undo/redo architecture must not be foreclosed** | Retrofitting undo is the classic editor-killer. The S3 component split should not scatter state so widely that a command pattern cannot be imposed later. | Game S3 → P1 |
| **Determinism tests must stay green** | Arbitrary user content must replay deterministically. Every gameplay rewrite must hold this line. | Game S8 → P4, P7 |
| **Remove the hardcoded 20×20 `MAP_SIZE`** | It is a compile-time constant threaded through the grid, flow field, A*, save format, and UI. Terrain resolution is a content concern in the platform model. | Game S5 → P1 |
| **One engine, not two** | A platform whose editor and runtime are different engines in different languages is not a platform. `web_fallback.dart` must not come back in any form. | Game S2 → all |

**If any of these is skipped during the game phase, note it explicitly rather than discovering it in P4.** Each is cheap to honour now and expensive to unpick.

---

## 8. Risks

**The platform vision may be the distraction.** The most likely failure is not technical — it is that this roadmap keeps the work pointed at an editor that ships in three years while the game, the thing that actually reaches people, stays unpolished. Re-read §0 and the game plan's §0 at every gate, and be willing to say the platform is later.

**Authoring UX is a skill, not a feature.** Whoever builds P1–P4 will almost certainly be an engineer optimising for the data model. The failure mode from §2 — technically capable, hostile to humans — is the default outcome unless creator-facing design gets real time and real creators get consulted from P1, not P8.

**Scripting security is genuinely hard.** D1 defers it; it cannot be avoided. A mod that can read the filesystem or make network calls is a liability for every user who loads a mod, and a moderation incident is existential for a platform's reputation.

**Undo, coordinate systems, and terrain resolution are deceptively expensive.** Each looks like a small feature and each rewrites large parts of the editor if built late. P1 is the longest slice in this plan for that reason.

**Nobody has asked for this.** The entire platform thesis rests on the assumption in §2 that there is a population of creators who want this tool. That is testable cheaply and early: find a dozen WC3/StarEdit creators, show them the game, and ask whether they would author with a modern version. A no is worth more than a year.

---

## 9. Immediate next actions

1. **Write the D1–D4 decisions into `docs/platform/decisions/`**, one short RFC each. Four short documents, and every later slice gets cheaper for them.
2. **Add the §7 obligations table to the game plan** so the game phase cannot quietly violate them.
3. **Run the creator-demand check from §8** — a dozen conversations, no code required. Do this *now*, not after the game ships, because a negative answer should change the plan while changing it is still cheap.
4. **Start P0's unit-definition extraction** as part of game Slice 4, so the platform's foundation is built by work the game needs anyway.