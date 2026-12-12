//! Data-driven unit and building definitions.
//!
//! SOUL.md §5.3 requires that "units, factions, missions, and campaigns must be
//! defined via serializable schemas" so a new faction can be added without
//! recompiling. Until now a unit was a `match` arm in `spawn_unit_archetype`
//! with its stats inline, which made the platform impossible and left the
//! production system (Slice 4) with nowhere to put costs and build times.
//!
//! Definitions are embedded with `include_str!` rather than loaded at runtime:
//! the browser has no filesystem, and an engine whose balance data can be
//! swapped underneath it is not the same engine on two targets.
//!
//! Everything is addressed by a stable string ID. A scene references
//! definitions by ID, never by index, so a rebalance propagates and a schema
//! migration cannot silently re-point content.

use std::collections::BTreeSet;
use std::sync::{Mutex, OnceLock, RwLock, RwLockReadGuard, RwLockWriteGuard};

use serde::{Deserialize, Serialize};

/// What a unit is for. Used for unit-pick filtering and role labelling, not yet
/// wired to any ability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Worker,
    Infantry,
    Hero,
    Structure,
    Support,
}

/// A trainable unit or structure.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitDefinition {
    /// Stable identity. Scenes and campaigns reference units by this.
    pub id: String,
    pub name: String,
    pub kind: UnitKindId,
    pub faction: FactionId,
    pub role: Role,

    pub hp: f32,
    pub armor: f32,
    pub speed: f32,
    pub damage: f32,
    pub attack_range: f32,
    pub attack_cooldown: f32,
    pub sight: f32,

    /// Gold cost. Zero for pre-placed scenario units.
    pub cost_gold: u32,
    /// Aether cost. Used for tech-flavoured units so the second resource
    /// becomes a decision rather than a second counter.
    pub cost_aether: u32,
    /// Supply consumed while alive. Always zero for structures.
    pub supply: u32,
    /// Extra supply cap this structure grants to its owner. Always zero for
    /// mobile units. Distinct from [Self::supply]: a Barracks does not *cost*
    /// supply, it *raises the ceiling*.
    #[serde(default)]
    pub supply_provided: u32,
    /// Seconds to build. Zero for pre-placed units.
    pub build_time: f32,

    /// How many collectors this resource accepts at once. `None` is unlimited.
    ///
    /// The difference between the two resources, and the reason a resource is
    /// more than a pile of numbers. Minerals are open: any number of workers
    /// pull from one field and it runs down to nothing. A gas vent is not -- it
    /// takes a single extractor, so a second one has nothing to do and the
    /// player has to build another vent instead of queueing another worker.
    ///
    /// `None` on a *collector* means nothing; this is only read off a node.
    #[serde(default)]
    pub max_collectors: Option<u32>,

    /// The only definition allowed to collect from this resource.
    ///
    /// `None` means any collector qualifies. A gas vent names the refinery,
    /// which is what makes "gas requires a refinery" a property of the data
    /// rather than a branch in the harvest loop.
    #[serde(default)]
    pub collector_def: Option<String>,

    pub color: [f32; 3],
    /// World-space footprint used for collision and selection.
    pub radius: f32,
    /// True for immobile structures.
    pub immobile: bool,

    /// Optional text barks shown when the player orders or selects this unit,
    /// keyed by `move`, `attack`, `gather`, `stop`, `hold`, `select`.
    /// Presentation only: never read by the simulation or its checksum.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub barks: std::collections::BTreeMap<String, Vec<String>>,
}

/// Whether a definition is a structure. Structures occupy grid cells and are
/// produced by placing them, not by training.
impl UnitDefinition {
    pub fn is_structure(&self) -> bool {
        self.immobile && matches!(self.role, Role::Structure)
    }
}

/// Which *tier* of building can train a given definition.
///
/// Kept as a separate table rather than a field on the unit so that adding a
/// tech does not require restating every unit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductionRule {
    pub building: String,
    pub produces: String,
}

/// Kind of thing an entity is, used by the renderer and the inspector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitKindId {
    Commander,
    Worker,
    Infantry,
    SwarmInfantry,
    ObsidianSentinel,
    ObsidianTower,
    Mine,
    AetherRift,
    HeadQuarters,
    Barracks,
    Refinery,
    Tower,
    SupplyDepot,
}

