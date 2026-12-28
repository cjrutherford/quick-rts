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

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

/// First byte of a `.rtsmission` payload. Bump when the shape changes
/// incompatibly and add a migration arm rather than silently reinterpreting old
/// files.
pub const MISSION_FORMAT: &str = "RTSMISSION1";

/// Format identifier for a self-contained `.rtscampaign` release bundle.
pub const CAMPAIGN_FORMAT: &str = "RTSCAMP1";

// ---------------------------------------------------------------------------
// Format
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissionFile {
    /// Runtime difficulty override on a copy of the campaign chapter.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub veteran_waves: bool,
    /// Linear battlefield size relative to the original normalized map.
    #[serde(default = "default_field_scale")]
    pub field_scale: f32,
    #[serde(default)]
    pub world: crate::world::WorldPlan,
    pub format: String,
    pub id: String,
    pub name: String,

    /// Shown on the briefing screen. Plain text; no markup.
    #[serde(default)]
    pub briefing: String,
    #[serde(default)]
    pub debriefing: String,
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Terrain {
    /// Regional biome theme (`temperate`, `badlands`, `swamp`, `obsidian`, `frost`, `ashlands`).
    #[serde(default)]
    pub theme: crate::terrain::MapTheme,
    /// `true` marks an obstacle. Row-major, `size * size` entries.
    #[serde(default)]
    pub obstacles: Vec<bool>,
    /// Painted before obstacles.
    #[serde(default)]
    pub elevation_paint: Vec<Paint>,
    /// Exact row-major elevation grid exported by the Studio terrain sculptor.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elevation_grid: Vec<f32>,
    /// Surface water, painted after elevation so a pool settles into its basin.
    ///
    /// Optional and defaulting to empty, so an existing mission file with no
    /// water still loads -- the schema grew without invalidating what was
    /// authored against the old one.
    #[serde(default)]
    pub water_paint: Vec<Paint>,
    /// Exact row-major water mask exported by the Studio terrain painter.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub water_grid: Vec<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Paint {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub amount: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourcePlacement {
    /// Which resource definition: `gold_mine` or `aether_rift`.
    pub def_id: String,
    pub x: f32,
    pub y: f32,
    #[serde(default = "default_mine")]
    pub amount: u32,
}

pub fn default_field_scale() -> f32 {
    1.0
}

fn default_mine() -> u32 {
    1000
}

/// A convoy road. Progress is distance travelled along the route.
/// A rescued patrol can close the second approach before the convoy arrives.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Crossing {
    pub lane: Vec<[f32; 2]>,
    pub approaches: [[f32; 2]; 2],
    pub guard: String,
}

impl Crossing {
    fn pose(&self, fraction: f32) -> (glam::Vec3, f32) {
        let legs = self.lane.windows(2).map(|p| {
            let a = glam::Vec2::from(p[0]);
            let b = glam::Vec2::from(p[1]);
            (a, b, a.distance(b))
        });
        let mut distance = legs.clone().map(|(_, _, length)| length).sum::<f32>() * fraction;
        for (i, (a, b, length)) in legs.enumerate() {
            if distance <= length || i + 2 == self.lane.len() {
                return (
                    a.lerp(b, (distance / length).clamp(0., 1.)).extend(0.),
                    (b - a).to_angle(),
                );
            }
            distance -= length;
        }
        unreachable!("validated escort route")
    }
}

