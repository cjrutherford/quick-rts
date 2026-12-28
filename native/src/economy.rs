//! Slice 4 — economy and production.
//!
//! Three systems that make resources mean something:
//!
//! * **supply** — a cap derived from owned production buildings, so expanding
//!   the base is what lets you field more units.
//! * **production** — a per-building queue that charges gold up front, takes
//!   real time, and delivers the finished unit to the building's rally point.
//! * **harvest** — a worker is a delivery loop, not a stat: mine, carry,
//!   return to a refinery, deposit. Interrupted cargo is lost, which is what
//!   makes a raid on your miners actually hurt.
//!
//! Identity always comes from `DefinitionRef`, never from colour, so a system
//! asking "is this a refinery" reads a field instead of scanning the world.

use std::collections::BTreeSet;

use crate::content::{self, FactionId, UnitDefinition};
use crate::diagnostics;
use crate::game::{
    CombatStats, DefinitionRef, FreeUnit, GameState, Gatherer, MAP_SIZE, PLAYER_ALLIANCE,
    ResourceNode, ResourceType, Unit,
};
use glam::Vec3;

/// Hard ceiling on the player's supply, however many depots they own.
///
/// Depots raise the cap, so without a ceiling supply stops being a constraint at
/// all: gold buys its way past every fight and base layout stops mattering. 200
/// is twenty depots from a starting 5 -- enough that a committed player reaches
/// it, few enough that a casual one does not stumble into it.
///
/// At module level rather than on `GameState` so the rule has one name that the
/// economy, the tests and the UI can all point at.
pub const MAX_PLAYER_SUPPLY: u32 = 200;

/// How close a refinery must be to a vent to draw from it.
///
/// In cells, for the same reason marker radii are: a world-unit range changes
/// meaning when the grid does, and this number is a gameplay constraint rather
/// than a physical one. Four cells leaves room to lay a base around the vent
/// without demanding pixel placement.
pub const EXTRACT_RANGE_CELLS: f32 = 4.0;

/// Why a collector was refused a node.
///
/// Carried as text rather than only a bool so the player is told *why* -- "that
/// needs a refinery" is actionable and "invalid order" is not. A refused order
/// that gives no reason is indistinguishable from a bug.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    NotACollector,
    /// The node only admits one definition, and this is not it.
    WrongCollector,
    /// The node is already full.
    Saturated,
    /// A structure collector has to be within range of the node.
    OutOfRange,
    /// The node is spent.
    Depleted,
}

impl Refusal {
    pub fn reason(self) -> &'static str {
        match self {
            Refusal::NotACollector => "that cannot collect",
            // Named rather than generic because "gas needs a refinery" is the
            // single most useful sentence the refusal system can say.
            Refusal::WrongCollector => "that needs a refinery beside it",
            Refusal::Saturated => "something is already drawing from that",
            Refusal::OutOfRange => "build closer to it first",
            Refusal::Depleted => "that is exhausted",
        }
    }
}

/// A structure that can produce units.
#[derive(Debug, Clone)]
pub struct Building {
    /// Stable content ID, duplicated from `DefinitionRef` so the queue can be
    /// read without a second world lookup.
    pub def_id: &'static str,
    /// Where finished units walk to before taking orders.
    pub rally: Option<Vec3>,
    /// Upcoming units, oldest first. Always at most `MAX_QUEUE`.
    pub queue: Vec<ProductionItem>,
    /// Seconds of build time already banked on the head of the queue.
    pub build_progress: f32,
}

/// What a harvest tick needs to remember about one worker, gathered up front so
/// the simulation is not mutably borrowed while it is being updated.
type HarvesterSnapshot = (
    hecs::Entity,
    Vec3,
    Option<hecs::Entity>,
    f32,
    ResourceKind,
    u32,
    Option<hecs::Entity>,
);

impl Building {
    pub fn new(def_id: &'static str) -> Self {
        Self {
            def_id,
            rally: None,
            queue: Vec::new(),
            build_progress: 0.0,
        }
    }
}

/// One queued unit.
#[derive(Debug, Clone)]
pub struct ProductionItem {
    pub def_id: &'static str,
    /// Build time not yet banked.
    pub remaining: f32,
    pub paid_gold: u32,
    pub paid_aether: u32,
}

impl Building {
    /// Is this a resource drop-off point?
    ///
    /// Asked through the building rather than by comparing a string at the
    /// call site, so renaming the definition cannot silently orphan workers.
    pub fn is_refinery(&self) -> bool {
        self.def_id == REFINERY_DEF_ID
    }
}

/// The one definition workers deliver to.
pub const REFINERY_DEF_ID: &str = "vanguard_refinery";

/// Queue depth: one item building plus this many waiting.
pub const MAX_QUEUE: usize = 5;

/// How much one trip carries.
pub const CARGO_CAPACITY: u32 = 20;
const GOLD_CYCLE_SECONDS: f32 = 2.0;
const AETHER_PER_CYCLE: u32 = 5;

/// Slack, in cells, added around a structure's footprint for delivery.
///
/// A worker routes to a walkable *neighbour*, so it legitimately stops one
/// cell outside the footprint. Fixed constants get this wrong as soon as
/// buildings differ in size, and a worker that has arrived but cannot unload
/// oscillates at its destination forever.
const HANDOFF_SLACK_CELLS: f32 = 1.5;