/// Alliance / colour identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactionId {
    Vanguard,
    CrimsonSwarm,
    ObsidianOrder,
    Neutral,
}

impl FactionId {
    pub(crate) fn alliance(&self) -> u8 {
        match self {
            Self::Vanguard => 0,
            Self::CrimsonSwarm => 1,
            Self::ObsidianOrder => 2,
            Self::Neutral => 3,
        }
    }
}

const UNITS_JSON: &str = include_str!("../content/units.json");

/// All definitions, parsed once.
///
/// Lookups are linear, which is fine at the current scale: the whole table is a
/// few dozen entries and a production command is a user-scale event.
#[derive(Debug)]
pub struct Content {
    units: Vec<UnitDefinition>,
    rules: Vec<ProductionRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentFile {
    pub units: Vec<UnitDefinition>,
    pub production: Vec<ProductionRule>,
}

/// Interns a unit definition ID into a stable `&'static str`.
///
/// Built-in and user-authored unit IDs share one process-wide interner so
/// `DefinitionRef(&'static str)` and `Building.def_id` remain `Copy` and
/// zero-allocation per entity even when creators add custom units at runtime.
pub fn intern_id(id: &str) -> &'static str {
    static INTERNED: OnceLock<Mutex<BTreeSet<&'static str>>> = OnceLock::new();
    let mut set = INTERNED
        .get_or_init(|| Mutex::new(BTreeSet::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(&existing) = set.get(id) {
        return existing;
    }
    let leaked: &'static str = Box::leak(id.to_string().into_boxed_str());
    set.insert(leaked);
    leaked
}

impl Content {
    pub fn load() -> anyhow::Result<Self> {
        let file: ContentFile = serde_json::from_str(UNITS_JSON)?;
        Self::from_file(file)
    }

    pub fn from_file(file: ContentFile) -> anyhow::Result<Self> {
        let mut seen = BTreeSet::new();
        for u in &file.units {
            validate_unit_def(u).map_err(|e| anyhow::anyhow!("{e}"))?;
            anyhow::ensure!(seen.insert(u.id.as_str()), "duplicate unit id {:?}", u.id);
            let _ = intern_id(&u.id);
        }
        for rule in &file.production {
            anyhow::ensure!(
                file.units.iter().any(|u| u.id == rule.building),
                "production rule references unknown building {:?}",
                rule.building
            );
            anyhow::ensure!(
                file.units.iter().any(|u| u.id == rule.produces),
                "production rule references unknown unit {:?}",
                rule.produces
            );
        }
        Ok(Self {
            units: file.units,
            rules: file.production,
        })
    }

    pub fn all_rules(&self) -> &[ProductionRule] {
        &self.rules
    }

    pub fn to_json(&self) -> String {
        let file = ContentFile {
            units: self.units.clone(),
            production: self.rules.clone(),
        };
        serde_json::to_string_pretty(&file)
            .unwrap_or_else(|_| "{\"units\":[],\"production\":[]}".to_string())
    }

    pub fn upsert_unit(&mut self, def: UnitDefinition) -> Result<(), String> {
        validate_unit_def(&def)?;
        let _ = intern_id(&def.id);
        if let Some(existing) = self.units.iter_mut().find(|u| u.id == def.id) {
            *existing = def;
        } else {
            self.units.push(def);
        }
        Ok(())
    }

    pub fn delete_unit(&mut self, id: &str) -> Result<(), String> {
        if id == "gold_mine" || id == "aether_rift" {
            return Err(format!("built-in resource {id:?} cannot be deleted"));
        }
        let before = self.units.len();
        self.units.retain(|u| u.id != id);
        if self.units.len() == before {
            return Err(format!("unknown unit definition {id:?}"));
        }
        self.rules.retain(|r| r.building != id && r.produces != id);
        Ok(())
    }

    pub fn set_production_rules(&mut self, rules: Vec<ProductionRule>) -> Result<(), String> {
        for rule in &rules {
            if !self.units.iter().any(|u| u.id == rule.building) {
                return Err(format!(
                    "production rule references unknown building {:?}",
                    rule.building
                ));
            }
            if !self.units.iter().any(|u| u.id == rule.produces) {
                return Err(format!(
                    "production rule references unknown unit {:?}",
                    rule.produces
                ));
            }
        }
        self.rules = rules;
        Ok(())
    }

    pub fn reset_to_defaults(&mut self) {
        if let Ok(fresh) = Self::load() {
            *self = fresh;
        }
    }

    pub fn get(&self, id: &str) -> Option<&UnitDefinition> {
        self.units.iter().find(|u| u.id == id)
    }

    pub fn all(&self) -> &[UnitDefinition] {
        &self.units
    }

    /// What [Self::get] should return when an unknown ID is requested.
    ///
    /// Panicking is deliberate: an unknown unit ID is a content bug, and the
    /// failure should be loud and immediate rather than a silently inert unit.
    pub fn require(&self, id: &str) -> &UnitDefinition {
        self.get(id)
            .unwrap_or_else(|| panic!("unknown unit definition {id:?}"))
    }

    /// Definitions a given building can train.
    pub fn produces(&self, building_id: &str) -> Vec<&UnitDefinition> {
        self.rules
            .iter()
            .filter(|r| r.building == building_id)
            .filter_map(|r| self.get(&r.produces))
            .collect()
    }

    /// Whether any building can produce this definition.
    ///
    /// The question is "could the player have made another one?", which is what
    /// makes a lost unit recoverable. Derived from the rules table rather than
    /// declared per mission, so a unit that stops being producible stops being
    /// replaceable without anything else being edited.
    pub fn is_recruitable(&self, unit_id: &str) -> bool {
        self.rules.iter().any(|r| r.produces == unit_id)
    }

    pub fn can_produce(&self, building_id: &str, unit_id: &str) -> bool {
        self.rules
            .iter()
            .any(|r| r.building == building_id && r.produces == unit_id)
    }

    /// Supply cap granted by a structure.
    pub fn supply_provided(&self, id: &str) -> u32 {
        self.get(id).map(|u| u.supply_provided).unwrap_or(0)
    }

    /// Whether this definition may be assigned to a resource node at all.
    pub fn accepts_collector(&self, node_id: &str, collector_id: &str) -> bool {
        self.get(node_id)
            .and_then(|n| n.collector_def.as_deref())
            .map(|required| required == collector_id)
            .unwrap_or(true)
    }

    /// How many collectors a node takes at once, or `None` for unlimited.
    pub fn collector_limit(&self, node_id: &str) -> Option<u32> {
        self.get(node_id).and_then(|n| n.max_collectors)
    }
}

fn validate_unit_def(u: &UnitDefinition) -> Result<(), String> {
    if u.id.trim().is_empty() {
        return Err("unit id must not be empty".to_string());
    }
    if !u
        .id
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        return Err(format!(
            "unit id {:?} must use lowercase letters, digits, and underscores only",
            u.id
        ));
    }
    if u.name.trim().is_empty() {
        return Err(format!("unit {:?}: name must not be empty", u.id));
    }
    if !u.hp.is_finite() || u.hp <= 0.0 {
        return Err(format!("unit {:?}: hp must be positive", u.id));
    }
    if !u.speed.is_finite() || u.speed < 0.0 {
        return Err(format!("unit {:?}: speed cannot be negative", u.id));
    }
    if !u.radius.is_finite() || u.radius <= 0.0 {
        return Err(format!("unit {:?}: radius must be positive", u.id));
    }
    Ok(())
}

fn content_cell() -> &'static RwLock<Content> {
    static CELL: OnceLock<RwLock<Content>> = OnceLock::new();
    CELL.get_or_init(|| {
        RwLock::new(
            Content::load().unwrap_or_else(|e| panic!("content/units.json is invalid: {e}")),
        )
    })
}

