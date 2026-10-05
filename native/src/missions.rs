//! Data-driven missions (Slice 6).
//!
//! Missions used to be a `match mission_index { ... }` in `game.rs`, which meant
//! authoring one required editing and recompiling Rust. That contradicts the
//! promise that a new campaign can be added without touching the engine, so
//! missions are now documents: versioned JSON, embedded at build time, and
//! referenced by stable ID.
//!
//! Three things live in a mission file, and they are the three things a designer
//! actually wants to change:
//!
//! * **what is placed** — spawns and resource nodes,
//! * **what must happen** — objectives,
//! * **what happens over time** — triggers.
//!
//! Objectives are evaluated every tick by [ObjectiveState] rather than inferred
//! from "is the enemy count zero". Total annihilation as the default victory
//! condition is what made Mission 1 and Mission 3 the same mission with
//! different unit counts.
//!
//! ## Ordering
//!
//! Grid data in a mission is row-major (`index == y * size + x`), matching
//! [crate::game::map_grid_row_major], `save_map`, `save_scene` and the Dart
//! `MapGrid`. Mission files use the same rule as every other serialization
//! boundary, because the alternative is a mission that renders transposed.

use std::collections::{BTreeMap, BTreeSet};

use glam::Vec3;
use serde::Deserialize;

/// First byte of a `.rtsmission` payload. Bump when the shape changes
/// incompatibly and add a migration arm rather than silently reinterpreting old
/// files.
pub const MISSION_FORMAT: &str = "RTSMISSION1";