/// Resource in transit. `amount == 0` means empty-handed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceKind {
    Gold,
    Aether,
}

impl ResourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ResourceKind::Gold => "gold",
            ResourceKind::Aether => "aether",
        }
    }
}

/// Harvested material a worker is carrying, and where it is headed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cargo {
    pub kind: ResourceKind,
    pub amount: u32,
    /// Fixed once a trip starts so a worker cannot re-target mid-journey.
    pub delivery_target: Option<hecs::Entity>,
}

/// Why a production order was refused.
///
/// Refusals are named rather than silently dropped: the UI has to be able to
/// tell the player *why* the button did nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProductionError {
    InsufficientGold,
    InsufficientAether,
    SupplyBlocked,
    NotProducible,
    QueueFull,
    NothingQueued,
    NoSuchBuilding,
    BlockedTerrain,
}

impl ProductionError {
    pub fn as_str(self) -> &'static str {
        match self {
            ProductionError::InsufficientGold => "insufficient gold",
            ProductionError::InsufficientAether => "insufficient aether",
            ProductionError::SupplyBlocked => "supply cap reached",
            ProductionError::NotProducible => "building cannot produce that",
            ProductionError::QueueFull => "production queue is full",
            ProductionError::NothingQueued => "nothing to cancel",
            ProductionError::NoSuchBuilding => "no such building",
            ProductionError::BlockedTerrain => "cannot build there",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProductionRequest {
    Accepted,
    Refused(ProductionError),
}

impl ProductionRequest {
    pub fn is_accepted(self) -> bool {
        matches!(self, ProductionRequest::Accepted)
    }
    pub fn refused(self) -> bool {
        matches!(self, ProductionRequest::Refused(_))
    }
    pub fn error(self) -> Option<ProductionError> {
        match self {
            ProductionRequest::Accepted => None,
            ProductionRequest::Refused(e) => Some(e),
        }
    }
}

impl GameState {
    /// Supply cap granted by friendly buildings, recomputed every call.
    ///
    /// Not cached: buildings are destroyed mid-fight and the cap has to drop
    /// on the same tick.
    pub fn supply_cap(&self) -> u32 {
        let content = content::content();
        self.world
            .query::<&DefinitionRef>()
            .iter()
            .map(|(_, def)| def.0)
            .filter(|id| is_player_definition(id))
            .map(|id| content.supply_provided(id))
            .sum::<u32>()
            .min(MAX_PLAYER_SUPPLY)
    }

    /// Supply committed to live trained units and queued recruits.
    ///
    /// Scenario-given units are excluded: supply is paid when a unit is
    /// trained, so a mission that starts the player with an army must not open
    /// with the cap already exceeded.
    pub fn supply_used(&self) -> u32 {
        let content = content::content();

        // Collected separately rather than queried as `Option<&FreeUnit>`: a
        // query for a component the entity may or may not have is not something
        // hecs expresses, and asking for `&Option<FreeUnit>` instead matches
        // only entities holding an actual `Option` component, which is none.
        let free: BTreeSet<hecs::Entity> = self
            .world
            .query::<&FreeUnit>()
            .iter()
            .map(|(id, _)| id)
            .collect();

        let reserved: u32 = self
            .world
            .query::<(&Building, &CombatStats)>()
            .iter()
            .filter(|(_, (_, stats))| stats.alliance == PLAYER_ALLIANCE)
            .map(|(_, (b, _))| {
                b.queue
                    .iter()
                    .map(|q| content.require(q.def_id).supply)
                    .sum::<u32>()
            })
            .sum();
        reserved
            + self
                .world
                .query::<(&DefinitionRef, &CombatStats)>()
                .iter()
                .filter(|(id, (_, stats))| stats.alliance == PLAYER_ALLIANCE && !free.contains(id))
                .map(|(_, (def, _))| content.require(def.0).supply)
                .sum::<u32>()
    }

    pub fn supply_remaining(&self) -> u32 {
        self.supply_cap().saturating_sub(self.supply_used())
    }

    /// Queue a unit in a building, charging gold and aether immediately.
    ///
    /// Charging up front makes a queue a commitment. The supply check happens
    /// before payment so a refused order never touches the treasury.
    pub fn queue_production(&mut self, building: hecs::Entity, def_id: &str) -> ProductionRequest {
        let table = content::content();
        let Some(def) = table.get(def_id) else {
            return ProductionRequest::Refused(ProductionError::NotProducible);
        };

        let Some((actual_id, rally_queue_len)) = self
            .world
            .get::<&Building>(building)
            .ok()
            .map(|b| (b.def_id, b.queue.len()))
        else {
            return ProductionRequest::Refused(ProductionError::NoSuchBuilding);
        };

        if matches!(def_id, "vanguard_plating" | "vanguard_optics")
            && (self.theater.tech.contains(&def_id)
                || self
                    .world
                    .query::<&Building>()
                    .iter()
                    .any(|(_, b)| b.queue.iter().any(|q| q.def_id == def_id)))
        {
            return ProductionRequest::Refused(ProductionError::NotProducible);
        }
        if !table.can_produce(actual_id, def_id) {
            return ProductionRequest::Refused(ProductionError::NotProducible);
        }
        if rally_queue_len >= MAX_QUEUE {
            return ProductionRequest::Refused(ProductionError::QueueFull);
        }
        if self.player_gold < def.cost_gold {
            return ProductionRequest::Refused(ProductionError::InsufficientGold);
        }
        if self.player_aether < def.cost_aether {
            return ProductionRequest::Refused(ProductionError::InsufficientAether);
        }
        if def.supply > 0 && self.supply_remaining() < def.supply {
            return ProductionRequest::Refused(ProductionError::SupplyBlocked);
        }

        let cost_gold = def.cost_gold;
        let cost_aether = def.cost_aether;
        let build_time = def.build_time;
        let stable_id: &'static str = content::intern_id(&def.id);
        drop(table);

        if let Ok(mut b) = self.world.get::<&mut Building>(building) {
            b.queue.push(ProductionItem {
                def_id: stable_id,
                remaining: build_time,
                paid_gold: cost_gold,
                paid_aether: cost_aether,
            });
        }
        self.player_gold -= cost_gold;
        self.player_gold_spent += cost_gold as u64;
        self.player_aether -= cost_aether;
        ProductionRequest::Accepted
    }

    /// Cancel the head of a queue, refunding the unbuilt fraction.
    ///
    /// A nearly-finished unit refunds almost nothing, so the queue is a
    /// commitment but not a trap.
    pub fn cancel_production(&mut self, building: hecs::Entity) -> ProductionRequest {
        let Some(item) = self
            .world
            .get::<&Building>(building)
            .ok()
            .and_then(|b| b.queue.first().cloned())
        else {
            return ProductionRequest::Refused(if self.world.get::<&Building>(building).is_ok() {
                ProductionError::NothingQueued
            } else {
                ProductionError::NoSuchBuilding
            });
        };

        let build_time = content::content().require(item.def_id).build_time;
        let built_fraction = if build_time > 0.0 {
            ((build_time - item.remaining) / build_time).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let refund_gold = (item.paid_gold as f32 * (1.0 - built_fraction)) as u32;
        let refund_aether = (item.paid_aether as f32 * (1.0 - built_fraction)) as u32;

        if let Ok(mut b) = self.world.get::<&mut Building>(building) {
            b.queue.remove(0);
            if b.queue.is_empty() {
                b.build_progress = 0.0;
            }
        }
        self.player_gold += refund_gold;
        // Give the unspent portion back as "not spent", so cancelling a unit
        // does not leave the objective counting money that was never used.
        self.player_gold_spent = self.player_gold_spent.saturating_sub(refund_gold as u64);
        self.player_aether += refund_aether;
        ProductionRequest::Accepted
    }

    pub fn set_rally_point(&mut self, building: hecs::Entity, x: f32, y: f32) -> ProductionRequest {
        let (gx, gy) = self.world_to_grid(Vec3::new(x, y, 0.0));
        if !(-1.0..=1.0).contains(&x) || !(-1.0..=1.0).contains(&y) || !self.map.is_walkable(gx, gy)
        {
            return ProductionRequest::Refused(ProductionError::BlockedTerrain);
        }
        let ok = match self.world.get::<&mut Building>(building) {
            Ok(mut b) => {
                b.rally = Some(Vec3::new(x, y, 0.0));
                true
            }
            Err(_) => false,
        };
        if ok {
            self.push_order_ping(Vec3::new(x, y, 0.0), [1.0, 0.85, 0.30]);
            self.push_audio("order_move", 0, false);
            ProductionRequest::Accepted
        } else {
            ProductionRequest::Refused(ProductionError::NoSuchBuilding)
        }
    }

    /// Is this footprint clear of terrain, other structures and resource nodes?
    pub fn can_place_at(&self, def: &UnitDefinition, x: f32, y: f32) -> bool {
        let (cx, cy) = self.world_to_grid(Vec3::new(x, y, 0.0));
        let r = footprint_radius_cells(
            def.radius / self.field_scale * self.map.size() as f32 / MAP_SIZE as f32,
        );
        if cx - r < 0
            || cy - r < 0
            || cx + r >= self.map.size() as i32
            || cy + r >= self.map.size() as i32
        {
            return false;
        }
        for dx in -r..=r {
            for dy in -r..=r {
                let (gx, gy) = (cx + dx, cy + dy);
                // Terrain only: an occupied cell is caught by the node check
                // below, and refusing on `is_walkable` would also refuse on
                // terrain that is legal to build on top of.
                if !self.map.grid[gx as usize][gy as usize] {
                    return false;
                }
            }
        }
        !self.structure_at(x, y, def)
    }

    /// Is any structure or resource node overlapping this footprint?
    fn structure_at(&self, x: f32, y: f32, building: &UnitDefinition) -> bool {
        let center = Vec3::new(x, y, 0.0);
        let mut hit = false;
        let table = content::content();
        for (id, (other, def_ref)) in self.world.query::<(&Unit, &DefinitionRef)>().iter() {
            let Some(def) = table.get(def_ref.0) else {
                continue;
            };
            if !def.is_structure() {
                continue;
            }
            // The refinery footprint plus the vent radius exceeds extraction
            // range. Allow it to straddle a free rift, never another building.
            if building.id == REFINERY_DEF_ID
                && def.kind == content::UnitKindId::AetherRift
                && other.position.distance(center) <= self.collect_range()
                && self
                    .world
                    .get::<&ResourceNode>(id)
                    .is_ok_and(|node| node.amount_remaining > 0)
                && self.collectors_on(id) == 0
            {
                continue;
            }
            let combined = (def.radius + building.radius) / self.field_scale;
            if other.position.distance(center) < combined {
                hit = true;
                break;
            }
        }
        hit
    }

    /// Place a player structure. Structures bypass the queue: you position
    /// them yourself, so there is nothing to wait for.
    pub fn place_structure(&mut self, def_id: &str, x: f32, y: f32) -> ProductionRequest {
        let table = content::content();
        let Some(def) = table.get(def_id) else {
            return ProductionRequest::Refused(ProductionError::NotProducible);
        };
        if !def.is_structure() {
            return ProductionRequest::Refused(ProductionError::NotProducible);
        }
        if self.player_gold < def.cost_gold {
            return ProductionRequest::Refused(ProductionError::InsufficientGold);
        }
        if self.player_aether < def.cost_aether {
            return ProductionRequest::Refused(ProductionError::InsufficientAether);
        }
        if !self.can_place_at(def, x, y) {
            return ProductionRequest::Refused(ProductionError::BlockedTerrain);
        }

        self.player_gold -= def.cost_gold;
        self.player_gold_spent += def.cost_gold as u64;
        self.player_aether -= def.cost_aether;
        let stable_id: &'static str = content::intern_id(&def.id);
        drop(table);
        let structure = self.spawn_definition(stable_id, x, y, Some(Building::new(stable_id)));
        // Field fortifications and industrial sites go up in stages. Queue orders
        // immediately, but leave the line idle until assembly is finished.
        if matches!(
            stable_id,
            "vanguard_wall"
                | "vanguard_gate"
                | "vanguard_lab"
                | "vanguard_foundry"
                | "vanguard_barracks"
                | "vanguard_tower"
        ) {
            let total = content::content().require(stable_id).build_time.max(1.);
            let damage = {
                let mut stats = self.world.get::<&mut CombatStats>(structure).unwrap();
                stats.hp *= 0.25;
                std::mem::take(&mut stats.damage)
            };
            let _ = self.world.insert_one(
                structure,
                crate::world::Construction {
                    remaining: total,
                    total,
                    damage,
                },
            );
        }
        // A refinery is also a gold drop-off. Only attach it when a free
        // vent is within reach, using the same rules as a manual order.
        if stable_id == REFINERY_DEF_ID {
            let pos = Vec3::new(x, y, 0.0);
            let nearest = self
                .world
                .query::<(&Unit, &ResourceNode)>()
                .iter()
                .filter(|(id, (_, node))| {
                    node.resource_type == ResourceType::Aether
                        && self.check_collect(structure, *id).is_ok()
                })
                .map(|(id, (unit, _))| (id, unit.position.distance_squared(pos)))
                .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
            if let Some((vent, _)) = nearest {
                let _ = self.order_collect(structure, vent);
            }
        }
        self.push_order_ping(Vec3::new(x, y, 0.0), [0.35, 0.96, 0.85]);
        self.push_audio("build_placed", 0, true);
        ProductionRequest::Accepted
    }

    /// Describe a legal placement before the player commits the gold.
    pub fn placement_hint(&self, def_id: &str, x: f32, y: f32) -> &'static str {
        if def_id != REFINERY_DEF_ID {
            return match def_id {
                "vanguard_gate" => "Friendly passage · blocks enemy troops",
                "vanguard_wall" => "Blocks movement · leave space for a gate",
                "vanguard_foundry" => "Trains artillery and tanks · gatherers speed assembly",
                "vanguard_lab" => "Army-wide upgrades · gatherers speed assembly",
                "vanguard_barracks" | "vanguard_tower" => "Nearby gatherers speed assembly",
                _ => "",
            };
        }
        let site = Vec3::new(x, y, 0.0);
        if self
            .world
            .query::<(&Unit, &ResourceNode)>()
            .iter()
            .any(|(id, (unit, node))| {
                node.resource_type == ResourceType::Aether
                    && node.amount_remaining > 0
                    && unit.position.distance(site) <= self.collect_range()
                    && self.collectors_on(id) == 0
            })
        {
            "Aether extraction + gold drop-off"
        } else {
            "Gold drop-off only · Find a cyan rift for Aether"
        }
    }

    /// How far a collector must be from a node, in world units.
    fn collect_range(&self) -> f32 {
        EXTRACT_RANGE_CELLS * (2.0 / crate::game::MAP_SIZE as f32)
    }

    /// Collectors currently assigned to a node.
    ///
    /// Counts both kinds, because the limit is on the node rather than on the
    /// collector: a vent that admits one extractor is full whether the one is a
    /// refinery or a worker that got there first.
    pub fn collectors_on(&self, node: hecs::Entity) -> usize {
        let mut n = 0;
        for (_, g) in self.world.query::<&Gatherer>().iter() {
            if g.target_mine == Some(node) {
                n += 1;
            }
        }
        for (_, e) in self.world.query::<&crate::game::Extractor>().iter() {
            if e.node == node {
                n += 1;
            }
        }
        n
    }

    /// Whether this collector may be assigned to this node, and why not.
    ///
    /// The whole resource model in one predicate, so the answer cannot differ
    /// between the order path, the inspector and the harvest tick.
    pub fn check_collect(
        &self,
        collector: hecs::Entity,
        node: hecs::Entity,
    ) -> Result<(), Refusal> {
        let Ok(node_res) = self.world.get::<&crate::game::ResourceNode>(node) else {
            return Err(Refusal::Depleted);
        };
        if node_res.amount_remaining == 0 {
            return Err(Refusal::Depleted);
        }
        let node_def = self
            .world
            .get::<&DefinitionRef>(node)
            .map(|d| d.0)
            .unwrap_or("");
        let collector_def = match self.world.get::<&DefinitionRef>(collector) {
            Ok(d) => d.0,
            Err(_) => return Err(Refusal::NotACollector),
        };

        // A structure is an extractor; anything with a hold is a gatherer.
        let is_structure = crate::content::content()
            .get(collector_def)
            .map(|d| d.is_structure())
            .unwrap_or(false);

        if !self.world.get::<&Cargo>(collector).is_ok() && !is_structure {
            return Err(Refusal::NotACollector);
        }

        let table = content::content();
        if !table.accepts_collector(node_def, collector_def) {
            return Err(Refusal::WrongCollector);
        }
        if let Some(limit) = table.collector_limit(node_def)
            && self.collectors_on(node) as u32 >= limit
        {
            return Err(Refusal::Saturated);
        }
        // Only a structure has to stand next to the node. A gatherer walks.
        if is_structure {
            let a = self.world.get::<&Unit>(collector).ok().map(|u| u.position);
            let b = self.world.get::<&Unit>(node).ok().map(|u| u.position);
            if let (Some(a), Some(b)) = (a, b)
                && (a - b).length() > self.collect_range()
            {
                return Err(Refusal::OutOfRange);
            }
        }
        Ok(())
    }

    /// Send a collector to a node: a worker walks, a refinery attaches.
    ///
    /// One entry point for both, because the order the player gives is the same
    /// gesture -- right-click the resource -- and the difference is what the node
    /// accepts, not what the player chose.
    pub fn order_collect(
        &mut self,
        collector: hecs::Entity,
        node: hecs::Entity,
    ) -> Result<(), Refusal> {
        self.check_collect(collector, node)?;
        let is_structure = self
            .world
            .get::<&DefinitionRef>(collector)
            .ok()
            .map(|d| d.0)
            .and_then(|id| content::content().get(id).map(|def| def.is_structure()))
            .unwrap_or(false);

        if is_structure {
            // Extracting, not gathering: no cargo and no trip home.
            let _ = self.world.remove_one::<Gatherer>(collector);
            let _ = self.world.remove_one::<crate::game::Extractor>(collector);
            let _ = self.world.insert_one(
                collector,
                crate::game::Extractor {
                    node,
                    cooldown: 0.0,
                },
            );
            return Ok(());
        }

        let _ = self.world.remove_one::<crate::game::Extractor>(collector);
        // Movement and Stop cancel a gathering assignment. A new order must
        // restore it, even if the worker is still carrying a previous load.
        let _ = self.world.remove_one::<crate::game::FlowTarget>(collector);
        let _ = self.world.remove_one::<crate::game::Path>(collector);
        let _ = self.world.remove_one::<crate::game::RouteGoal>(collector);
        if let Ok(mut worker) = self.world.get::<&mut Gatherer>(collector) {
            worker.target_mine = Some(node);
        } else {
            let _ = self.world.insert_one(
                collector,
                Gatherer {
                    target_mine: Some(node),
                    harvest_cooldown: 0.0,
                },
            );
        }
        if let Ok(mut stance) = self.world.get::<&mut crate::game::UnitStance>(collector) {
            stance.0 = crate::game::Stance::Idle;
        }
        // tick_harvest routes loaded workers home before visiting the new node.
        Ok(())
    }

    /// Remove a building and hand its cells back to the terrain.
    pub fn demolish_building(&mut self, building: hecs::Entity) -> bool {
        let Some((pos, alliance, def_id)) = self
            .world
            .get::<&Unit>(building)
            .ok()
            .zip(self.world.get::<&CombatStats>(building).ok())
            .zip(self.world.get::<&DefinitionRef>(building).ok())
            .map(|((u, c), d)| (u.position, c.alliance, d.0))
        else {
            return false;
        };
        if alliance != PLAYER_ALLIANCE || self.world.get::<&Building>(building).is_err() {
            return false;
        }

        let def_radius = content::content().require(def_id).radius;
        let (cx, cy) = self.world_to_grid(pos);
        let r = footprint_radius_cells(
            def_radius / self.field_scale * self.map.size() as f32 / MAP_SIZE as f32,
        );

        if def_id == "vanguard_gate" {
            return self.world.despawn(building).is_ok();
        }
        // Despawn first, and only release the footprint if it actually worked.
        //
        // The order matters. Releasing occupancy before the despawn means a
        // failed despawn leaves a building standing on ground the map believes
        // is free -- so the player could place a second structure on top of the
        // first, and neither would be visible to the other. That is worse than
        // refusing the demolition, so this propagates the failure instead.
        if self.world.despawn(building).is_err() {
            diagnostics::error(
                "economy",
                format!("could not despawn building {building:?}; keeping its footprint reserved"),
            );
            return false;
        }

        for dx in -r..=r {
            for dy in -r..=r {
                let (gx, gy) = (cx + dx, cy + dy);
                if gx < 0 || gx >= self.map.size() as i32 || gy < 0 || gy >= self.map.size() as i32
                {
                    continue;
                }
                self.map.occupied[gx as usize][gy as usize] = false;
            }
        }

        // Walkability changed, so every cached route is now suspect.
        self.invalidate_flow_fields();
        true
    }
}

/// Cells a radius covers, given a 20x20 grid over the [-1, 1] world.
pub fn footprint_radius_cells(radius: f32) -> i32 {
    let cell = 2.0 / MAP_SIZE as f32;
    (radius / cell).ceil() as i32
}

pub fn is_player_definition(def_id: &str) -> bool {
    let table = content::content();
    table
        .get(def_id)
        .map(|d| d.faction == FactionId::Vanguard)
        .unwrap_or(false)
}

impl GameState {
    /// Advance every production queue and deliver finished units to the rally.
    ///
    /// One item builds at a time per building; the rest wait. Payment already
    /// happened at queue time, so this only moves the clock and spawns.
    pub fn tick_production(&mut self, dt: f32) {
        let buildings: Vec<hecs::Entity> = self
            .world
            .query::<&mut Building>()
            .iter()
            .map(|(id, _)| id)
            .collect();

        for building in buildings {
            if self
                .world
                .get::<&crate::world::Construction>(building)
                .is_ok()
            {
                continue;
            }
            // Collect what completes this tick before mutating, so the world
            // is not borrowed across the spawn.
            let mut completed: Option<(hecs::Entity, &'static str, Option<Vec3>)> = None;

            if let Ok(mut b) = self.world.get::<&mut Building>(building) {
                if b.queue.is_empty() {
                    b.build_progress = 0.0;
                } else {
                    // Bank progress on the head, then see if it is done.
                    // Scoped borrows so the head and the building's own fields
                    // are not both mutably borrowed at once.
                    b.queue[0].remaining -= dt;
                    b.build_progress += dt;
                    if b.queue[0].remaining <= 0.0 {
                        let done = b.queue.remove(0);
                        let rally = b.rally;
                        if b.queue.is_empty() {
                            b.build_progress = 0.0;
                        }
                        completed = Some((building, done.def_id, rally));
                    }
                }
            }

            if let Some((producer, def_id, rally)) = completed {
                self.deliver_from_building(producer, def_id, rally);
            }
        }
    }

    /// Leave the producer on its nearest walkable edge, then travel to
    /// the flag. A blocked destination must never teleport a recruit.
    fn deliver_from_building(
        &mut self,
        producer: hecs::Entity,
        def_id: &'static str,
        rally: Option<Vec3>,
    ) {
        let Ok(origin) = self.world.get::<&Unit>(producer).map(|u| u.position) else {
            return;
        };
        if matches!(def_id, "vanguard_plating" | "vanguard_optics") {
            self.theater.tech.push(def_id);
            for (_, stats) in self.world.query_mut::<&mut CombatStats>() {
                if stats.alliance == 0 {
                    crate::world::upgrade(stats, def_id)
                }
            }
            self.push_audio("unit_trained", 0, false);
            return;
        }
        let exits = self.walkable_neighbours(origin, self.escape_radius_cells(origin) + 3);
        let spawn_at = exits.first().copied().unwrap_or(origin);
        let recruit = self.spawn_definition(def_id, spawn_at.x, spawn_at.y, None);
        if let Some(goal) = rally
            && let Some(route) = self.find_path(spawn_at, goal)
        {
            let _ = self.world.insert_one(recruit, crate::game::Path(route));
        }
        self.push_order_ping(spawn_at, [0.35, 1.0, 0.55]);
        self.push_audio("unit_trained", 0, false);
    }

    /// Worker delivery loop.
    ///
    /// Mine -> carry -> walk to a refinery -> deposit. Cargo is credited to the
    /// treasury only on arrival, so a worker killed in transit loses the load,
    /// and a worker with no refinery left is stuck carrying it. That is the
    /// point: defending the trip is a real decision.
    /// Structures attached to a node draw from it directly.
    ///
    /// A separate pass from [`Self::tick_harvest`] because the two are different
    /// activities, not two branches of one: a gatherer carries a hold home, an
    /// extractor cannot move and has no hold, so the only thing it can do is
    /// credit the treasury where it stands. The vent's one-collector limit is
    /// enforced when the order is given, not here -- by the time this runs the
    /// attachment is already legal.
    pub fn tick_extract(&mut self, dt: f32) {
        let attached: Vec<(hecs::Entity, hecs::Entity, f32)> = self
            .world
            .query::<&crate::game::Extractor>()
            .iter()
            .map(|(id, e)| (id, e.node, e.cooldown))
            .collect();
        if attached.is_empty() {
            return;
        }

        let mut taken: Vec<(hecs::Entity, u32, ResourceKind)> = Vec::new();
        let mut cooldown_updates: Vec<(hecs::Entity, f32)> = Vec::new();
        let mut drop: Vec<hecs::Entity> = Vec::new();

        for (id, node, cooldown) in attached {
            let Ok(res) = self.world.get::<&crate::game::ResourceNode>(node) else {
                drop.push(id);
                continue;
            };
            if res.amount_remaining == 0 {
                // The vent is spent. The extractor is not broken, it is idle --
                // a building the player placed should not vanish because the
                // resource under it ran out.
                cooldown_updates.push((id, 0.0));
                continue;
            }
            let kind = match res.resource_type {
                ResourceType::Gold => ResourceKind::Gold,
                ResourceType::Aether => ResourceKind::Aether,
            };
            let next = cooldown - dt;
            if next > 0.0 {
                cooldown_updates.push((id, next));
                continue;
            }
            let per_cycle = match res.resource_type {
                ResourceType::Gold => CARGO_CAPACITY,
                ResourceType::Aether => AETHER_PER_CYCLE,
            };
            let actually = per_cycle.min(res.amount_remaining);
            taken.push((node, actually, kind));
            cooldown_updates.push((id, 1.0));
        }

        for (id, c) in cooldown_updates {
            let _ = self.world.insert_one(
                id,
                crate::game::Extractor {
                    node: self
                        .world
                        .get::<&crate::game::Extractor>(id)
                        .map(|e| e.node)
                        .unwrap_or(id),
                    cooldown: c,
                },
            );
        }
        for (node, amount, kind) in taken {
            if let Ok(mut res) = self.world.get::<&mut crate::game::ResourceNode>(node) {
                res.amount_remaining = res.amount_remaining.saturating_sub(amount);
                res.gold_remaining = res.amount_remaining;
            }
            match kind {
                ResourceKind::Gold => self.player_gold += amount,
                ResourceKind::Aether => self.player_aether += amount,
            }
        }
        for id in drop {
            let _ = self.world.remove_one::<crate::game::Extractor>(id);
        }
    }

    pub fn tick_harvest(&mut self, dt: f32) {
        // Named, because a seven-field anonymous tuple is unreviewable. The
        // order is: entity, position, mine, cooldown, kind, resource, home.
        let workers: Vec<HarvesterSnapshot> = self
            .world
            .query::<(&Unit, &Gatherer, &Cargo)>()
            .iter()
            .map(|(id, (u, g, c))| {
                (
                    id,
                    u.position,
                    g.target_mine,
                    g.harvest_cooldown,
                    c.kind,
                    c.amount,
                    c.delivery_target,
                )
            })
            .collect();

        let mut depleted = Vec::new();
        let mut set_path: Vec<(hecs::Entity, Vec3, Vec<Vec3>)> = Vec::new();
        let mut deposit = Vec::new();
        let mut cargo_updates = Vec::new();
        let mut gatherer_updates = Vec::new();

        for (id, pos, target_mine, cooldown, kind, amount, delivery) in workers {
            // Travel counts toward the mining cycle. Overlapping pickup and
            // delivery ranges must never allow a fresh load every few frames.
            let cooldown = (cooldown - dt).max(0.0);
            gatherer_updates.push((id, target_mine, cooldown));
            // Carrying something: get it home.
            if amount > 0 {
                if let Some(refinery) = delivery {
                    let refinery_pos = self.world.get::<&Unit>(refinery).ok().map(|u| u.position);
                    let range = self.handoff_range(refinery);
                    match refinery_pos {
                        Some(rp) if (rp - pos).length() <= range => {
                            deposit.push((id, kind, amount));
                            cargo_updates.push((
                                id,
                                Cargo {
                                    kind,
                                    amount: 0,
                                    delivery_target: None,
                                },
                            ));
                        }
                        Some(rp) => {
                            if self.needs_route(id, rp)
                                && let Some((_, path)) = self.route_to_structure(pos, rp)
                            {
                                // Record the intent (the refinery), not the
                                // resolved waypoint, so later ticks can tell
                                // "still walking" from "wrong destination".
                                set_path.push((id, rp, path));
                            }
                        }
                        None => {
                            // Keep the load and look for a surviving drop-off.
                            cargo_updates.push((
                                id,
                                Cargo {
                                    kind,
                                    amount,
                                    delivery_target: None,
                                },
                            ));
                        }
                    }
                    continue;
                }

                // Full (or mine gone) but no refinery chosen yet.
                let refinery = self.nearest_refinery(pos);
                match refinery {
                    Some(r) => {
                        cargo_updates.push((
                            id,
                            Cargo {
                                kind,
                                amount,
                                delivery_target: Some(r),
                            },
                        ));
                        let rp = self
                            .world
                            .get::<&Unit>(r)
                            .map(|u| u.position)
                            .unwrap_or(pos);
                        if self.needs_route(id, rp)
                            && let Some((_, path)) = self.route_to_structure(pos, rp)
                        {
                            set_path.push((id, rp, path));
                        }
                    }
                    None => {
                        // Nowhere to unload; hold the load until a refinery exists.
                        cargo_updates.push((
                            id,
                            Cargo {
                                kind,
                                amount,
                                delivery_target: None,
                            },
                        ));
                    }
                }
                continue;
            }

            // Empty-handed: mine.
            // No assigned resource, no movement.
            //
            // This used to self-start: an idle worker found its own mine, so a
            // scenario that simply placed workers still had an economy. It also
            // meant workers moved with no player order, which is the same thing
            // the escort convoy used to do and is now a rule rather than a
            // convenience -- a unit moves because the player told it to, or
            // because something attacked it. An economy the player did not
            // choose is an economy the player cannot direct, and on a mission
            // that is about funding replacements it quietly decided the build.
            //
            // Cargo is unaffected: a worker already carrying a load still walks
            // it to a refinery, because that is the tail of an order it was given.
            let Some(mine) = target_mine else {
                gatherer_updates.push((id, None, 0.0));
                continue;
            };
            let mine_pos = self.world.get::<&Unit>(mine).ok().map(|u| u.position);
            let Some(mine_pos) = mine_pos else {
                gatherer_updates.push((id, None, 0.0));
                continue;
            };

            if (mine_pos - pos).length() < 0.15 / self.field_scale {
                if cooldown > 0.0 {
                    continue;
                }
                // Reserve this load immediately so simultaneous workers share
                // the last partial hold without duplicating ore.
                let Ok(mut node) = self.world.get::<&mut ResourceNode>(mine) else {
                    continue;
                };
                let (kind, capacity, cycle) = match node.resource_type {
                    ResourceType::Gold => (ResourceKind::Gold, CARGO_CAPACITY, GOLD_CYCLE_SECONDS),
                    ResourceType::Aether => (ResourceKind::Aether, AETHER_PER_CYCLE, 1.0),
                };
                let amount = capacity.min(node.amount_remaining);
                if amount == 0 {
                    continue;
                }
                node.amount_remaining -= amount;
                node.gold_remaining = node.amount_remaining;
                if node.amount_remaining == 0 {
                    depleted.push(mine);
                }
                cargo_updates.push((
                    id,
                    Cargo {
                        kind,
                        amount,
                        delivery_target: None,
                    },
                ));
                gatherer_updates.push((id, Some(mine), cycle));
            } else {
                if self.needs_route(id, mine_pos) {
                    if let Some(path) = self.find_path(pos, mine_pos) {
                        set_path.push((id, mine_pos, path));
                    } else if let Some((_, path)) = self.route_to_structure(pos, mine_pos) {
                        set_path.push((id, mine_pos, path));
                    }
                }
            }
        }

        // Apply, after all reads.
        for (id, goal, path) in set_path {
            // Replace rather than append: an existing path or leftover FlowTarget
            // for a different destination is exactly what strands workers in a
            // tug-of-war. Record what this route was for so `needs_route` can
            // tell "in progress" from "obsolete".
            let _ = self.world.remove_one::<crate::game::FlowTarget>(id);
            let _ = self.world.insert_one(id, crate::game::Path(path));
            let _ = self.world.insert_one(id, crate::game::RouteGoal(goal));
        }
        for (id, cargo) in cargo_updates {
            let _ = self.world.insert_one(id, cargo);
        }
        for (id, mine, cooldown) in gatherer_updates {
            if let Ok(mut g) = self.world.get::<&mut Gatherer>(id) {
                g.target_mine = mine;
                g.harvest_cooldown = cooldown;
            }
        }
        for m in depleted {
            let _ = self.world.despawn(m);
        }
        for (_id, kind, amount) in deposit {
            match kind {
                ResourceKind::Gold => self.player_gold += amount,
                ResourceKind::Aether => self.player_aether += amount,
            }
        }
    }

    /// How close a worker must get to this structure to unload.
    /// How close a worker must get to unload.
    ///
    /// Derived from `escape_radius_cells` -- the same source as the ring
    /// `route_to_structure` searches -- because the two have to agree.
    ///
    /// It used to be `DefinitionRef.radius + slack`, a world distance from the
    /// content tables, while the spot the worker is actually required to stand on
    /// is set by the cells the structure really occupies. Those are different
    /// numbers: at 64x64 the definition said 0.16 (6.6 cells) and the claimed
    /// footprint put the nearest walkable cell 7 cells out, so the range was
    /// shorter than the journey. The worker walked to its destination and stood
    /// there holding a full load forever, one waypoint short of being able to
    /// deposit.
    ///
    /// Sharing the derivation makes the pair correct by construction instead of by
    /// two constants happening to line up.
    pub fn handoff_range(&self, structure: hecs::Entity) -> f32 {
        let cell = 2.0 / self.map.size() as f32;
        let escape = self
            .world
            .get::<&Unit>(structure)
            .ok()
            .map(|u| self.escape_radius_cells(u.position))
            .unwrap_or(0);
        // Cover the diagonal corners of the Chebyshev escape ring as well as
        // orthogonal faces so a worker approaching a corner can always unload.
        escape as f32 * std::f32::consts::SQRT_2 * cell + HANDOFF_SLACK_CELLS * 2. / MAP_SIZE as f32
    }

    /// Nearest friendly refinery, used by workers and by the UI preview.
    pub fn nearest_refinery(&self, from: Vec3) -> Option<hecs::Entity> {
        let mut best: Option<(hecs::Entity, f32)> = None;
        for (id, (unit, def)) in self.world.query::<(&Unit, &DefinitionRef)>().iter() {
            if def.0 != REFINERY_DEF_ID {
                continue;
            }
            let d = (unit.position - from).length();
            if best.map(|(_, bd)| d < bd).unwrap_or(true) {
                best = Some((id, d));
            }
        }
        best.map(|(id, _)| id)
    }
}