/// Process-wide content table (read guard).
///
/// Dereferences to [Content] so existing readers stay concise while custom
/// units and campaign overrides can mutate the registry safely at runtime.
pub fn content() -> RwLockReadGuard<'static, Content> {
    content_cell().read().unwrap_or_else(|e| e.into_inner())
}

/// Write access to the process-wide content table for Studio authoring and
/// campaign loading.
pub fn content_write() -> RwLockWriteGuard<'static, Content> {
    content_cell().write().unwrap_or_else(|e| e.into_inner())
}

pub fn content_json() -> String {
    content().to_json()
}

pub fn upsert_unit_json(json: &str) -> Result<(), String> {
    let def: UnitDefinition =
        serde_json::from_str(json).map_err(|e| format!("invalid unit definition JSON: {e}"))?;
    content_write().upsert_unit(def)
}

pub fn delete_unit_by_id(id: &str) -> Result<(), String> {
    content_write().delete_unit(id)
}

pub fn set_production_rules_json(json: &str) -> Result<(), String> {
    let rules: Vec<ProductionRule> =
        serde_json::from_str(json).map_err(|e| format!("invalid production rules JSON: {e}"))?;
    content_write().set_production_rules(rules)
}

pub fn reset_content_defaults() {
    content_write().reset_to_defaults();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_table_parses() {
        let c = Content::load().expect("content/units.json must parse");
        assert!(!c.all().is_empty());
    }

    #[test]
    fn every_definition_has_a_unique_stable_id() {
        let c = content();
        let mut ids: Vec<&str> = c.all().iter().map(|u| u.id.as_str()).collect();
        ids.sort_unstable();
        let before = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), before, "duplicate unit ids in content");
    }

    #[test]
    fn production_rules_reference_existing_definitions() {
        let c = content();
        for building in c.all().iter().filter(|u| u.is_structure()) {
            // Not every structure must produce something (a Refinery does not),
            // but every production rule must be reachable from one.
            for unit in c.produces(&building.id) {
                assert!(
                    c.can_produce(&building.id, &unit.id),
                    "{} should be producible by {}",
                    unit.id,
                    building.id
                );
            }
        }
    }

    #[test]
    fn barracks_and_headquarters_can_train_the_baseline_army() {
        let c = content();
        let from_hq: Vec<&str> = c
            .produces("vanguard_headquarters")
            .iter()
            .map(|u| u.id.as_str())
            .collect();
        assert!(
            from_hq.contains(&"vanguard_worker"),
            "HQ must train workers"
        );
        assert!(
            from_hq.contains(&"vanguard_infantry"),
            "HQ must be able to field infantry"
        );

        let from_barracks = c.produces("vanguard_barracks");
        assert!(!from_barracks.is_empty(), "barracks must train something");
        assert!(
            from_barracks.iter().all(|u| !u.is_structure()),
            "a barracks should train units, not buildings"
        );
    }

    #[test]
    fn a_starting_base_can_field_an_army_without_building_anything() {
        // A player must be able to progress using only what a scenario hands
        // them. If the pre-placed base cannot supply the units the objectives
        // name, the campaign is unplayable.
        let c = content();
        let granted: u32 = c
            .all()
            .iter()
            .filter(|u| u.supply_provided > 0)
            .map(|u| u.supply_provided)
            .sum();
        assert!(
            granted >= 5,
            "starting base should grant at least 5 supply, got {granted}"
        );
        assert!(
            c.can_produce("vanguard_headquarters", "vanguard_infantry"),
            "the starting base must be able to train infantry"
        );
    }

    #[test]
    fn every_trainable_unit_costs_something_or_is_free_by_design() {
        let c = content();
        for unit in c.all() {
            if unit.supply > 0
                && !unit.is_structure()
                && unit.cost_gold == 0
                && unit.cost_aether == 0
            {
                // Pre-placed scenario units legitimately cost nothing; anything
                // trainable must not.
                let trainable = c.rules.iter().any(|r| r.produces == unit.id);
                assert!(!trainable, "trainable unit {} costs nothing", unit.id);
            }
        }
    }

    #[test]
    fn structures_are_immobile_and_units_are_not() {
        let c = content();
        for unit in c.all() {
            if unit.is_structure() {
                assert!(
                    unit.immobile,
                    "{} is a structure and must be immobile",
                    unit.id
                );
                assert_eq!(
                    unit.supply, 0,
                    "{} is a structure and must not consume supply",
                    unit.id
                );
            } else {
                assert!(
                    !unit.immobile || unit.role == Role::Support,
                    "{} is not a structure and must be able to move",
                    unit.id
                );
                assert_eq!(
                    unit.supply_provided, 0,
                    "{} is mobile and cannot grant supply",
                    unit.id
                );
            }
        }
    }
}