/// Effects attached to a location. Rewards fire on the first successful capture.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Operation {
    pub optional: bool,
    pub worker: bool,
    pub destroy: String,
    pub gold: u32,
    pub squad: String,
    pub count: u32,
    pub raid: String,
    pub interval: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crossing: Option<Crossing>,
    pub passage: bool,
    pub evacuation: Option<[f32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brood_exit: Option<[f32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lure: Option<[f32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub also_after: Option<String>,
    pub radio: String,
    pub award: String,
    pub veteran: String,
    pub veteran_unit: String,
    pub veteran_radio: String,
    /// Applied only to the running copy by the player profile.
    #[serde(skip_serializing)]
    pub veteran_present: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Objective {
    /// Destroy every hostile unit. `allies` may be spared.
    Eliminate {
        label: String,
        #[serde(default)]
        alliances: Vec<u8>,
    },
    /// Keep a fixed number of living mobile allies inside the rectangle.
    HoldZone {
        label: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        landmark: String,
        zone: Zone,
        #[serde(default = "one_u32")]
        required: u32,
        seconds: f32,
    },
    /// Stay alive for a duration.
    ///
    /// `after` names another objective that must be complete before the clock
    /// starts. Without it, a mission that asks you to hold a position lists
    /// "survive 30s" from the first second -- so the two objectives run in
    /// parallel and the hold is over before the delivery that it is a hold
    /// *for*. Naming the dependency makes it a hold of the delivered position.
    Survive {
        label: String,
        seconds: f32,
        /// Label of the objective whose completion starts this clock.
        #[serde(default)]
        after: Option<String>,
    },
    /// Get a unit to a point.
    Reach {
        label: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        landmark: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        operation: Option<Box<Operation>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<String>,
        x: f32,
        y: f32,
        #[serde(default = "one_u32")]
        required: u32,
        /// Hold the point for this long once the requirement is met.
        #[serde(default)]
        capture_seconds: Option<f32>,
    },
    /// Bring an escort to a destination while the escorted unit survives.
    ///
    /// Different in kind from the other four: it needs two entities to have a
    /// relationship. The escorted unit has its own behaviour (it follows the
    /// nearest ally) and the objective only completes when it is still alive at
    /// the far end with `required` escorts alongside.
    Escort {
        label: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        landmark: String,
        x: f32,
        y: f32,
        /// Allied unit type that counts as the escort.
        escort_def: String,
        #[serde(default = "one_u32")]
        required: u32,
        /// Hold the destination for this long once the requirement is met.
        ///
        /// Per mission, and optional, because the two are different missions. A
        /// relay drop is complete when it lands. Taking a forward position is
        /// not, and the difference is the whole fight -- so the second kind gets
        /// a clock the player can see filling, rather than a completion they
        /// cannot predict.
        #[serde(default)]
        capture_seconds: Option<f32>,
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

/// Advance a hold clock.
///
/// A hold opens the moment its requirement is met and closes the moment it stops
/// being met -- it does not pause, so a position cannot be chipped away at across
/// a fight and credited at the end. Elapsed time comes from the start stamp
/// rather than an accumulator, so a clock that was closed reports zero rather
/// than the total of the seconds it happened to be open.
///
/// Pure, and free of any mission, so the timing rule can be tested directly. It
/// is the part of an objective most likely to rot silently: a capture that
/// accumulates instead of resetting still looks right in a mission that is
/// never contested.
///
/// Returns `(complete, fraction)`.
fn advance_clock(
    started: &mut Option<f32>,
    requirement_met: bool,
    now: f32,
    seconds: f32,
) -> (bool, f32) {
    if !requirement_met {
        *started = None;
        return (false, 0.0);
    }
    let opened = *started.get_or_insert(now);
    let held = now - opened;
    if seconds <= 0.0 {
        return (true, 1.0);
    }
    (held >= seconds, (held / seconds).clamp(0.0, 1.0))
}

impl Objective {
    pub fn landmark(&self) -> Option<(&str, f32, f32)> {
        match self {
            Self::Reach { landmark, x, y, .. } | Self::Escort { landmark, x, y, .. } => {
                Some((landmark.as_str(), *x, *y))
            }
            Self::HoldZone { landmark, zone, .. } => Some((
                landmark.as_str(),
                (zone.x0 + zone.x1) * 0.5,
                (zone.y0 + zone.y1) * 0.5,
            )),
            _ => None,
        }
        .filter(|(kind, _, _)| !kind.is_empty())
    }

    pub fn operation(&self) -> Option<&Operation> {
        match self {
            Self::Reach { operation, .. } => operation.as_deref(),
            _ => None,
        }
    }

    pub fn optional(&self) -> bool {
        self.operation().is_some_and(|op| op.optional)
    }

    /// How long this objective's point must be held once its requirement is met,
    /// if it is a hold rather than an arrival.
    pub fn capture_seconds(&self) -> Option<f32> {
        match self {
            Objective::HoldZone { seconds, .. } => Some(*seconds),
            Objective::Escort {
                capture_seconds, ..
            }
            | Objective::Reach {
                capture_seconds, ..
            } => *capture_seconds,
            _ => None,
        }
    }

    fn dependencies(&self) -> impl Iterator<Item = &str> {
        self.prerequisite()
            .into_iter()
            .chain(self.operation().and_then(|op| op.also_after.as_deref()))
    }

    fn prerequisite(&self) -> Option<&str> {
        match self {
            Objective::Reach { after, .. } | Objective::Survive { after, .. } => after.as_deref(),
            _ => None,
        }
    }

    /// The objective whose completion starts this `Survive` clock, if it waits
    /// on one.
    pub fn survive_after(&self) -> Option<&str> {
        match self {
            Objective::Survive { after, .. } => after.as_deref(),
            _ => None,
        }
    }

    /// Length of this objective's own clock, in seconds.
    pub fn duration_seconds(&self) -> Option<f32> {
        match self {
            Objective::Survive { seconds, .. } | Objective::HoldZone { seconds, .. } => {
                Some(*seconds)
            }
            _ => None,
        }
    }
}

/// The thing being escorted.
#[derive(Debug, Clone, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaveSpec {
    pub spawns: Vec<Spawn>,
}

/// Self-contained, portable custom campaign bundle (`.rtscampaign`).
///
/// Packs story metadata, custom/overridden units, optional production rules,
/// and all ordered/branching missions into one versioned JSON document that
/// can be loaded into both the Studio and the Standalone Game Runtime.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CampaignPackage {
    pub format: String,
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub author: String,
    #[serde(default = "default_campaign_version")]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub units: Vec<crate::content::UnitDefinition>,
    #[serde(default)]
    pub production: Option<Vec<crate::content::ProductionRule>>,
    pub missions: Vec<MissionFile>,
}

fn default_campaign_version() -> String {
    "1.0.0".to_string()
}

/// Metadata supplied by the Studio when exporting the live battlefield into a
/// complete `RTSMISSION1` document.
#[derive(Debug, Clone, Deserialize)]
pub struct MissionExportMeta {
    #[serde(default = "default_field_scale")]
    pub field_scale: f32,
    #[serde(default)]
    pub world: crate::world::WorldPlan,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub briefing: String,
    #[serde(default)]
    pub debriefing: String,
    #[serde(default)]
    pub objectives: Vec<Objective>,
    #[serde(default)]
    pub triggers: Vec<Trigger>,
    #[serde(default)]
    pub escort: Option<Escort>,
    #[serde(default)]
    pub requires: Vec<String>,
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
    /// Active user-authored or released campaign package. When `Some`, the
    /// catalogue serves this campaign's missions instead of the built-in 5.
    active_campaign: std::sync::Mutex<Option<CampaignPackage>>,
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
    (
        "mission_6_brood_basin",
        include_str!("../content/missions/mission_6.json"),
    ),
    (
        "mission_7_shattered_causeway",
        include_str!("../content/missions/mission_7.json"),
    ),
    (
        "mission_8_valley_of_three_banners",
        include_str!("../content/missions/mission_8.json"),
    ),
    (
        "mission_9_citadel_of_glass",
        include_str!("../content/missions/mission_9.json"),
    ),
    (
        "mission_10_crown_of_ashvale",
        include_str!("../content/missions/mission_10.json"),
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
            active_campaign: std::sync::Mutex::new(None),
            overrides: std::sync::Mutex::new(Vec::new()),
        })
    }

    fn active_guard(&self) -> std::sync::MutexGuard<'_, Option<CampaignPackage>> {
        self.active_campaign
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    /// Every mission in campaign order, including runtime-registered ones.
    ///
    /// Returns owned values: the runtime list sits behind a lock, and a
    /// reference into it would not outlive the guard. Missions are read when a
    /// mission loads and when a briefing renders, not per frame, so cloning
    /// here costs nothing that matters.
    pub fn all(&self) -> Vec<MissionFile> {
        let active = self.active_guard();
        let overrides = self.override_list();
        let base: &[MissionFile] = match active.as_ref() {
            Some(pkg) => &pkg.missions,
            None => &self.missions,
        };
        base.iter().chain(overrides.iter()).cloned().collect()
    }

    fn override_list(&self) -> std::sync::MutexGuard<'_, Vec<MissionFile>> {
        // A poisoned lock means a previous test panicked while holding it; the
        // data is still structurally valid, so recover rather than cascade.
        self.overrides.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn get(&self, id: &str) -> Option<MissionFile> {
        let active = self.active_guard();
        let overrides = self.override_list();
        let base: &[MissionFile] = match active.as_ref() {
            Some(pkg) => &pkg.missions,
            None => &self.missions,
        };
        base.iter()
            .chain(overrides.iter())
            .find(|m| m.id == id)
            .cloned()
    }

    /// Validate and install a self-contained `.rtscampaign` bundle.
    ///
    /// Applies any custom units/production rules packaged with the campaign,
    /// validates every mission and the unlock DAG against the resulting table,
    /// and rolls back cleanly on any error.
    pub fn install_campaign_package(&self, pkg: CampaignPackage) -> anyhow::Result<()> {
        anyhow::ensure!(
            pkg.format == CAMPAIGN_FORMAT,
            "unsupported campaign format {:?}; expected {CAMPAIGN_FORMAT:?}",
            pkg.format
        );
        anyhow::ensure!(!pkg.id.trim().is_empty(), "campaign id must not be empty");
        anyhow::ensure!(
            !pkg.title.trim().is_empty(),
            "campaign title must not be empty"
        );
        anyhow::ensure!(
            !pkg.missions.is_empty(),
            "campaign {:?} must contain at least one mission",
            pkg.title
        );

        let previous_content = crate::content::content_json();
        {
            let mut content = crate::content::content_write();
            content.reset_to_defaults();
            for unit in &pkg.units {
                if let Err(e) = content.upsert_unit(unit.clone()) {
                    drop(content);
                    restore_content_snapshot(&previous_content);
                    anyhow::bail!("campaign unit {:?}: {e}", unit.id);
                }
            }
            if let Some(ref rules) = pkg.production
                && let Err(e) = content.set_production_rules(rules.clone())
            {
                drop(content);
                restore_content_snapshot(&previous_content);
                anyhow::bail!("campaign production rules: {e}");
            }
        }

        let validation: anyhow::Result<()> = (|| {
            let mut ids = BTreeSet::new();
            for m in &pkg.missions {
                anyhow::ensure!(
                    m.format == MISSION_FORMAT,
                    "{}: unsupported mission format {:?}; expected {MISSION_FORMAT:?}",
                    m.id,
                    m.format
                );
                anyhow::ensure!(!m.id.trim().is_empty(), "mission id must not be empty");
                anyhow::ensure!(
                    ids.insert(m.id.as_str()),
                    "duplicate mission id {:?} in campaign",
                    m.id
                );
                validate(m)?;
            }
            for m in &pkg.missions {
                for req in &m.requires {
                    anyhow::ensure!(
                        ids.contains(req.as_str()),
                        "{}: requires unknown mission {:?}",
                        m.id,
                        req
                    );
                }
                anyhow::ensure!(
                    detect_cycle(&pkg.missions, &m.id),
                    "{}: its unlock rules contain a cycle, so it can never unlock",
                    m.id
                );
            }
            Ok(())
        })();

        if let Err(e) = validation {
            restore_content_snapshot(&previous_content);
            return Err(e);
        }

        *self.active_guard() = Some(pkg);
        Ok(())
    }

    /// Return to the built-in showcase campaign and default unit definitions.
    pub fn clear_custom_campaign(&self) {
        *self.active_guard() = None;
        crate::content::reset_content_defaults();
    }

    /// Metadata for the currently active campaign (built-in or custom).
    pub fn active_campaign_meta_json(&self) -> String {
        let active = self.active_guard();
        match active.as_ref() {
            Some(pkg) => serde_json::json!({
                "custom": true,
                "id": pkg.id,
                "title": pkg.title,
                "author": pkg.author,
                "version": pkg.version,
                "description": pkg.description,
                "missionCount": pkg.missions.len(),
            })
            .to_string(),
            None => serde_json::json!({
                "custom": false,
                "id": "vanguard_chronicles",
                "title": "Vanguard Chronicles • Six Notes",
                "author": "Quick-RTS",
                "version": "0.1.0",
                "description": "Ten-mission showcase campaign featuring the Iron Vanguard, Crimson Swarm, and Obsidian Order.",
                "missionCount": self.missions.len(),
            })
            .to_string(),
        }
    }

    /// Number of missions, runtime ones included.
    pub fn len(&self) -> usize {
        let base_len = match self.active_guard().as_ref() {
            Some(pkg) => pkg.missions.len(),
            None => self.missions.len(),
        };
        base_len + self.override_list().len()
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

fn restore_content_snapshot(json: &str) {
    if let Ok(file) = serde_json::from_str::<crate::content::ContentFile>(json)
        && let Ok(restored) = crate::content::Content::from_file(file)
    {
        *crate::content::content_write() = restored;
    }
}

/// Parse and validate a single `RTSMISSION1` document against the active
/// content table, returning actionable error messages on failure.
pub fn validate_mission_str(json: &str) -> anyhow::Result<MissionFile> {
    let file: MissionFile =
        serde_json::from_str(json).map_err(|e| anyhow::anyhow!("invalid mission JSON: {e}"))?;
    anyhow::ensure!(
        file.format == MISSION_FORMAT,
        "{}: unsupported mission format {:?}; expected {MISSION_FORMAT:?}",
        file.id,
        file.format
    );
    anyhow::ensure!(!file.id.trim().is_empty(), "mission id must not be empty");
    validate(&file)?;
    Ok(file)
}

/// Minimum timed portion of the mission. Parallel objectives overlap, while
/// a gated capture adds its full duration after its prerequisite.
pub fn objective_seconds(mission: &MissionFile) -> f32 {
    schedule(mission).unwrap_or_default()
}

// Independent crews can work in parallel. A shared switch waits for the slower crew.
fn schedule(mission: &MissionFile) -> Option<f32> {
    let mut finish = std::collections::HashMap::<String, f32>::new();
    let mut pending: Vec<_> = mission.objectives.iter().collect();
    let mut end = 0.0_f32;
    while !pending.is_empty() {
        let before = pending.len();
        pending.retain(|o| {
            let mut start = 0.0_f32;
            for dep in o.dependencies() {
                let Some(t) = finish.get(dep) else {
                    return true;
                };
                start = start.max(*t);
            }
            let time = start
                + o.duration_seconds()
                    .or_else(|| o.capture_seconds())
                    .unwrap_or_default();
            finish.insert(objective_label(o), time);
            if !o.optional() {
                end = end.max(time);
            }
            false
        });
        if pending.len() == before {
            return None;
        }
    }
    Some(end)
}

/// Content-level checks that a human author gets for free at load time rather
/// than as a silent no-op in play.
pub fn validate(file: &MissionFile) -> anyhow::Result<()> {
    anyhow::ensure!(file.world.valid(), "Invalid world plan");
    anyhow::ensure!(
        (1.0..=6.0).contains(&file.field_scale),
        "Battlefield scale must be between 1 and 6"
    );
    anyhow::ensure!(
        file.objectives.is_empty() || file.objectives.iter().any(|o| !o.optional()),
        "A mission needs a required objective"
    );
    for objective in &file.objectives {
        if let Some(op) = objective.operation() {
            anyhow::ensure!(
                op.count <= 24 && (op.raid.is_empty() || (10..=900).contains(&op.interval)),
                "Invalid squad size or raid interval"
            );
            if let Some(road) = &op.crossing {
                anyhow::ensure!(
                    matches!(objective, Objective::Reach { landmark,.. } if landmark == "truck")
                        && road
                            .lane
                            .iter()
                            .chain(&road.approaches)
                            .flatten()
                            .all(|v| (-1.0..=1.0).contains(v))
                        && (2..=32).contains(&road.lane.len())
                        && road.lane.windows(2).all(|leg| leg[0] != leg[1]),
                    "A crossing needs a truck, a continuous road and on-map approaches"
                );
                anyhow::ensure!(
                    road.guard.is_empty()
                        || file.objectives.iter().any(|o| o
                            .operation()
                            .is_some_and(|reward| reward.award == road.guard)),
                    "Unknown crossing guard {}",
                    road.guard
                );
            }
            for destination in [op.evacuation, op.brood_exit, op.lure]
                .into_iter()
                .flatten()
            {
                anyhow::ensure!(
                    destination.iter().all(|v| (-1.0..=1.0).contains(v)),
                    "Evacuation destination is off the map"
                );
            }
            for id in [&op.squad, &op.raid, &op.destroy, &op.veteran_unit] {
                anyhow::ensure!(
                    id.is_empty() || crate::content::content().get(id).is_some(),
                    "Unknown operation unit {id}"
                );
            }
            anyhow::ensure!(
                op.veteran.is_empty() == op.veteran_unit.is_empty(),
                "Veteran flag and unit must be set together"
            );
        }
        for dep in objective.dependencies() {
            anyhow::ensure!(
                file.objectives.iter().any(|o| objective_label(o) == dep),
                "Missing objective prerequisite: {dep}"
            );
        }
    }
    anyhow::ensure!(schedule(file).is_some(), "Circular objective dependency");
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

/// Arrival radius for an objective marker, in cells.
///
/// In cells rather than world units, because a world-unit radius means something
/// different at every grid size: 0.25 was 2.5 cells at 20x20 and 8 cells at
/// 64x64, so raising the resolution made every "be here" objective eight times
/// easier to satisfy without a single number changing. Two objectives also
/// disagreed with each other -- Escort used 0.25 and Reach used 0.12 -- so they
/// were already inconsistent before the grid moved.
///
/// 3 cells is roughly one structure's footprint, which is the smallest window
/// that still forgives a unit pathing up to the edge of a marker rather than
/// needing pixel-perfect arrival.
const MARKER_RADIUS_CELLS: f32 = 4.5;

/// [MARKER_RADIUS_CELLS] expressed in world units for the current grid.
fn marker_radius_world() -> f32 {
    MARKER_RADIUS_CELLS * (2.0 / crate::game::MAP_SIZE as f32)
}

/// Whether the player can produce this definition at all, anywhere.
///
/// This is what decides whether losing the escorted unit is recoverable. If a
/// Barracks or Headquarters can train it, a recruit is a legitimate stand-in and
/// the player is expected to replace losses. If nothing produces it -- a hero, a
/// one-off campaign unit -- then there is no replacement to be had, and the
/// objective is about protecting that specific unit.
///
/// Derived from the content tables rather than flagged in the mission, so a
/// balance change that moves a unit from "recruitable" to "unique" changes the
/// rule without anyone editing a mission to match.
fn is_recruitable(def_id: &str) -> bool {
    crate::content::content().is_recruitable(def_id)
}

/// Civilian traffic uses the hauler model without joining the escort objective.
pub struct EvacuationTruck;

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
    /// Missions that deploy without a base can still be played as authored.
    pub(crate) requires_headquarters: bool,
    pub convoy_lost: bool,
    next_raid: Vec<Option<u64>>,
    pub mission_id: String,
    /// Snapshot of the loaded mission document so ad-hoc playtested missions
    /// evaluate triggers and objectives identically to catalogue missions.
    pub active_file: Option<std::sync::Arc<MissionFile>>,
    /// Indices into `triggers` that have already fired, so a trigger cannot
    /// double-spawn when several ticks pass the same instant.
    pub fired: BTreeSet<usize>,
    pub progress: Vec<ObjectiveProgress>,
    /// Multiple transmissions can arrive between HUD polls. Preserve their order.
    pub messages: VecDeque<String>,
    /// When each objective's clock opened, parallel to `progress`.
    ///
    /// `None` means no clock is running: a capture window is not being held, or
    /// a `Survive` is still waiting on the objective it names. Elapsed time is
    /// derived from these rather than accumulated, so an objective that was not
    /// being held reports the truth instead of a total that quietly includes
    /// time it was not.
    pub capture_started: Vec<Option<f32>>,
}

// ---------------------------------------------------------------------------
// Systems
// ---------------------------------------------------------------------------

use crate::game::{CombatStats, GameState, PLAYER_ALLIANCE, Unit};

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
    /// Shared objective and failure information for desktop and browser HUDs.
    pub fn objectives_json(&self) -> Vec<serde_json::Value> {
        let headquarters_lost = self.headquarters_lost();
        self.mission
        .as_ref()
        .map(|rt| {
            rt.progress
                .iter()
                .map(|p| {
                    serde_json::json!({
                        "label": p.label,
                        "complete": p.complete,
                        "fraction": p.fraction.unwrap_or(0.0),
                        "detail": p.detail,
                        "headquartersLost": headquarters_lost,
                        "stakes": rt.active_file.as_ref().and_then(|m|m.world.stakes.get(&p.label)),
                        "reaction": rt.active_file.as_ref().and_then(|m|m.world.reactions.get(&p.label)),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
    }

    /// Place everything a mission declares.
    ///
    /// Returns an error rather than half-loading: a mission that fails to place
    /// its headquarters must not leave a board the player can interact with.
    pub fn load_mission(&mut self, mission_id: &str) -> Result<(), String> {
        let catalogue = crate::missions::catalogue();
        let mission = catalogue
            .get(mission_id)
            .ok_or_else(|| format!("unknown mission {mission_id:?}"))?;
        self.load_mission_file(&mission)
    }

    /// Load any validated [MissionFile] directly into the simulation.
    ///
    /// Used both by the campaign catalogue and by the Studio's instant
    /// Playtest button so authored missions run through the exact same loader.
    pub fn load_mission_file(&mut self, mission: &MissionFile) -> Result<(), String> {
        if !(1.0..=6.0).contains(&mission.field_scale) {
            return Err("invalid battlefield scale".into());
        }
        if !mission.world.valid() {
            return Err("invalid world layout".into());
        }
        let mut normalized = mission.clone();
        let n = mission.world.size.clamp(96, 512);
        fn resample<T: Copy>(v: &mut Vec<T>, n: usize) -> Result<(), String> {
            if v.is_empty() || v.len() == n * n {
                return Ok(());
            }
            let l = (v.len() as f64).sqrt() as usize;
            if l * l != v.len() {
                return Err("invalid layer dimensions".into());
            }
            *v = (0..n * n)
                .map(|i| v[(i / n * l / n) * l + i % n * l / n])
                .collect();
            Ok(())
        }
        resample(&mut normalized.terrain.obstacles, n)?;
        resample(&mut normalized.terrain.elevation_grid, n)?;
        resample(&mut normalized.terrain.water_grid, n)?;
        let mission = &normalized;
        self.clear_units();
        self.resize_map(mission.world.size.clamp(96, 512));
        self.field_scale = mission.field_scale;
        self.map.elevation = vec![vec![0.0; self.map.size()]; self.map.size()];
        self.map.grid = vec![vec![true; self.map.size()]; self.map.size()];
        self.map.water = vec![vec![false; self.map.size()]; self.map.size()];
        self.map.theme = mission.terrain.theme;
        // Occupancy belongs to entities, and the entities were just despawned.
        // Leaving it set would seal cells closed with nothing there to unseal
        // them, and the mission would load with phantom walls.
        self.map.occupied = vec![vec![false; self.map.size()]; self.map.size()];

        if !mission.terrain.elevation_grid.is_empty() {
            for (idx, val) in mission.terrain.elevation_grid.iter().enumerate() {
                if idx < self.map.size() * self.map.size() {
                    let x = idx % self.map.size();
                    let y = idx / self.map.size();
                    self.map.elevation[x][y] = *val;
                }
            }
        } else {
            for paint in &mission.terrain.elevation_paint {
                self.paint_elevation(paint.x, paint.y, paint.radius, paint.amount);
            }
        }
        if !mission.terrain.water_grid.is_empty() {
            for (idx, is_water) in mission.terrain.water_grid.iter().enumerate() {
                if idx < self.map.size() * self.map.size() {
                    let x = idx % self.map.size();
                    let y = idx / self.map.size();
                    self.map.water[x][y] = *is_water;
                }
            }
        } else {
            // After elevation: `paint_water` sinks the bed, so doing it first would
            // have the basin filled back in by the terrain pass.
            for paint in &mission.terrain.water_paint {
                self.paint_water(paint.x, paint.y, paint.radius, true);
            }
        }
        // Row-major, matching map_grid_row_major and the Dart MapGrid.
        for (idx, blocked) in mission.terrain.obstacles.iter().enumerate() {
            if *blocked && idx < self.map.size() * self.map.size() {
                let x = idx % self.map.size();
                let y = idx / self.map.size();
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
            let _ = self.place_spawn(spawn)?;
        }
        for place in &mission.resources {
            self.place_resource(place)?;
        }
        if let Some(escort) = &mission.escort {
            self.spawn_escort(escort)?;
        }

        self.install_world(&mission.world);
        // Bosses already exist on the map. The generator opens their seal.
        for o in &mission.objectives {
            if let Objective::Reach { x, y, .. } = o
                && let Some(op) = o.operation()
                && !op.squad.is_empty()
                && mission
                    .objectives
                    .iter()
                    .any(|target| target.operation().is_some_and(|t| t.destroy == op.squad))
                && crate::content::content()
                    .get(&op.squad)
                    .is_some_and(|d| matches!(d.faction.alliance(), 1 | 2))
            {
                let spawn = Spawn {
                    def_id: op.squad.clone(),
                    x: *x,
                    y: *y,
                    count: op.count.clamp(1, 24),
                    spread: 0.065,
                    alliance: None,
                };
                for e in self.place_spawn(&spawn)? {
                    let _ = self.world.insert(
                        e,
                        (
                            crate::world::Generated,
                            crate::world::Dormant {
                                position: glam::Vec3::new(*x, *y, 0.),
                            },
                        ),
                    );
                    self.world.get::<&mut CombatStats>(e).unwrap().alliance = 3;
                    self.world.get::<&mut Unit>(e).unwrap().speed = 0.;
                }
            }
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
            requires_headquarters: self.has_player_headquarters(),
            convoy_lost: false,
            next_raid: vec![None; mission.objectives.len()],
            active_file: Some(std::sync::Arc::new(mission.clone())),
            capture_started: vec![None; mission.objectives.len()],
            fired: BTreeSet::new(),
            progress,
            messages: VecDeque::new(),
        });

        // A fresh mission starts on the whole map; the player zooms where they
        // want. Carrying a camera across from the previous mission would be
        // disorienting and hides the board they have just been handed.
        self.set_camera(0.0, 0.0, 1.0);
        self.invalidate_flow_fields();
        self.evaluate_objectives();
        if self.fog_of_war_enabled {
            self.visibility = vec![vec![0; self.map.size()]; self.map.size()];
            self.recompute_visibility();
        }
        Ok(())
    }

    /// Capture the live battlefield (terrain, water, elevation, units,
    /// buildings, resources, treasury) merged with authored story metadata
    /// into a complete, valid `RTSMISSION1` document.
    pub fn export_current_mission(&self, meta: MissionExportMeta) -> MissionFile {
        let obstacles: Vec<bool> = self.map_grid_row_major().into_iter().map(|w| !w).collect();
        let elevation_grid = self.map_elevation_row_major();
        let water_grid = self.map_water_row_major();

        let mut spawns = Vec::new();
        let mut resources = Vec::new();

        for (id, (unit, def_ref)) in self
            .world
            .query::<(&Unit, &crate::game::DefinitionRef)>()
            .iter()
        {
            if self.world.get::<&crate::world::Generated>(id).is_ok() {
                continue;
            }
            if let Ok(res) = self.world.get::<&crate::game::ResourceNode>(id) {
                resources.push(ResourcePlacement {
                    def_id: def_ref.0.to_string(),
                    x: unit.position.x,
                    y: unit.position.y,
                    amount: res.amount_remaining,
                });
                continue;
            }
            if self.world.get::<&Escorted>(id).is_ok() {
                continue;
            }
            let alliance = self.world.get::<&CombatStats>(id).ok().map(|s| s.alliance);
            spawns.push(Spawn {
                def_id: def_ref.0.to_string(),
                x: unit.position.x,
                y: unit.position.y,
                count: 1,
                spread: 0.0,
                alliance,
            });
        }

        let objectives = if meta.objectives.is_empty() {
            vec![Objective::Eliminate {
                label: "Defeat all hostile forces".to_string(),
                alliances: vec![1, 2],
            }]
        } else {
            meta.objectives
        };

        MissionFile {
            veteran_waves: false,
            field_scale: meta.field_scale,
            world: meta.world,
            format: MISSION_FORMAT.to_string(),
            id: meta.id,
            name: meta.name,
            briefing: meta.briefing,
            debriefing: meta.debriefing,
            summary: meta.summary,
            player: PlayerResources {
                gold: self.player_gold,
                aether: self.player_aether,
            },
            terrain: Terrain {
                theme: self.map.theme,
                obstacles,
                elevation_paint: Vec::new(),
                elevation_grid,
                water_paint: Vec::new(),
                water_grid,
            },
            spawns,
            resources,
            objectives,
            triggers: meta.triggers,
            escort: meta.escort,
            requires: meta.requires,
        }
    }

    /// Tactical markers for the currently loaded mission (hold zones, reach/
    /// escort targets, and wave spawn points) so the UI can draw overlays over
    /// the battlefield.
    pub fn active_mission_markers_json(&self) -> String {
        let Some(rt) = self.mission.as_ref() else {
            return "[]".to_string();
        };
        let Some(mission) = rt.active_file.clone().or_else(|| {
            crate::missions::catalogue()
                .get(&rt.mission_id)
                .map(std::sync::Arc::new)
        }) else {
            return "[]".to_string();
        };
        let mut out = Vec::new();
        for o in &mission.objectives {
            match o {
                Objective::HoldZone { label, zone, .. } => {
                    out.push(serde_json::json!({
                        "kind": "hold_zone",
                        "label": label,
                        "x0": zone.x0,
                        "y0": zone.y0,
                        "x1": zone.x1,
                        "y1": zone.y1,
                    }));
                }
                Objective::Reach { label, x, y, .. } => {
                    out.push(serde_json::json!({
                        "kind": "reach",
                        "optional": o.optional(),
                        "label": label,
                        "x": x,
                        "y": y,
                    }));
                }
                Objective::Escort { label, x, y, .. } => {
                    out.push(serde_json::json!({
                        "kind": "escort",
                        "label": label,
                        "x": x,
                        "y": y,
                    }));
                }
                _ => {}
            }
        }
        serde_json::to_string(&out).unwrap_or_else(|_| "[]".to_string())
    }

    fn reinforcements_available(&self, spawn: &crate::missions::Spawn) -> bool {
        let side = spawn.alliance.or_else(|| {
            crate::content::content()
                .get(&spawn.def_id)
                .map(|d| d.faction.alliance())
        });
        if !self.theater.managed || !matches!(side, Some(1 | 2)) {
            return true;
        }
        let mission = self.mission.as_ref().and_then(|runtime| {
            runtime.active_file.clone().or_else(|| {
                crate::missions::catalogue()
                    .get(&runtime.mission_id)
                    .map(std::sync::Arc::new)
            })
        });
        let source = mission.as_ref().and_then(|mission| {
            mission
                .world
                .bases
                .iter()
                .filter(|base| Some(base.alliance) == side)
                .min_by(|a, b| {
                    let distance =
                        |p: [f32; 2]| (p[0] - spawn.x).powi(2) + (p[1] - spawn.y).powi(2);
                    distance(a.home).total_cmp(&distance(b.home))
                })
        });
        // Disconnecting a pump stops the Crown's forced waves from that
        // bank. The hive can still pay for its own defenders.
        source.is_some_and(|source| {
            if let (Some(file), Some(rt)) = (&mission, &self.mission)
                && file.objectives.iter().zip(&rt.progress).any(|(o, p)| {
                    p.complete && o.landmark() == Some(("pump", source.home[0], source.home[1]))
                })
            {
                return false;
            }

            self.world
                .query::<(&crate::world::Base, &CombatStats)>()
                .iter()
                .any(|(_, (base, stats))| {
                    base.plan.alliance == source.alliance
                        && base.plan.home == source.home
                        && stats.hp > 0.0
                })
        })
    }

    fn place_spawn(&mut self, spawn: &crate::missions::Spawn) -> Result<Vec<hecs::Entity>, String> {
        let (id, structure, is_worker) = {
            let table = crate::content::content();
            let def = table
                .get(&spawn.def_id)
                .ok_or_else(|| format!("unknown unit {:?}", spawn.def_id))?;
            (
                crate::content::intern_id(&def.id),
                def.is_structure(),
                def.role == crate::content::Role::Worker,
            )
        };

        let mut spawned = Vec::with_capacity(spawn.count.max(1) as usize);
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
            if is_worker {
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
            spawned.push(entity);
        }
        Ok(spawned)
    }

    fn spawn_escort(&mut self, escort: &crate::missions::Escort) -> Result<(), String> {
        let (id, default_name) = {
            let table = crate::content::content();
            let def = table
                .get(&escort.def_id)
                .ok_or_else(|| format!("escort references unknown unit {:?}", escort.def_id))?;
            (crate::content::intern_id(&def.id), def.name.clone())
        };
        let entity = self.spawn_definition(id, escort.x, escort.y, None);
        let _ = self.world.insert_one(entity, crate::game::FreeUnit);
        let _ = self.world.insert_one(
            entity,
            Escorted {
                label: if escort.label.is_empty() {
                    default_name
                } else {
                    escort.label.clone()
                },
                speed_scale: escort.speed_scale.clamp(0.1, 1.0),
            },
        );
        Ok(())
    }

    fn place_resource(&mut self, place: &crate::missions::ResourcePlacement) -> Result<(), String> {
        let id = {
            let table = crate::content::content();
            let def = table
                .get(&place.def_id)
                .ok_or_else(|| format!("unknown resource {:?}", place.def_id))?;
            crate::content::intern_id(&def.id)
        };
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
        let Some(mission) = rt.active_file.clone().or_else(|| {
            crate::missions::catalogue()
                .get(&rt.mission_id)
                .map(std::sync::Arc::new)
        }) else {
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
                    let mut spawned = false;
                    for mut spawn in wave.spawns {
                        // Scripted reinforcements are authored encounters, not
                        // production orders. A destroyed faction's bases still
                        // cut off its future campaign reinforcements.
                        if !self.reinforcements_available(&spawn) {
                            continue;
                        }
                        // A wave that cannot place is a content bug, but it must
                        // not take the simulation down mid-mission.
                        if mission.veteran_waves
                            && let Some(def) = crate::content::content().get(&spawn.def_id)
                            && matches!(
                                spawn.alliance.unwrap_or_else(|| def.faction.alliance()),
                                1 | 2
                            )
                            && def.speed > 0.0
                            && def.damage > 0.0
                        {
                            // Reinforce each combat group at its own entrance.
                            spawn.count += spawn.count.div_ceil(2).min(6);
                        }
                        if let Ok(entities) = self.place_spawn(&spawn) {
                            spawned |= !entities.is_empty();
                            for entity in entities {
                                let is_mobile = self
                                    .world
                                    .get::<&Unit>(entity)
                                    .map(|u| u.speed > 0.0)
                                    .unwrap_or(false);
                                if is_mobile {
                                    let pos = self.world.get::<&Unit>(entity).unwrap().position;
                                    let (x, y) = self.world_to_grid(pos);
                                    if !self.map.is_walkable(x, y)
                                        && let Some(exit) = self
                                            .walkable_neighbours(pos, self.escape_radius_cells(pos))
                                            .first()
                                        && let Ok(mut unit) = self.world.get::<&mut Unit>(entity)
                                    {
                                        unit.position = *exit;
                                    }
                                    let _ = self.world.insert_one(entity, crate::game::WaveRaider);
                                }
                            }
                            self.record_alert(glam::Vec3::new(spawn.x, spawn.y, 0.0));
                        }
                    }
                    if spawned
                        && !label.is_empty()
                        && let Some(rt) = self.mission.as_mut()
                    {
                        rt.messages.push_back(label);
                        self.push_audio("radio_message", 0, false);
                    }
                }
                crate::missions::Trigger::Message { text, .. } => {
                    if let Some(rt) = self.mission.as_mut() {
                        rt.messages.push_back(text);
                        self.push_audio("radio_message", 0, false);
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
        let Some(mission) = rt.active_file.clone().or_else(|| {
            crate::missions::catalogue()
                .get(&rt.mission_id)
                .map(std::sync::Arc::new)
        }) else {
            return;
        };

        let now = self.tick_count as f32 / 60.0;
        let mut updates: Vec<ObjectiveProgress> = Vec::with_capacity(mission.objectives.len());

        for objective in &mission.objectives {
            let mut update = self.evaluate_one(objective, now);
            // A temporary lull between waves cannot permanently clear a faction.
            if let Objective::Eliminate { alliances, .. } = objective
                && update.complete
                && !self.theater.managed
                && mission.triggers.iter().enumerate().any(|(index, trigger)| {
                    let Trigger::SpawnWave { wave, .. } = trigger else {
                        return false;
                    };
                    !rt.fired.contains(&index)
                        && wave.spawns.iter().any(|spawn| {
                            spawn
                                .alliance
                                .or_else(|| {
                                    crate::content::content()
                                        .get(&spawn.def_id)
                                        .map(|d| d.faction.alliance())
                                })
                                .is_some_and(|a| alliances.contains(&a))
                        })
                })
            {
                update.complete = false;
                update.fraction = None;
                update.detail = "Reinforcements incoming".into();
            }
            updates.push(update);
        }

        let mut truck_lost = false;
        for (i, o) in mission.objectives.iter().enumerate() {
            if let Objective::Reach { landmark, x, y, .. } = o
                && landmark == "truck"
                && updates[i].detail != "waiting"
                && !self.mission.as_ref().unwrap().progress[i].complete
            {
                let fraction = self.mission.as_ref().unwrap().progress[i]
                    .fraction
                    .unwrap_or_default();
                let (pos, facing) =
                    if let Some(road) = o.operation().and_then(|op| op.crossing.as_ref()) {
                        road.pose(fraction)
                    } else {
                        (
                            glam::Vec3::new(
                                x + (0.095 - 0.275 * fraction) / self.field_scale,
                                y + 0.057 / self.field_scale,
                                0.,
                            ),
                            std::f32::consts::PI,
                        )
                    };
                let e = if let Some(e) = self.theater.truck {
                    e
                } else {
                    let e = self.spawn_definition("vanguard_supply_truck", pos.x, pos.y, None);
                    self.theater.truck = Some(e);
                    let _ = self
                        .world
                        .insert(e, (crate::world::Generated, crate::game::FreeUnit));
                    e
                };
                if let Ok(mut u) = self.world.get::<&mut Unit>(e) {
                    if u.position != pos {
                        u.last_step = pos - u.position;
                        u.moved_at = self.tick_count;
                        u.stride_distance += u.position.distance(pos);
                    }
                    u.position = pos;
                    u.facing = facing;
                }
                if let Ok(s) = self.world.get::<&CombatStats>(e) {
                    truck_lost = s.hp <= 0.;
                    let blocked =
                        self.world
                            .query::<(&Unit, &CombatStats)>()
                            .iter()
                            .any(|(_, (u, t))| {
                                matches!(t.alliance, 1 | 2)
                                    && t.hp > 0.
                                    && u.position.distance(pos) < 0.13 / self.field_scale
                            });
                    updates[i].complete &= !blocked;
                    let escort_count = updates[i].detail.clone();
                    updates[i].detail = format!(
                        "Truck {:.0}/{:.0} HP · {} · {escort_count} escorts",
                        s.hp.max(0.),
                        s.max_hp,
                        if blocked {
                            "Ambushed"
                        } else if s.hp < s.max_hp * 0.4 {
                            "Send a gatherer"
                        } else if updates[i].complete {
                            "Rolling"
                        } else {
                            "Needs cover"
                        }
                    );
                } else {
                    truck_lost = true;
                }
                if truck_lost {
                    updates[i].complete = false;
                    updates[i].detail = "Convoy destroyed".into()
                }
            }
        }
        // Two kinds of clock, both driven from the same per-objective start time
        // so neither can measure from the wrong origin.
        //
        // A capture window opens when its requirement is met; a `Survive` with an
        // `after` opens when the objective it names completes. Both run before
        // the latch, because the window is what completes the objective.
        if let Some(rt) = self.mission.as_mut() {
            rt.capture_started.resize(mission.objectives.len(), None);
            for (i, objective) in mission.objectives.iter().enumerate() {
                // A `Survive` waiting on another objective starts its own clock
                // the moment that objective completes, not at mission start. It
                // measured `now / seconds` against absolute mission time, so a
                // delivery at t=20s left the hold already two-thirds spent.
                if objective.survive_after().is_some() {
                    let seconds = objective.duration_seconds().unwrap_or(0.0);
                    let (complete, fraction) = advance_clock(
                        &mut rt.capture_started[i],
                        updates[i].detail != "waiting",
                        now,
                        seconds,
                    );
                    if updates[i].detail == "waiting" {
                        continue;
                    }
                    updates[i].complete = complete;
                    updates[i].fraction = Some(fraction);
                    updates[i].detail = format!(
                        "{:.0}s / {:.0}s",
                        (fraction * seconds).min(seconds),
                        seconds
                    );
                    continue;
                }

                if updates[i].detail == "waiting" {
                    continue;
                }
                let Some(seconds) = objective.capture_seconds().filter(|s| *s > 0.0) else {
                    continue;
                };
                let met = updates[i].complete;
                // A stopped truck waits for cover at its current position.
                let (complete, fraction) = if matches!(objective, Objective::Reach { landmark, .. } if landmark == "truck")
                {
                    let elapsed = rt.progress[i].fraction.unwrap_or_default() * seconds;
                    if met {
                        rt.capture_started[i].get_or_insert(now - elapsed);
                        advance_clock(&mut rt.capture_started[i], true, now, seconds)
                    } else {
                        rt.capture_started[i] = None;
                        (false, rt.progress[i].fraction.unwrap_or_default())
                    }
                } else {
                    advance_clock(&mut rt.capture_started[i], met, now, seconds)
                };
                updates[i].complete = complete;
                updates[i].fraction = Some(fraction);
                if complete
                    && let Some(road) = objective.operation().and_then(|op| op.crossing.as_ref())
                    && let Some(id) = self.theater.truck
                    && let Ok(mut unit) = self.world.get::<&mut Unit>(id)
                {
                    (unit.position, unit.facing) = road.pose(1.);
                    updates[i].detail = "Home at the relief station".into();
                    continue;
                }
                let timer = format!("{:.0}/{:.0}s", (fraction * seconds).floor(), seconds);
                if matches!(
                    objective,
                    Objective::HoldZone { .. } | Objective::Reach { .. }
                ) {
                    updates[i].detail.push_str(&format!(" · {timer}"));
                } else if met {
                    updates[i].detail = format!("Convoy secured · {timer}");
                }
            }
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
            // Keep the completed numbers even if escorts leave the marker.
            //
            // Matched by index, not by label. `updates` is built by walking
            // `mission.objectives` in order and a mission's objective list is
            // fixed once loaded, so index N is the same objective on every tick;
            // labels are authored text and are not unique by construction.
            for (i, update) in updates.iter_mut().enumerate() {
                if !matches!(mission.objectives[i], Objective::Eliminate { .. })
                    && let Some(previous) = rt.progress.get(i).filter(|p| p.complete)
                {
                    *update = previous.clone();
                }
            }
            rt.convoy_lost = truck_lost
                || mission
                    .objectives
                    .iter()
                    .zip(&updates)
                    .any(|(o, p)| matches!(o, Objective::Escort { .. }) && !p.complete)
                    && self.world.query::<&Escorted>().iter().next().is_none();
            let mut actions = Vec::new();
            for (i, objective) in mission.objectives.iter().enumerate() {
                let Objective::Reach {
                    x,
                    y,
                    operation: Some(op),
                    ..
                } = objective
                else {
                    continue;
                };
                if rt.progress[i].complete || updates[i].detail == "waiting" {
                    continue;
                }
                if updates[i].complete {
                    let [tx, ty] = op
                        .crossing
                        .as_ref()
                        .map_or([*x, *y], |road| *road.lane.last().unwrap());
                    actions.push((tx, ty, op.as_ref(), false));
                } else if !op.raid.is_empty() {
                    let period = u64::from(op.interval.max(10)) * 60;
                    // The convoy clock pauses with Six. A stalled truck cannot
                    // trigger a stream of ambushes at the same bend.
                    let clock = if op.crossing.is_some() {
                        (updates[i].fraction.unwrap_or_default()
                            * objective.capture_seconds().unwrap_or_default()
                            * 60.)
                            .round() as u64
                    } else {
                        self.tick_count
                    };
                    let next = rt.next_raid[i].get_or_insert(clock + period);
                    if clock >= *next {
                        *next = clock + period;
                        if let Some(road) = &op.crossing {
                            let leg = usize::from(updates[i].fraction.unwrap_or_default() >= 0.5);
                            let guarded = leg == 1
                                && !road.guard.is_empty()
                                && mission.objectives.iter().zip(&updates).any(
                                    |(goal, progress)| {
                                        progress.complete
                                            && goal
                                                .operation()
                                                .is_some_and(|reward| reward.award == road.guard)
                                    },
                                );
                            if !guarded {
                                let [ax, ay] = road.approaches[leg];
                                actions.push((ax, ay, op.as_ref(), true));
                            }
                        } else {
                            actions.push((*x, *y, op.as_ref(), true));
                        }
                    }
                }
            }
            rt.progress = updates;
            for (x, y, op, raid) in actions {
                self.resolve_operation(x, y, op, raid);
            }
        }
    }

    fn resolve_operation(&mut self, x: f32, y: f32, op: &Operation, raid: bool) {
        if !raid {
            self.player_gold = self.player_gold.saturating_add(op.gold);
            if let Some([tx, ty]) = op.lure {
                // Move living packs away from the evacuation, leaving their hives intact.
                let runners: Vec<_> = self
                    .world
                    .query::<(&Unit, &CombatStats)>()
                    .iter()
                    .filter(|(_, (u, c))| {
                        c.alliance == 1 && c.hp > 0. && u.speed > 0. && c.damage > 0.
                    })
                    .map(|(id, (u, _))| (id, u.position))
                    .collect();
                for (id, start) in runners {
                    if let Some(path) = self.find_path(start, glam::Vec3::new(tx, ty, 0.)) {
                        let _ = self.world.remove_one::<crate::game::FlowTarget>(id);
                        let _ = self.world.remove_one::<crate::world::Orders>(id);
                        let _ = self.world.insert_one(id, crate::game::Path(path));
                    }
                }
            }
            if let Some([tx, ty]) = op.evacuation.or(op.brood_exit) {
                let convoy = Spawn {
                    def_id: if op.brood_exit.is_some() {
                        "swarm_spawnling"
                    } else {
                        "vanguard_worker"
                    }
                    .into(),
                    x,
                    y,
                    count: 3,
                    spread: 0.06,
                    alliance: Some(3),
                };
                if let Ok(ids) = self.place_spawn(&convoy) {
                    for id in ids {
                        if op.brood_exit.is_none() {
                            let _ = self.world.insert_one(id, EvacuationTruck);
                        } else if let Ok(mut stats) = self.world.get::<&mut CombatStats>(id) {
                            stats.attack_range = 0.;
                        }
                        let start = self.world.get::<&Unit>(id).unwrap().position;
                        if let Some(path) = self.find_path(start, glam::Vec3::new(tx, ty, 0.)) {
                            let _ = self.world.remove_one::<crate::game::Gatherer>(id);
                            let _ = self.world.insert_one(id, crate::game::Path(path));
                        }
                    }
                }
            }
            if op.passage {
                // A worker builds an eastbound deck from the signal post.
                // Match both banks, leaving the channel intact beside it.
                let n = self.map.size() as i32;
                let (cx, cy) = self.world_to_grid(glam::Vec3::new(x + 0.14, y, 0.));
                let radius = (0.10 * n as f32) as i32;
                let half_width = if op.worker { radius / 4 } else { radius };
                let left = (cx - radius).max(0) as usize;
                let right = (cx + radius).min(n - 1) as usize;
                for b in (cy - half_width).max(0)..=(cy + half_width).min(n - 1) {
                    let b = b as usize;
                    let west = self.map.elevation[left][b];
                    let east = self.map.elevation[right][b];
                    for a in left..=right {
                        if !op.worker
                            && (a as i32 - cx).pow(2) + (b as i32 - cy).pow(2) > radius.pow(2)
                        {
                            continue;
                        }
                        self.map.grid[a][b] = true;
                        self.map.water[a][b] = false;
                        if op.worker {
                            let t = (a - left) as f32 / (right - left) as f32;
                            self.map.elevation[a][b] = west + t * (east - west);
                            self.theater.surfaces[a][b] = 3;
                        }
                    }
                }
                self.invalidate_flow_fields();
            }
            let mut message = &op.radio;
            if op.veteran_present && !op.veteran_unit.is_empty() {
                let _ = self.place_spawn(&Spawn {
                    def_id: op.veteran_unit.clone(),
                    x,
                    y,
                    count: 2,
                    spread: 0.08,
                    alliance: None,
                });
                message = &op.veteran_radio;
            }
            if !message.is_empty()
                && let Some(rt) = self.mission.as_mut()
            {
                rt.messages.push_back(message.clone());
                self.push_audio("radio_message", 0, false);
            }
        }
        let unit = if raid { &op.raid } else { &op.squad };
        if unit.is_empty() {
            return;
        }
        let spawn = Spawn {
            def_id: unit.clone(),
            x,
            y,
            count: if raid { 2 } else { op.count.clamp(1, 24) },
            spread: 0.065,
            alliance: None,
        };
        if !raid {
            let sealed: Vec<_> = self
                .world
                .query::<(&crate::world::Dormant, &crate::game::DefinitionRef)>()
                .iter()
                .filter(|(_, (d, id))| id.0 == unit && d.position == glam::Vec3::new(x, y, 0.))
                .map(|(e, _)| e)
                .collect();
            if !sealed.is_empty() {
                let table = crate::content::content();
                let def = table.require(unit);
                for e in sealed {
                    let _ = self.world.remove_one::<crate::world::Dormant>(e);
                    self.world.get::<&mut CombatStats>(e).unwrap().alliance =
                        def.faction.alliance();
                    self.world.get::<&mut Unit>(e).unwrap().speed = def.speed / self.field_scale;
                }
                return;
            }
        }
        // Road ambushers emerge at their authored entrance just like a scripted
        // wave. Ordinary raids still use the faction's production queue.
        if raid && op.crossing.is_some() {
            if !self.reinforcements_available(&spawn) {
                return;
            }
        } else if self.requisition(&spawn, "") {
            return;
        }
        if let Ok(ids) = self.place_spawn(&spawn)
            && raid
        {
            for id in ids {
                let _ = self.world.insert_one(id, crate::game::WaveRaider);
            }
            self.record_alert(glam::Vec3::new(x, y, 0.));
        }
    }

    fn evaluate_one(&self, objective: &crate::missions::Objective, now: f32) -> ObjectiveProgress {
        let label = objective_label(objective);

        for dep in objective.dependencies() {
            let ready = self
                .mission
                .as_ref()
                .map(|rt| rt.progress.iter().any(|p| p.label == dep && p.complete))
                .unwrap_or(false);
            if !ready {
                return ObjectiveProgress {
                    label,
                    complete: false,
                    fraction: Some(0.0),
                    detail: "waiting".to_string(),
                };
            }
        }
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
                // The clock starts when the objective it names completes.
                //
                // A hold is a defence of something, and without this the two run
                // in parallel from the first second: mission 2 asked for 30s of
                // survival from t=0 and 30s of delivery, so the hold was over
                // before the convoy arrived and the objective was satisfied by
                // outlasting the clock rather than by holding anything.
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

            crate::missions::Objective::HoldZone { zone, required, .. } => {
                let required = (*required).max(1) as usize;
                let inside = self
                    .world
                    .query::<(&Unit, &CombatStats)>()
                    .iter()
                    .filter(|(id, (unit, stats))| {
                        stats.alliance == PLAYER_ALLIANCE
                            && stats.hp > 0.0
                            && self.is_mobile(*id)
                            && zone.contains(unit.position.x, unit.position.y)
                    })
                    .count();
                ObjectiveProgress {
                    label,
                    complete: inside >= required,
                    fraction: Some((inside as f32 / required as f32).min(1.0)),
                    detail: format!("{}/{required} in zone", inside.min(required)),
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

                // The escorted unit itself, by identity, at the marker.
                let radius = marker_radius_world();
                let at_marker =
                    |p: glam::Vec3| (p.x - x).abs() < radius && (p.y - y).abs() < radius;
                let convoy_home = self
                    .world
                    .query::<(&crate::game::Unit, &Escorted)>()
                    .iter()
                    .any(|(_, (unit, _))| at_marker(unit.position));

                // And, if it was lost, whether anything can stand in for it.
                //
                // The escorted unit is the objective, so its identity is what
                // matters -- a recruit of the same type is only a substitute if
                // the player could have trained one in the first place. Where
                // nothing produces the definition there is no replacement to be
                // had, and the mission is about keeping that one unit alive.
                let escorted_def = self
                    .world
                    .query::<(&crate::game::Unit, &Escorted)>()
                    .iter()
                    .find_map(|(id, _)| {
                        self.world
                            .get::<&crate::game::DefinitionRef>(id)
                            .ok()
                            .map(|d| d.0)
                    });
                let substitutable = escorted_def.is_some_and(is_recruitable);
                let stood_in = convoy_home
                    || (substitutable
                        && escorted_def
                            .map(|d| {
                                self.world
                                    .query::<(&crate::game::Unit, &crate::game::DefinitionRef)>()
                                    .iter()
                                    .any(|(_, (unit, def))| def.0 == d && at_marker(unit.position))
                            })
                            .unwrap_or(false));

                let arrived = at_destination as u32 >= required && stood_in;
                ObjectiveProgress {
                    label,
                    complete: arrived,
                    fraction: Some((at_destination as f32 / required as f32).min(1.0)),
                    detail: format!(
                        "{} / {required} escorts{}",
                        at_destination.min(required as usize),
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
                let op = objective.operation();
                if let Some(op) = op.filter(|o| !o.destroy.is_empty()) {
                    let alive = self
                        .world
                        .query::<(&Unit, &crate::game::DefinitionRef, &CombatStats)>()
                        .iter()
                        .any(|(_, (u, d, s))| {
                            d.0 == op.destroy
                                && s.hp > 0.
                                && (u.speed > 0.
                                    || ((u.position.x - x).abs() < 0.14
                                        && (u.position.y - y).abs() < 0.14))
                        });
                    return ObjectiveProgress {
                        label,
                        complete: !alive,
                        fraction: Some(if alive { 0. } else { 1. }),
                        detail: if alive { "Active" } else { "Destroyed" }.into(),
                    };
                }
                // Buildings do not count as a force arriving at a beacon.
                let required = (*required).max(1);
                let convoy = op.and_then(|o| o.crossing.as_ref()).map(|road| {
                    self.theater
                        .truck
                        .and_then(|id| self.world.get::<&Unit>(id).ok().map(|u| u.position))
                        .unwrap_or_else(|| road.pose(0.).0)
                });
                let reached = self
                    .world
                    .query::<(&Unit, &CombatStats)>()
                    .iter()
                    .filter(|(id, (unit, stats))| {
                        stats.alliance == PLAYER_ALLIANCE
                            && stats.hp > 0.0
                            && self.is_mobile(*id)
                            && (!op.is_some_and(|o| o.worker)
                                || self
                                    .world
                                    .get::<&crate::game::DefinitionRef>(*id)
                                    .is_ok_and(|d| d.0 == "vanguard_worker"))
                            && if let Some(truck) = convoy {
                                Some(*id) != self.theater.truck
                                    && unit.position.distance_squared(truck) < 0.12_f32.powi(2)
                            } else {
                                (unit.position.x - x).abs() < 0.12
                                    && (unit.position.y - y).abs() < 0.12
                            }
                    })
                    .count();

                ObjectiveProgress {
                    label,
                    complete: reached as u32 >= required,
                    fraction: Some((reached as f32 / required as f32).min(1.0)),
                    detail: format!("{} / {required}", reached.min(required as usize)),
                }
            }
        }
    }

    /// Objectives are all complete?
    pub fn objectives_complete(&self) -> bool {
        let Some(rt) = self.mission.as_ref() else {
            return false;
        };
        let Some(mission) = &rt.active_file else {
            return false;
        };
        !rt.progress.is_empty()
            && rt
                .progress
                .iter()
                .zip(&mission.objectives)
                .all(|(p, o)| p.complete || o.optional())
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

impl GameState {}

#[cfg(test)]
mod clock_tests {
    use super::advance_clock;

    #[test]
    fn a_capture_opens_when_the_requirement_is_met_and_fills_over_time() {
        let mut started = None;
        // Not met: no clock, no progress.
        assert_eq!(advance_clock(&mut started, false, 0.0, 10.0), (false, 0.0));
        assert!(started.is_none());

        // Met: opens at zero, not at wherever the mission happens to be.
        let (done, f) = advance_clock(&mut started, true, 5.0, 10.0);
        assert_eq!(
            (done, f),
            (false, 0.0),
            "the window must not inherit prior time"
        );

        let (done, f) = advance_clock(&mut started, true, 10.0, 10.0);
        assert_eq!(
            (done, f),
            (false, 0.5),
            "five seconds into a ten second window is half of it, not all of it"
        );

        let (done, f) = advance_clock(&mut started, true, 15.0, 10.0);
        assert_eq!((done, f), (true, 1.0), "fraction must be clamped");
    }

    #[test]
    fn a_capture_closes_when_the_requirement_stops_being_met() {
        let mut started = None;
        advance_clock(&mut started, true, 0.0, 10.0);
        advance_clock(&mut started, true, 8.0, 10.0);

        // Contested: the window closes rather than pausing.
        assert_eq!(advance_clock(&mut started, false, 9.0, 10.0), (false, 0.0));
        assert!(started.is_none(), "a closed window must forget its start");

        // Re-met: it starts again from zero, so the position has to be genuinely
        // held for ten seconds rather than accumulating across the interruption.
        let (done, f) = advance_clock(&mut started, true, 12.0, 10.0);
        assert_eq!((done, f), (false, 0.0), "a re-opened window starts at zero");
        let (done, f) = advance_clock(&mut started, true, 15.0, 10.0);
        assert_eq!(
            (done, f),
            (false, 0.3),
            "three seconds into the fresh window"
        );
    }

    #[test]
    fn a_zero_length_clock_is_already_complete() {
        let mut started = None;
        assert_eq!(advance_clock(&mut started, true, 0.0, 0.0), (true, 1.0));
    }
}

#[cfg(test)]
mod parse_tests {
    use super::*;

    #[test]
    fn a_survive_objective_parses_its_after_dependency() {
        let text = r#"{"type":"survive","label":"Hold","seconds":30.0,"after":"Deliver"}"#;
        let parsed: Objective = serde_json::from_str(text).expect("survive parses");
        assert_eq!(
            parsed.survive_after(),
            Some("Deliver"),
            "after must survive the parse"
        );
    }
}