// ---------------------------------------------------------------------------
// Format
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct MissionFile {
    pub format: String,
    pub id: String,
    pub name: String,

    /// Shown on the briefing screen. Plain text; no markup.
    #[serde(default)]
    pub briefing: String,
    /// One line shown under the name.
    #[serde(default)]
    pub summary: String,

    #[serde(default)]
    pub player: PlayerResources,

    /// Terrain overrides. A mission only states what differs from "all
    /// walkable, flat", so a small mission file stays short.
    #[serde(default)]
    pub terrain: Terrain,

    #[serde(default)]
    pub spawns: Vec<Spawn>,
    #[serde(default)]
    pub resources: Vec<ResourcePlacement>,

    #[serde(default)]
    pub objectives: Vec<Objective>,
    #[serde(default)]
    pub triggers: Vec<Trigger>,

    /// The entity under escort: a unit that follows the player rather than
    /// acting on its own. At most one per mission, which is what "escort"
    /// means in every RTS that uses the word.
    #[serde(default)]
    pub escort: Option<Escort>,

    /// Mission ids that must be completed before this one unlocks.
    ///
    /// Explicit rather than inferred from catalogue order: a campaign that
    /// rearranges when someone inserts a mission would silently change its
    /// progression rules. Empty means the mission is available from the start.
    #[serde(default)]
    pub requires: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PlayerResources {
    #[serde(default = "default_gold")]
    pub gold: u32,
    #[serde(default = "default_aether")]
    pub aether: u32,
}

fn default_gold() -> u32 {
    300
}
fn default_aether() -> u32 {
    100
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Terrain {
    /// `true` marks an obstacle. Row-major, `size * size` entries.
    #[serde(default)]
    pub obstacles: Vec<bool>,
    /// Painted before obstacles.
    #[serde(default)]
    pub elevation_paint: Vec<Paint>,
    /// Surface water, painted after elevation so a pool settles into its basin.
    ///
    /// Optional and defaulting to empty, so an existing mission file with no
    /// water still loads -- the schema grew without invalidating what was
    /// authored against the old one.
    #[serde(default)]
    pub water_paint: Vec<Paint>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Paint {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub amount: f32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Spawn {
    pub def_id: String,
    pub x: f32,
    pub y: f32,
    /// How many of this unit. Absent means one.
    #[serde(default = "one")]
    pub count: u32,
    /// Spread copies around the point by this much, so a squad is not a
    /// single overlapping entity.
    #[serde(default)]
    pub spread: f32,
    /// Alliance override, for factions the content table does not imply.
    #[serde(default)]
    pub alliance: Option<u8>,
}

fn one() -> u32 {
    1
}

#[derive(Debug, Clone, Deserialize)]
pub struct ResourcePlacement {
    /// Which resource definition: `gold_mine` or `aether_rift`.
    pub def_id: String,
    pub x: f32,
    pub y: f32,
    #[serde(default = "default_mine")]
    pub amount: u32,
}

fn default_mine() -> u32 {
    1000
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Objective {
    /// Destroy every hostile unit. `allies` may be spared.
    Eliminate {
        label: String,
        #[serde(default)]
        alliances: Vec<u8>,
    },
    /// Keep every allied unit inside the rectangle for a duration.
    HoldZone {
        label: String,
        zone: Zone,
        seconds: f32,
    },
    /// Stay alive for a duration.
    Survive { label: String, seconds: f32 },
    /// Get a unit to a point.
    Reach {
        label: String,
        x: f32,
        y: f32,
        #[serde(default = "one_u32")]
        required: u32,
    },
    /// Bring an escort to a destination while the escorted unit survives.
    ///
    /// Different in kind from the other four: it needs two entities to have a
    /// relationship. The escorted unit has its own behaviour (it follows the
    /// nearest ally) and the objective only completes when it is still alive at
    /// the far end with `required` escorts alongside.
    Escort {
        label: String,
        x: f32,
        y: f32,
        /// Allied unit type that counts as the escort.
        escort_def: String,
        #[serde(default = "one_u32")]
        required: u32,
    },

    /// Spend a total amount of gold.
    ///
    /// This is what stops the treasury growing without bound. Gold that must be
    /// spent is a decision; gold that only accumulates is a score. It is also
    /// the objective that makes a mission require production rather than
    /// tolerating the starting units doing everything.
    Spend { label: String, gold: u32 },
}

fn one_u32() -> u32 {
    1
}

/// The thing being escorted.
#[derive(Debug, Clone, Deserialize)]
pub struct Escort {
    /// Which definition the convoy is built from.
    pub def_id: String,
    pub x: f32,
    pub y: f32,
    /// Shown in the objective list.
    #[serde(default)]
    pub label: String,
    /// How fast the convoy moves relative to its own speed, so it lags the
    /// escort and has to be protected.
    #[serde(default = "escort_speed")]
    pub speed_scale: f32,
}

fn escort_speed() -> f32 {
    0.7
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Zone {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Zone {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        let (lo_x, hi_x) = (self.x0.min(self.x1), self.x0.max(self.x1));
        let (lo_y, hi_y) = (self.y0.min(self.y1), self.y0.max(self.y1));
        x >= lo_x && x <= hi_x && y >= lo_y && y <= hi_y
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Trigger {
    /// Spawn units. The backbone of wave missions.
    SpawnWave {
        at_second: f32,
        wave: WaveSpec,
        #[serde(default)]
        label: String,
    },
    /// Announce something without changing the board.
    Message { at_second: f32, text: String },
}

#[derive(Debug, Clone, Deserialize)]
pub struct WaveSpec {
    pub spawns: Vec<Spawn>,
}

// ---------------------------------------------------------------------------
// Catalogue
// ---------------------------------------------------------------------------

/// Every mission, parsed once.
///
/// Embedded rather than read from disk: the browser has no filesystem, and an
/// engine whose campaign can be swapped underneath it is not the same engine on
/// two targets.
#[derive(Debug)]
pub struct MissionCatalogue {
    missions: Vec<MissionFile>,
    /// Missions registered at runtime by tests.
    ///
    /// Exists so the acceptance test -- "a new mission needs no Rust" -- can
    /// install a document and load it through the real code path. Guarded
    /// because that test and the catalogue share process state.
    overrides: std::sync::Mutex<Vec<MissionFile>>,
}

const MISSION_FILES: &[(&str, &str)] = &[
    (
        "mission_1_siege_of_iron_pass",
        include_str!("../content/missions/mission_1.json"),
    ),
    (
        "mission_2_the_long_road",
        include_str!("../content/missions/mission_2.json"),
    ),
    (
        "mission_3_hold_the_line",
        include_str!("../content/missions/mission_3.json"),
    ),
    (
        "mission_4_obsidian_spire",
        include_str!("../content/missions/mission_4.json"),
    ),
    (
        "mission_5_last_stand",
        include_str!("../content/missions/mission_5.json"),
    ),
];

impl MissionCatalogue {
    pub fn load() -> anyhow::Result<Self> {
        let mut missions = Vec::new();
        for (expected_id, text) in MISSION_FILES {
            let file: MissionFile =
                serde_json::from_str(text).map_err(|e| anyhow::anyhow!("{expected_id}: {e}"))?;
            anyhow::ensure!(
                file.format == MISSION_FORMAT,
                "{expected_id}: unsupported mission format {:?}; expected {MISSION_FORMAT:?}",
                file.format
            );
            anyhow::ensure!(file.id == *expected_id, "{expected_id}: id mismatch",);
            validate(&file)?;
            missions.push(file);
        }

        // Ids must be unique and stable: they are what a scene references.
        let ids: BTreeSet<&str> = missions.iter().map(|m| m.id.as_str()).collect();
        anyhow::ensure!(
            ids.len() == missions.len(),
            "duplicate mission ids in the catalogue"
        );

        // Unlock rules are checked against the whole set, and for cycles: a
        // campaign that can never be entered is a content mistake that would
        // otherwise only show up as a mission that never unlocks.
        for m in &missions {
            for req in &m.requires {
                anyhow::ensure!(
                    ids.contains(req.as_str()),
                    "{}: requires unknown mission {:?}",
                    m.id,
                    req
                );
            }
            if !detect_cycle(&missions, &m.id) {
                anyhow::ensure!(
                    false,
                    "{}: its unlock rules contain a cycle, so it can never unlock",
                    m.id
                );
            }
        }
        Ok(Self {
            missions,
            overrides: std::sync::Mutex::new(Vec::new()),
        })
    }

    /// Every mission in campaign order, including runtime-registered ones.
    ///
    /// Returns owned values: the runtime list sits behind a lock, and a
    /// reference into it would not outlive the guard. Missions are read when a
    /// mission loads and when a briefing renders, not per frame, so cloning
    /// here costs nothing that matters.
    pub fn all(&self) -> Vec<MissionFile> {
        let overrides = self.override_list();
        self.missions
            .iter()
            .chain(overrides.iter())
            .cloned()
            .collect()
    }

    fn override_list(&self) -> std::sync::MutexGuard<'_, Vec<MissionFile>> {
        // A poisoned lock means a previous test panicked while holding it; the
        // data is still structurally valid, so recover rather than cascade.
        self.overrides.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn get(&self, id: &str) -> Option<MissionFile> {
        let overrides = self.override_list();
        self.missions
            .iter()
            .chain(overrides.iter())
            .find(|m| m.id == id)
            .cloned()
    }

    /// Index in catalogue order, which is campaign order.
    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.all().iter().position(|m| m.id == id)
    }

    /// Register a mission at runtime. For tests that prove the format is
    /// genuinely data; not reachable from gameplay.
    pub fn install_for_test(&self, file: MissionFile) {
        self.override_list().push(file);
    }

    /// Drop every runtime-registered mission.
    pub fn clear_test_overrides(&self) {
        self.override_list().clear();
    }

    /// First mission in campaign order, or empty if the catalogue is.
    pub fn first_id(&self) -> &str {
        self.missions.first().map(|m| m.id.as_str()).unwrap_or("")
    }

    /// Only the missions embedded in the binary.
    ///
    /// Separate from [Self::all] because runtime-registered missions are test
    /// scaffolding: tests in one binary share this catalogue and run in
    /// parallel, so a contract about campaign order must not observe whatever
    /// another test happens to have installed.
    pub fn built_in(&self) -> Vec<MissionFile> {
        self.missions.clone()
    }

    /// Number of missions, runtime ones included.
    pub fn len(&self) -> usize {
        self.missions.len() + self.override_list().len()
    }

    /// Whether the catalogue holds no missions at all.
    ///
    /// Clippy is right that a public `len` without `is_empty` invites the
    /// `len() == 0` comparison, and for a campaign catalogue "is there anything
    /// to play" is the question actually being asked.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Is [id] reachable from a mission with no requirements? False means the
/// unlock graph has a cycle.
fn detect_cycle(missions: &[MissionFile], id: &str) -> bool {
    let by_id: BTreeMap<&str, &MissionFile> = missions.iter().map(|m| (m.id.as_str(), m)).collect();
    let mut seen = BTreeSet::new();
    let mut current = id;
    loop {
        if !seen.insert(current) {
            return false;
        }
        match by_id.get(current) {
            Some(m) => match m.requires.first() {
                Some(next) => current = next.as_str(),
                None => return true,
            },
            None => return true,
        }
    }
}

/// Content-level checks that a human author gets for free at load time rather
/// than as a silent no-op in play.
fn validate(file: &MissionFile) -> anyhow::Result<()> {
    let table = crate::content::content();

    for s in file
        .spawns
        .iter()
        .chain(file.triggers.iter().flat_map(|t| match t {
            Trigger::SpawnWave { wave, .. } => wave.spawns.iter(),
            Trigger::Message { .. } => [].iter(),
        }))
    {
        anyhow::ensure!(
            table.get(&s.def_id).is_some(),
            "{}: spawn references unknown unit {:?}",
            file.id,
            s.def_id
        );
    }

    for r in &file.resources {
        anyhow::ensure!(
            table.get(&r.def_id).is_some(),
            "{}: resource references unknown definition {:?}",
            file.id,
            r.def_id
        );
    }

    anyhow::ensure!(
        !file.objectives.is_empty(),
        "{}: a mission with no objectives can only end by stalling",
        file.id
    );

    for o in &file.objectives {
        if let Objective::Eliminate { alliances, .. } = o {
            anyhow::ensure!(
                !alliances.is_empty(),
                "{}: an eliminate objective must name at least one alliance",
                file.id
            );
        }
    }

    for t in &file.triggers {
        if let Trigger::SpawnWave { at_second, .. } = t {
            anyhow::ensure!(
                *at_second >= 0.0,
                "{}: a trigger cannot fire before the mission starts",
                file.id
            );
        }
    }

    for req in &file.requires {
        anyhow::ensure!(
            *req != file.id,
            "{}: a mission cannot require itself",
            file.id
        );
    }
    Ok(())
}

pub fn catalogue() -> &'static MissionCatalogue {
    static CELL: std::sync::OnceLock<MissionCatalogue> = std::sync::OnceLock::new();
    CELL.get_or_init(|| {
        MissionCatalogue::load().unwrap_or_else(|e| panic!("mission catalogue is invalid: {e}"))
    })
}

// ---------------------------------------------------------------------------
// Runtime state
// ---------------------------------------------------------------------------

/// Progress on one objective, carried on the mission runtime so the HUD and the
/// win check read the same numbers.
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectiveProgress {
    pub label: String,
    pub complete: bool,
    /// 0..1 where meaningful; `None` for objectives with no duration.
    pub fraction: Option<f32>,
    /// Human-readable state, e.g. "12.4s" or "3 / 5".
    pub detail: String,
}

/// Marks the unit under escort.
///
/// It carries its own behaviour: it walks toward the nearest ally and never
/// picks a target. Without a distinct component there is no way to tell "this
/// unit is being escorted" from "this unit happens to be slow", and the escort
/// objective has nothing to observe.
#[derive(Debug, Clone)]
pub struct Escorted {
    pub label: String,
    /// Multiplies the unit's own speed so the convoy lags behind.
    pub speed_scale: f32,
}

/// The mutable half of a running mission: which triggers have fired, and how
/// far each objective has got.
#[derive(Debug, Clone, Default)]
pub struct MissionRuntime {
    pub mission_id: String,
    /// Indices into `triggers` that have already fired, so a trigger cannot
    /// double-spawn when several ticks pass the same instant.
    pub fired: BTreeSet<usize>,
    pub progress: Vec<ObjectiveProgress>,
    /// Set when a `message` trigger fires, for the HUD to show once.
    pub last_message: Option<String>,
}

// ---------------------------------------------------------------------------
// Systems
// ---------------------------------------------------------------------------

use crate::game::{CombatStats, DefinitionRef, GameState, PLAYER_ALLIANCE, Unit};

/// Deterministic scatter for a spawn group.
///
/// Seeded from the spawn index rather than a random source: a mission must play
/// the same way on both targets, so nothing here may use entropy.
fn spread_offset(index: u32, spread: f32) -> (f32, f32) {
    if spread <= 0.0 || index == 0 {
        return (0.0, 0.0);
    }
    let a = (index as f32) * 2.399_963; // golden angle, no clustering
    let r = spread * (((index as f32) * 0.37).fract());
    (a.cos() * r, a.sin() * r)
}

impl GameState {
    /// Place everything a mission declares.
    ///
    /// Returns an error rather than half-loading: a mission that fails to place
    /// its headquarters must not leave a board the player can interact with.
    pub fn load_mission(&mut self, mission_id: &str) -> Result<(), String> {
        let catalogue = crate::missions::catalogue();
        let mission = catalogue
            .get(mission_id)
            .ok_or_else(|| format!("unknown mission {mission_id:?}"))?;

        self.clear_units();
        self.map.elevation = [[0.0; crate::game::MAP_SIZE]; crate::game::MAP_SIZE];
        self.map.grid = [[true; crate::game::MAP_SIZE]; crate::game::MAP_SIZE];
        // Occupancy belongs to entities, and the entities were just despawned.
        // Leaving it set would seal cells closed with nothing there to unseal
        // them, and the mission would load with phantom walls.
        self.map.occupied = [[false; crate::game::MAP_SIZE]; crate::game::MAP_SIZE];

        for paint in &mission.terrain.elevation_paint {
            self.paint_elevation(paint.x, paint.y, paint.radius, paint.amount);
        }
        // After elevation: `paint_water` sinks the bed, so doing it first would
        // have the basin filled back in by the terrain pass.
        for paint in &mission.terrain.water_paint {
            self.paint_water(paint.x, paint.y, paint.radius, true);
        }
        // Row-major, matching map_grid_row_major and the Dart MapGrid.
        for (idx, blocked) in mission.terrain.obstacles.iter().enumerate() {
            if *blocked && idx < crate::game::MAP_SIZE * crate::game::MAP_SIZE {
                let x = idx % crate::game::MAP_SIZE;
                let y = idx / crate::game::MAP_SIZE;
                self.map.grid[x][y] = false;
            }
        }

        self.player_gold = mission.player.gold;
        self.player_aether = mission.player.aether;
        // Spend objectives are per-mission; carrying the total across missions
        // would let Mission 1's spending satisfy Mission 5's budget.
        self.player_gold_spent = 0;
        self.tick_count = 0;

        for spawn in &mission.spawns {
            self.place_spawn(spawn)?;
        }
        for place in &mission.resources {
            self.place_resource(place)?;
        }
        if let Some(escort) = &mission.escort {
            self.spawn_escort(escort)?;
        }

        let progress = mission
            .objectives
            .iter()
            .map(|o| ObjectiveProgress {
                label: objective_label(o),
                complete: false,
                fraction: None,
                detail: String::new(),
            })
            .collect();

        self.mission = Some(crate::missions::MissionRuntime {
            mission_id: mission.id.clone(),
            fired: BTreeSet::new(),
            progress,
            last_message: None,
        });

        // A fresh mission starts on the whole map; the player zooms where they
        // want. Carrying a camera across from the previous mission would be
        // disorienting and hides the board they have just been handed.
        self.set_camera(0.0, 0.0, 1.0);
        self.evaluate_objectives();
        Ok(())
    }

    fn place_spawn(&mut self, spawn: &crate::missions::Spawn) -> Result<(), String> {
        let table = crate::content::content();
        let def = table
            .get(&spawn.def_id)
            .ok_or_else(|| format!("unknown unit {:?}", spawn.def_id))?;
        let id: &'static str = def.id.as_str();
        let structure = def.is_structure();

        for i in 0..spawn.count.max(1) {
            let (dx, dy) = spread_offset(i, spawn.spread);
            let entity = self.spawn_definition(
                id,
                (spawn.x + dx).clamp(-0.98, 0.98),
                (spawn.y + dy).clamp(-0.98, 0.98),
                if structure {
                    Some(crate::economy::Building::new(id))
                } else {
                    None
                },
            );
            // Scenario placement is free and counts against no supply cap; see
            // `FreeUnit` in game.rs.
            let _ = self.world.insert_one(entity, crate::game::FreeUnit);

            if let Some(alliance) = spawn.alliance
                && let Ok(mut stats) = self.world.get::<&mut CombatStats>(entity)
            {
                stats.alliance = alliance;
            }
            // A mission that names a worker should get a working one: the
            // harvest loop keys off these components.
            if def.role == crate::content::Role::Worker {
                let _ = self.world.insert_one(
                    entity,
                    crate::economy::Cargo {
                        kind: crate::economy::ResourceKind::Gold,
                        amount: 0,
                        delivery_target: None,
                    },
                );
                let _ = self.world.insert_one(
                    entity,
                    crate::game::Gatherer {
                        target_mine: None,
                        harvest_cooldown: 0.0,
                    },
                );
            }
        }
        Ok(())
    }

    fn spawn_escort(&mut self, escort: &crate::missions::Escort) -> Result<(), String> {
        let table = crate::content::content();
        let def = table
            .get(&escort.def_id)
            .ok_or_else(|| format!("escort references unknown unit {:?}", escort.def_id))?;
        let id: &'static str = def.id.as_str();
        let entity = self.spawn_definition(id, escort.x, escort.y, None);
        let _ = self.world.insert_one(entity, crate::game::FreeUnit);
        let _ = self.world.insert_one(
            entity,
            Escorted {
                label: if escort.label.is_empty() {
                    def.name.clone()
                } else {
                    escort.label.clone()
                },
                speed_scale: escort.speed_scale.clamp(0.1, 1.0),
            },
        );
        Ok(())
    }

    fn place_resource(&mut self, place: &crate::missions::ResourcePlacement) -> Result<(), String> {
        let table = crate::content::content();
        let def = table
            .get(&place.def_id)
            .ok_or_else(|| format!("unknown resource {:?}", place.def_id))?;
        let id: &'static str = def.id.as_str();
        let entity = self.spawn_definition(id, place.x, place.y, None);
        if let Ok(mut node) = self.world.get::<&mut crate::game::ResourceNode>(entity) {
            node.amount_remaining = place.amount;
            node.gold_remaining = place.amount;
        }
        Ok(())
    }

    /// Fire any trigger whose time has come.
    ///
    /// Triggers are keyed by index and recorded in `fired`, because several
    /// ticks can land on the same instant at low frame rates and a wave must
    /// arrive once.
    pub fn run_mission_triggers(&mut self) {
        let Some(rt) = self.mission.as_ref() else {
            return;
        };
        let mission_id = rt.mission_id.clone();
        let Some(mission) = crate::missions::catalogue().get(&mission_id) else {
            return;
        };

        let now = self.tick_count as f32 / 60.0;
        let mut to_fire: Vec<usize> = mission
            .triggers
            .iter()
            .enumerate()
            .filter(|(i, _)| {
                let at = match &mission.triggers[*i] {
                    crate::missions::Trigger::SpawnWave { at_second, .. } => *at_second,
                    crate::missions::Trigger::Message { at_second, .. } => *at_second,
                };
                at <= now && !rt.fired.contains(i)
            })
            .map(|(i, _)| i)
            .collect();
        to_fire.sort_unstable();

        for index in to_fire {
            let Some(trigger) = mission.triggers.get(index).cloned() else {
                continue;
            };
            match trigger {
                crate::missions::Trigger::SpawnWave { wave, label, .. } => {
                    for spawn in &wave.spawns {
                        // A wave that cannot place is a content bug, but it must
                        // not take the simulation down mid-mission.
                        let _ = self.place_spawn(spawn);
                    }
                    if !label.is_empty()
                        && let Some(rt) = self.mission.as_mut()
                    {
                        rt.last_message = Some(label);
                    }
                }
                crate::missions::Trigger::Message { text, .. } => {
                    if let Some(rt) = self.mission.as_mut() {
                        rt.last_message = Some(text);
                    }
                }
            }
            if let Some(rt) = self.mission.as_mut() {
                rt.fired.insert(index);
            }
        }
    }

    /// Recompute every objective. Cheap enough for 60 Hz, and keeping it in one
    /// place is what stops the HUD and the win condition disagreeing.
    pub fn evaluate_objectives(&mut self) {
        let Some(rt) = self.mission.as_ref() else {
            return;
        };
        let mission_id = rt.mission_id.clone();
        let Some(mission) = crate::missions::catalogue().get(&mission_id) else {
            return;
        };

        let now = self.tick_count as f32 / 60.0;
        let mut updates: Vec<ObjectiveProgress> = Vec::with_capacity(mission.objectives.len());

        for objective in &mission.objectives {
            updates.push(self.evaluate_one(objective, now));
        }

        if let Some(rt) = self.mission.as_mut() {
            // An objective is complete the moment its requirements are met, and
            // it stays complete.
            //
            // Re-evaluating a live world takes satisfied objectives away again.
            // Escort units die after they deliver; a hold zone is re-contested
            // after the player cleared it; a unit that reached a point walks off
            // it. None of those undo the thing the player did, and reporting an
            // objective as failed after it was achieved punishes them for it --
            // in mission 2 it made the escort unwinnable at one grid size and
            // winnable at another for no reason connected to how they played.
            //
            // So a completed objective keeps the exact numbers it completed with,
            // rather than being re-reported live. That is also what makes the
            // numbers worth reading: "4 / 2 escorts" is a record of the delivery,
            // where a live "1 / 2" beside a tick would only be a contradiction.
            //
            // Matched by index, not by label. `updates` is built by walking
            // `mission.objectives` in order and a mission's objective list is
            // fixed once loaded, so index N is the same objective on every tick;
            // labels are authored text and are not unique by construction.
            for (i, update) in updates.iter_mut().enumerate() {
                if let Some(previous) = rt.progress.get(i).filter(|p| p.complete) {
                    *update = previous.clone();
                }
            }
            rt.progress = updates;
        }
    }

    fn evaluate_one(&self, objective: &crate::missions::Objective, now: f32) -> ObjectiveProgress {
        let label = objective_label(objective);

        match objective {
            crate::missions::Objective::Eliminate { alliances, .. } => {
                let mut hostiles = 0usize;
                for (_, stats) in self.world.query::<&CombatStats>().iter() {
                    if stats.hp > 0.0 && alliances.contains(&stats.alliance) {
                        hostiles += 1;
                    }
                }
                ObjectiveProgress {
                    label,
                    complete: hostiles == 0,
                    fraction: if hostiles == 0 { Some(1.0) } else { None },
                    detail: if hostiles == 0 {
                        "complete".to_string()
                    } else {
                        format!("{hostiles} remaining")
                    },
                }
            }

            crate::missions::Objective::Survive { seconds, .. } => {
                let fraction = if *seconds > 0.0 {
                    (now / seconds).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                ObjectiveProgress {
                    label,
                    complete: now >= *seconds,
                    fraction: Some(fraction),
                    detail: format!("{:.0}s / {:.0}s", now.min(*seconds), seconds),
                }
            }

            crate::missions::Objective::HoldZone { zone, seconds, .. } => {
                // The zone is held only while *every* living player unit is
                // inside it. "Somebody is in the zone" would let a mission be
                // won by one unit standing still while the line collapses.
                let mut living = 0usize;
                let mut inside = 0usize;
                for (_, (unit, stats)) in self.world.query::<(&Unit, &CombatStats)>().iter() {
                    if stats.alliance != PLAYER_ALLIANCE || stats.hp <= 0.0 {
                        continue;
                    }
                    living += 1;
                    if zone.contains(unit.position.x, unit.position.y) {
                        inside += 1;
                    }
                }

                let holding = living > 0 && living == inside;
                // Progress decays while the zone is dropped, so letting go
                // costs time rather than merely pausing it.
                let fraction = if *seconds > 0.0 {
                    if holding {
                        (now / seconds).clamp(0.0, 1.0)
                    } else {
                        (now / seconds * 0.5).clamp(0.0, 1.0)
                    }
                } else {
                    1.0
                };

                ObjectiveProgress {
                    label,
                    complete: holding && now >= *seconds,
                    fraction: Some(fraction),
                    detail: if living == 0 {
                        "no units".to_string()
                    } else if holding {
                        format!("{inside} in zone \u{00b7} {:.0}s", now.min(*seconds))
                    } else {
                        format!("{inside} of {living} in zone")
                    },
                }
            }

            crate::missions::Objective::Escort {
                x,
                y,
                escort_def,
                required,
                ..
            } => {
                // The convoy must still exist. Losing it is the failure mode
                // that makes escorting worth doing, so it is checked first and
                // reported rather than being folded into a count.
                let convoy_alive = self.world.query::<&Escorted>().iter().any(|(_, _)| true);

                if !convoy_alive {
                    return ObjectiveProgress {
                        label,
                        complete: false,
                        fraction: Some(0.0),
                        detail: "convoy lost".to_string(),
                    };
                }

                // Escorts must be at the far end, not merely alive.
                let required = (*required).max(1);
                let at_destination = self
                    .world
                    .query::<(
                        &crate::game::Unit,
                        &crate::game::DefinitionRef,
                        &crate::game::CombatStats,
                    )>()
                    .iter()
                    .filter(|(_, (unit, def, stats))| {
                        stats.alliance == PLAYER_ALLIANCE
                            && def.0 == *escort_def
                            && (unit.position.x - x).abs() < 0.25
                            && (unit.position.y - y).abs() < 0.25
                    })
                    .count();

                let convoy_home = self
                    .world
                    .query::<(&crate::game::Unit, &Escorted)>()
                    .iter()
                    .any(|(_, (unit, _))| {
                        (unit.position.x - x).abs() < 0.25 && (unit.position.y - y).abs() < 0.25
                    });

                let arrived = at_destination as u32 >= required && convoy_home;
                ObjectiveProgress {
                    label,
                    complete: arrived,
                    fraction: Some((at_destination as f32 / required as f32).min(1.0)),
                    detail: format!(
                        "{at_destination} / {required} escorts{}",
                        if convoy_home {
                            ", convoy with them"
                        } else {
                            ", convoy lagging"
                        }
                    ),
                }
            }

            crate::missions::Objective::Spend { gold, .. } => {
                let spent = self.player_gold_spent;
                let need = (*gold).max(1) as u64;
                let fraction = (spent as f32 / need as f32).min(1.0);
                ObjectiveProgress {
                    label,
                    complete: spent >= need,
                    fraction: Some(fraction),
                    detail: format!("{} / {need}", spent.min(need)),
                }
            }

            crate::missions::Objective::Reach { x, y, required, .. } => {
                // Any player unit that has reached the point counts once, and
                // stays counted: an escort must not fail because the escorted
                // unit kept walking afterwards.
                let required = (*required).max(1);
                let reached = self
                    .world
                    .query::<(&Unit, &CombatStats)>()
                    .iter()
                    .filter(|(_, (unit, stats))| {
                        stats.alliance == PLAYER_ALLIANCE
                            && stats.hp > 0.0
                            && (unit.position.x - x).abs() < 0.12
                            && (unit.position.y - y).abs() < 0.12
                    })
                    .count();

                ObjectiveProgress {
                    label,
                    complete: reached as u32 >= required,
                    fraction: Some((reached as f32 / required as f32).min(1.0)),
                    detail: format!("{reached} / {required}"),
                }
            }
        }
    }

    /// Objectives are all complete?
    pub fn objectives_complete(&self) -> bool {
        let Some(rt) = self.mission.as_ref() else {
            return false;
        };
        !rt.progress.is_empty() && rt.progress.iter().all(|p| p.complete)
    }
}

pub fn objective_label(objective: &Objective) -> String {
    match objective {
        Objective::Eliminate { label, .. }
        | Objective::HoldZone { label, .. }
        | Objective::Survive { label, .. }
        | Objective::Reach { label, .. }
        | Objective::Spend { label, .. }
        | Objective::Escort { label, .. } => label.clone(),
    }
}

impl GameState {
    /// The escorted unit walks toward the nearest living ally.
    ///
    /// It never picks a target and never takes an order: an escort that could
    /// fight would not need protecting, and the objective would stop meaning
    /// anything. It moves at a fraction of its own speed, so a player who runs
    /// ahead leaves it behind -- which is the mechanic the mission is built on.
    pub fn follow_escorted(&mut self, dt: f32) {
        let convoys: Vec<(hecs::Entity, Vec3, f32)> = self
            .world
            .query::<(&crate::game::Unit, &crate::game::CombatStats, &Escorted)>()
            .iter()
            .map(|(id, (unit, _stats, escorted))| {
                (id, unit.position, escorted.speed_scale * unit.speed)
            })
            .collect();

        for (id, position, speed) in convoys {
            // Nearest living *mobile* ally.
            //
            // Buildings are excluded on purpose. The convoy follows the player,
            // and a player does not escort by standing next to their own
            // Refinery -- including buildings made the convoy walk back to base
            // while the escort marched away, which is the opposite of the
            // objective.
            let mut nearest: Option<(Vec3, f32)> = None;
            for (other_id, (other, stats, def)) in self
                .world
                .query::<(
                    &crate::game::Unit,
                    &crate::game::CombatStats,
                    &DefinitionRef,
                )>()
                .iter()
            {
                if other_id == id {
                    // The convoy is technically its own nearest ally, which
                    // would park it permanently in its own footprint.
                    continue;
                }
                if stats.alliance != PLAYER_ALLIANCE || stats.hp <= 0.0 {
                    continue;
                }
                if crate::content::content().require(def.0).is_structure() {
                    continue;
                }
                // Workers are excluded for the same reason buildings are, and for
                // the same underlying mistake: the convoy reads "nearest ally" as
                // "whoever is leading", and a worker on a mine is not leading
                // anything -- it is earning the gold that pays for the escort.
                //
                // Including them made the mission unplayable as designed rather
                // than merely awkward. Escort missions depend on the player
                // running an economy, which means leaving workers on the
                // resource; but the convoy would then walk to the mine and sit
                // there, because the mine is nearer than the front. A player
                // could not both bank gold and escort, and the two are the same
                // objective. The convoy now follows the nearest combat unit, so
                // it waits at base until the player actually moves out.
                if crate::game::UnitKind::from_definition(crate::content::content().require(def.0))
                    == crate::game::UnitKind::Worker
                {
                    continue;
                }
                let d = (other.position - position).length();
                if nearest.map(|(_, bd)| d < bd).unwrap_or(true) {
                    nearest = Some((other.position, d));
                }
            }

            let Some((target, distance)) = nearest else {
                continue;
            };

            // Close enough: stop, so it does not jitter around its escort.
            if distance < 0.18 || speed <= 0.0 {
                continue;
            }

            let dir = (target - position).normalize_or_zero();
            let step = dir * speed * dt;
            if let Ok(mut unit) = self.world.get::<&mut crate::game::Unit>(id) {
                unit.position += step;
            }
        }
    }
}
