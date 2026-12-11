use crate::diagnostics;
use glam::{Vec2, Vec3};
use hecs::World;
use pathfinding::prelude::astar;
use std::collections::VecDeque;

/// Map grid width and height in cells.
///
/// Raised from 20 to 64. At 20 a cell was a fifth of the map's width, so the
/// terrain read as large flat colour fields -- at the report's 5.6x zoom a single
/// cell filled a quarter of the viewport in one colour, which is most of why the
/// world looked unfinished.
///
/// Format-visible: it changes the on-disk cell count of every `.rtsmap` from 400
/// to 4096. *Not* content-visible: mission terrain is stored as paint operations
/// in world coordinates, so all five missions carried over unedited.
///
/// Four latent bugs had to be fixed first, all the same class -- a world
/// distance written as a cell count, or a count that did not scale:
/// a fixed 3-cell structure search, a handoff range read from the content
/// definition rather than the claimed footprint, brush radii converted with
/// `radius * MAP_SIZE` instead of `radius * MAP_SIZE / 2`, and an escort
/// objective that re-evaluated a live world and so could un-complete itself.
///
/// Mirrored by `MapGrid.size` in `app/lib/src/coords.dart`.
pub const MAP_SIZE: usize = 64;

/// Alliance ID for player-owned entities.
pub const PLAYER_ALLIANCE: u8 = 0;

/// Magic prefix for the current `.rtsmap` payload. Chosen so a stale or foreign
/// file is rejected with a clear error rather than silently reinterpreted.
/// Mirrored by `MapPayload.header` in `app/lib/src/map_payload.dart`.
pub const MAP_FORMAT_HEADER: &str = "RTSMAP2";

/// The header immediately before [MAP_FORMAT_HEADER].
///
/// Still *readable*, deliberately. `RTSMAP2` added the water mask as a fourth
/// line, so a v1 file is a v2 file with an all-false mask appended -- there is
/// nothing in it that cannot be represented. Refusing it would only push authors
/// to run `rts migrate` before they could open work they already had.
pub const MAP_FORMAT_HEADER_V1: &str = "RTSMAP1";

#[derive(Clone)]
pub struct FlowField {
    pub target_grid: (usize, usize),
    pub target_world: Vec3,
    pub integration_field: [[u16; MAP_SIZE]; MAP_SIZE],
    pub vector_field: [[Vec2; MAP_SIZE]; MAP_SIZE],
}

impl FlowField {
    pub fn new(target_grid: (usize, usize), target_world: Vec3, map: &Map) -> Self {
        let mut integration_field = [[u16::MAX; MAP_SIZE]; MAP_SIZE];
        let mut vector_field = [[Vec2::ZERO; MAP_SIZE]; MAP_SIZE];

        let target_x = target_grid.0.clamp(0, MAP_SIZE - 1);
        let target_y = target_grid.1.clamp(0, MAP_SIZE - 1);

        if !map.grid[target_x][target_y] {
            return Self {
                target_grid,
                target_world,
                integration_field,
                vector_field,
            };
        }

        // 1. BFS Integration Field Computation
        let mut queue = VecDeque::new();
        integration_field[target_x][target_y] = 0;
        queue.push_back((target_x, target_y));

        let directions: [(i32, i32, u16); 8] = [
            (1, 0, 10),
            (-1, 0, 10),
            (0, 1, 10),
            (0, -1, 10),
            (1, 1, 14),
            (-1, 1, 14),
            (1, -1, 14),
            (-1, -1, 14),
        ];

        while let Some((cx, cy)) = queue.pop_front() {
            let current_dist = integration_field[cx][cy];

            for &(dx, dy, cost) in &directions {
                let nx = cx as i32 + dx;
                let ny = cy as i32 + dy;

                if nx >= 0 && nx < MAP_SIZE as i32 && ny >= 0 && ny < MAP_SIZE as i32 {
                    let unx = nx as usize;
                    let uny = ny as usize;

                    if map.grid[unx][uny] {
                        let new_cost = current_dist + cost;
                        if new_cost < integration_field[unx][uny] {
                            integration_field[unx][uny] = new_cost;
                            queue.push_back((unx, uny));
                        }
                    }
                }
            }
        }

        // 2. Vector Field Computation
        for x in 0..MAP_SIZE {
            for y in 0..MAP_SIZE {
                if !map.grid[x][y] || integration_field[x][y] == u16::MAX {
                    continue;
                }

                if x == target_x && y == target_y {
                    vector_field[x][y] = Vec2::ZERO;
                    continue;
                }

                let mut min_val = integration_field[x][y];
                let mut best_dir = Vec2::ZERO;

                for &(dx, dy, _) in &directions {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;

                    if nx >= 0 && nx < MAP_SIZE as i32 && ny >= 0 && ny < MAP_SIZE as i32 {
                        let unx = nx as usize;
                        let uny = ny as usize;
                        let neighbor_val = integration_field[unx][uny];

                        if neighbor_val < min_val {
                            min_val = neighbor_val;
                            best_dir = Vec2::new(dx as f32, dy as f32);
                        }
                    }
                }

                if best_dir.length_squared() > 0.0 {
                    vector_field[x][y] = best_dir.normalize();
                }
            }
        }

        Self {
            target_grid,
            target_world,
            integration_field,
            vector_field,
        }
    }

    pub fn get_direction(&self, gx: usize, gy: usize) -> Vec2 {
        if gx < MAP_SIZE && gy < MAP_SIZE {
            self.vector_field[gx][gy]
        } else {
            Vec2::ZERO
        }
    }
}

pub struct Map {
    pub grid: [[bool; MAP_SIZE]; MAP_SIZE], // true = walkable terrain
    pub elevation: [[f32; MAP_SIZE]; MAP_SIZE],
    /// Cells claimed by structures. Kept apart from `grid` so demolishing a
    /// building restores the terrain that was underneath rather than guessing
    /// it, and so a structure is never mistaken for painted terrain.
    pub occupied: [[bool; MAP_SIZE]; MAP_SIZE],
    /// Surface water.
    ///
    /// Explicit rather than derived from elevation. Deriving it would be tidier,
    /// but a flat map sits at zero everywhere, so any water level low enough to
    /// appear in one valley would flood the entire map. Water is a thing an
    /// author places, so it is stored.
    ///
    /// Biome, by contrast, *is* derived -- see [biome_at]. Storing it would mean
    /// two places to keep in agreement, and a biome that disagrees with the
    /// terrain it describes is worse than no biome at all.
    pub water: [[bool; MAP_SIZE]; MAP_SIZE],
    /// Regional biome theme determining ground palette, flora, and water tint.
    pub theme: crate::terrain::MapTheme,
}

impl Default for Map {
    fn default() -> Self {
        Self::new()
    }
}

impl Map {
    pub fn new() -> Self {
        let mut grid = [[true; MAP_SIZE]; MAP_SIZE];
        let elevation = [[0.0; MAP_SIZE]; MAP_SIZE];
        // Simple obstacle in the middle. Iterating the rows directly rather
        // than by index: the index was only ever used to subscript `grid`.
        for row in grid.iter_mut().take(12).skip(8) {
            for cell in row.iter_mut().take(12).skip(8) {
                *cell = false;
            }
        }
        Self {
            occupied: [[false; MAP_SIZE]; MAP_SIZE],
            water: [[false; MAP_SIZE]; MAP_SIZE],
            theme: crate::terrain::MapTheme::Temperate,
            grid,
            elevation,
        }
    }

    pub fn is_walkable(&self, x: i32, y: i32) -> bool {
        if x < 0 || x >= MAP_SIZE as i32 || y < 0 || y >= MAP_SIZE as i32 {
            return false;
        }
        let (gx, gy) = (x as usize, y as usize);
        self.grid[gx][gy] && !self.occupied[gx][gy] && !self.water[gx][gy]
    }

    /// True when the cell is water, ignoring structures and painted obstacles.
    pub fn is_water(&self, x: i32, y: i32) -> bool {
        x >= 0
            && x < MAP_SIZE as i32
            && y >= 0
            && y < MAP_SIZE as i32
            && self.water[x as usize][y as usize]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum GameStatus {
    Playing,
    Victory,
    Defeat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ResourceType {
    Gold = 0,
    Aether = 1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Faction {
    Vanguard,      // Player alliance 0
    CrimsonSwarm,  // Swarm enemy alliance 1
    ObsidianOrder, // Heavy construct enemy alliance 2
    Neutral,       // Resource mine alliance 3
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum UnitKind {
    Commander,
    Worker,
    Infantry,
    SwarmInfantry,
    ObsidianSentinel,
    ObsidianTower,
    Mine,
    AetherRift,
    /// Structures the player can place and build units in.
    HeadQuarters,
    Barracks,
    Refinery,
    Tower,
    /// Raises the supply cap and nothing else. The supply cap is a constant
    /// until a player decides to spend on it.
    SupplyDepot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Archetype {
    pub kind: UnitKind,
    pub faction: Faction,
}

impl UnitKind {
    /// Project a content definition's kind onto the legacy archetype enum.
    ///
    /// The scene format still writes `Archetype`, so every spawned entity has
    /// to carry one. Doing it by lookup means a new definition cannot spawn
    /// without the scene format noticing.
    pub fn from_definition(def: &crate::content::UnitDefinition) -> Self {
        use crate::content::UnitKindId as K;
        match def.kind {
            K::Commander => UnitKind::Commander,
            K::Worker => UnitKind::Worker,
            K::Infantry => UnitKind::Infantry,
            K::SwarmInfantry => UnitKind::SwarmInfantry,
            K::ObsidianSentinel => UnitKind::ObsidianSentinel,
            K::ObsidianTower => UnitKind::ObsidianTower,
            K::Mine => UnitKind::Mine,
            K::AetherRift => UnitKind::AetherRift,
            K::HeadQuarters => UnitKind::HeadQuarters,
            K::Barracks => UnitKind::Barracks,
            K::Refinery => UnitKind::Refinery,
            K::Tower => UnitKind::Tower,
            K::SupplyDepot => UnitKind::SupplyDepot,
        }
    }
}

impl Faction {
    pub fn from_definition(def: &crate::content::UnitDefinition) -> Self {
        use crate::content::FactionId as F;
        match def.faction {
            F::Vanguard => Faction::Vanguard,
            F::CrimsonSwarm => Faction::CrimsonSwarm,
            F::ObsidianOrder => Faction::ObsidianOrder,
            F::Neutral => Faction::Neutral,
        }
    }
}

/// A unit the scenario handed the player rather than one they trained.
///
/// Supply is paid when a unit is *built*, so pre-placed units do not count
/// against the cap. Without this a scenario that starts you with an army would
/// open with the cap already exceeded and every production order refused --
/// which is exactly what happened to Mission 1 before this marker existed.
#[derive(Debug, Clone, Copy)]
pub struct FreeUnit;

/// Stable content ID of whatever this entity is.
///
/// Every spawned entity carries one, so systems that need to know "is this a
/// refinery / does this grant supply / what does it cost" read a field instead
/// of guessing from colour or from a world scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DefinitionRef(pub &'static str);

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct UnitSceneEntry {
    pub x: f32,
    pub y: f32,
    pub kind: UnitKind,
    pub faction: Faction,
    pub hp: f32,
    /// Stable content ID so custom definitions survive scene save/load and undo.
    #[serde(default)]
    pub def_id: Option<String>,
    /// Resource amount remaining, if this entry is a resource node.
    #[serde(default)]
    pub resource_amount: Option<u32>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct SceneData {
    pub version: u32,
    pub player_gold: u32,
    pub player_aether: u32,
    pub grid: Vec<bool>,
    pub elevation: Vec<f32>,
    /// Row-major surface water mask. Defaults empty for legacy v1 scenes.
    #[serde(default)]
    pub water: Vec<bool>,
    pub units: Vec<UnitSceneEntry>,
    /// Camera centre. Optional so scenes written before the camera existed still
    /// load: the whole map at zoom 1 is exactly what they were authored against.
    #[serde(default)]
    pub camera: Option<Camera>,
    /// Regional biome theme. Defaults to `Temperate` for legacy scenes.
    #[serde(default)]
    pub theme: crate::terrain::MapTheme,
}

/// What a selected unit is currently doing.
///
/// Kept on the entity rather than inferred, because "is this unit holding, or
/// merely standing still" is a distinction players make constantly and one that
/// motion alone cannot express.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stance {
    /// Following a move order.
    Moving,
    /// Attack-move: walking, but will stop to fight anything in range.
    Aggressive,
    /// Will not move. Will still shoot.
    Holding,
    /// Idle.
    Idle,
}

impl Stance {
    pub fn as_str(self) -> &'static str {
        match self {
            Stance::Moving => "moving",
            Stance::Aggressive => "attacking",
            Stance::Holding => "holding",
            Stance::Idle => "idle",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct UnitStance(pub Stance);

/// The viewport, owned by the engine.
///
/// World space is the fixed `[-1, 1]` square, so `zoom` is the only degree of
/// freedom the projection needs: `zoom == 1` shows the whole map, larger values
/// narrow the view. Living here rather than in Dart means the renderer, the
/// minimap frustum and the input handlers cannot disagree about where the
/// player is looking.
///
/// Everything derives from [Self::half_extent], which is the one value the
/// projection, hit-testing and minimap rectangle all consume. A camera that
/// computed those separately is a camera that eventually disagrees with itself.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Camera {
    /// Centre of the view, in world space.
    pub pos: Vec3,
    /// 1.0 shows the entire map. Clamped to [MIN_ZOOM, MAX_ZOOM].
    pub zoom: f32,
}

/// Half the world-space width of the map. World space is `[-1, 1]` on both axes.
pub const MAP_HALF_EXTENT: f32 = 1.0;

/// Below this the map is smaller than the view and there is nothing to pan.
///
/// 1.0 is the whole map, and it is the floor *deliberately*: the view must never
/// show more world than the map has, or the edge of the world becomes a thing the
/// camera can be scrolled past.
///
/// It is also why the wheel's zoom-out branch used to be dead code. The default
/// camera sat at exactly 1.0, so `clamp(1.0 * 0.88, 1.0, 12.0)` was always 1.0
/// and scrolling down did nothing at all. A browser check had even recorded that
/// as correct -- "at 1.0 the camera is already showing the whole map and
/// pressing zoom-out *should* do nothing" -- which is how a dead input path gets
/// written down as intended behaviour. The floor is still right; the *default*
/// was wrong, and a game that opens zoomed all the way out has nothing to look
/// at.
pub const MIN_ZOOM: f32 = 1.0;

/// Enough that a single unit fills a useful share of the screen on a large map.
pub const MAX_ZOOM: f32 = 16.0;

/// Scales content `speed` values into world units/sec across the `[-1, 1]` map
/// so infantry traverse a full battlefield in ~6-7s rather than <1s.
const WORLD_MOVE_SCALE: f32 = 0.16;

impl Default for Camera {
    fn default() -> Self {
        Self {
            pos: Vec3::ZERO,
            zoom: 1.0,
        }
    }
}

impl Camera {
    /// Half the visible world extent on each axis.
    pub fn half_extent(&self) -> f32 {
        MAP_HALF_EXTENT / self.zoom.max(MIN_ZOOM)
    }

    /// Keep the view inside the map.
    ///
    /// When zoomed out past the whole map there is no slack, so the camera
    /// centres rather than clamping to a range that does not exist.
    pub fn clamped(&self) -> Camera {
        let h = self.half_extent();
        let limit = (MAP_HALF_EXTENT - h).max(0.0);
        Camera {
            pos: Vec3::new(
                self.pos.x.clamp(-limit, limit),
                self.pos.y.clamp(-limit, limit),
                0.0,
            ),
            zoom: self.zoom.clamp(MIN_ZOOM, MAX_ZOOM),
        }
    }

    /// Move the camera by a world-space delta.
    pub fn pan(&mut self, dx: f32, dy: f32) {
        let next = Camera {
            pos: self.pos + Vec3::new(dx, dy, 0.0),
            ..*self
        };
        *self = next.clamped();
    }

    /// Zoom by `factor`, holding `focus` (a world point) stationary.
    ///
    /// Zooming toward the pointer rather than the screen centre is what makes
    /// inspecting a position feel controllable; centring slides the world away
    /// from wherever the player was looking.
    pub fn zoom_by(&mut self, factor: f32, focus: Vec3) {
        let before = self.zoom;
        let after = (before * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        if (after - before).abs() < f32::EPSILON {
            return;
        }

        // Derivation. A world point `w` at screen fraction `f` (in [-1, 1])
        // satisfies `w = pos + f * h`, so:
        //
        //     f     = (focus - pos) / h_before
        //     pos'  = focus - f * h_after
        //
        // Scaling the *offset* by the ratio of extents instead would move the
        // focus point, because the origin is not the focus.
        let h_before = MAP_HALF_EXTENT / before;
        let h_after = MAP_HALF_EXTENT / after;
        let offset = focus - self.pos;
        let f = offset / h_before;

        let candidate = Camera {
            pos: focus - f * h_after,
            zoom: after,
        };
        let clamped = candidate.clamped();
        self.pos = clamped.pos;
        self.zoom = clamped.zoom;
    }

    /// Visible rectangle, for minimap draw and bounds checks.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let h = self.half_extent();
        (
            Vec3::new(self.pos.x - h, self.pos.y - h, 0.0),
            Vec3::new(self.pos.x + h, self.pos.y + h, 0.0),
        )
    }

    /// Is this world point on screen?
    pub fn contains(&self, point: Vec3) -> bool {
        let (min, max) = self.bounds();
        point.x >= min.x && point.x <= max.x && point.y >= min.y && point.y <= max.y
    }
}

/// Visual-only combat projectile tracer / impact burst.
///
/// Decays deterministically with `dt` on every fixed tick and is excluded from
/// `compute_state_checksum()` so gameplay determinism and cross-target
/// checksums remain untouched.
#[derive(Debug, Clone, Copy)]
pub struct CombatTracer {
    pub from: Vec3,
    pub to: Vec3,
    pub color: [f32; 3],
    pub age: f32,
    pub lifetime: f32,
}

/// Transient explosion / impact particle burst rendered in the VFX pass.
#[derive(Debug, Clone, Copy)]
pub struct CombatBurst {
    pub position: Vec3,
    pub color: [f32; 3],
    pub max_radius: f32,
    pub age: f32,
    pub lifetime: f32,
    pub sparks: u8,
}

/// Transient ground confirmation ring shown when the player issues an order.
#[derive(Debug, Clone, Copy)]
pub struct OrderPing {
    pub position: Vec3,
    pub color: [f32; 3],
    pub age: f32,
    pub lifetime: f32,
}

/// Brief damage flash timer on a unit so combat impacts read crisply on screen.
#[derive(Debug, Clone, Copy)]
pub struct HitFlash(pub f32);

/// Structured audio cue emitted by the simulation for Flutter's procedural
/// audio engine. Excluded from deterministic state checksums.
#[derive(Debug, Clone, serde::Serialize)]
pub struct AudioEvent {
    pub kind: &'static str,
    pub alliance: u8,
    pub heavy: bool,
    /// Faction voice of the unit that acknowledged an order (`"vanguard"`,
    /// `"swarm"`, `"obsidian"`), or empty for non-order cues. Presentation only.
    #[serde(skip_serializing_if = "str::is_empty")]
    pub voice: &'static str,
    /// Definition id of the unit that acknowledged an order, or empty.
    #[serde(skip_serializing_if = "str::is_empty")]
    pub unit: &'static str,
}

/// Faction voice for a definition id: the id prefix, falling back to the
/// definition's faction for custom content.
pub fn voice_for_def(def_id: &str) -> &'static str {
    if def_id.starts_with("vanguard_") {
        "vanguard"
    } else if def_id.starts_with("swarm_") {
        "swarm"
    } else if def_id.starts_with("obsidian_") {
        "obsidian"
    } else {
        match crate::content::content().get(def_id).map(|d| d.faction) {
            Some(crate::content::FactionId::Vanguard) => "vanguard",
            Some(crate::content::FactionId::CrimsonSwarm) => "swarm",
            Some(crate::content::FactionId::ObsidianOrder) => "obsidian",
            _ => "",
        }
    }
}

pub struct GameState {
    pub world: World,
    pub map: Map,
    /// Legacy single-value camera offset, kept in step with [Self::camera] by
    /// [Self::set_camera]. Kept because scene snapshots still serialise it.
    pub camera_pos: Vec3,
    /// The real camera: position *and* zoom.
    pub camera: Camera,
    /// Progress on the loaded mission: objectives and fired triggers. `None`
    /// outside a mission, where victory still falls back to elimination.
    pub mission: Option<crate::missions::MissionRuntime>,
    pub tick_count: u64,
    pub player_gold: u32,
    pub player_aether: u32,
    /// Cumulative gold ever spent, for `Spend` objectives.
    ///
    /// Separate from the balance because a mission asks how much was *spent*,
    /// not what is left. A refund has to give the money back here too, or
    /// cancelling a unit would count twice.
    pub player_gold_spent: u64,
    /// Live projectile bolts & impact flashes for the renderer.
    pub tracers: Vec<CombatTracer>,
    /// Live explosion shockwaves & radial spark bursts for the renderer.
    pub bursts: Vec<CombatBurst>,
    /// Live ground order-confirmation rings for the renderer.
    pub order_pings: Vec<OrderPing>,
    /// Bounded audio event queue drained by Flutter once per frame.
    pub audio_events: Vec<AudioEvent>,
    /// Fog of War enabled flag (off by default in Editor; active in Game Mode).
    pub fog_of_war_enabled: bool,
    /// Per-cell player vision state: `0` = unexplored shroud, `1` = explored fog,
    /// `2` = active line of sight. Excluded from deterministic state checksums.
    pub visibility: [[u8; MAP_SIZE]; MAP_SIZE],
    /// Autonomous Skirmish AI opponent (active in non-mission Skirmish matches).
    pub skirmish_ai_enabled: bool,
    /// Most recent battlefield alert position (under attack / incoming wave)
    /// for quick camera jump (`Space`).
    pub last_alert_pos: Option<Vec3>,
    last_alert_tick: u64,
}

pub struct Unit {
    pub position: Vec3,
    pub color: [f32; 3],
    pub speed: f32,
    /// Visual yaw in radians (`0` = `+X` east, `PI` = `-X` west). Excluded from
    /// deterministic state checksums so facing stays purely cosmetic.
    pub facing: f32,
}

pub struct Selected;
pub struct Path(pub Vec<Vec3>);

/// The world position a `Path` was built to reach.
///
/// Structure routes end at a walkable neighbour, not the structure's centre,
/// so the goal has to be recorded explicitly. Without it, comparing the last
/// waypoint against the structure looks like "wrong destination" every tick
/// and the unit repaths forever without ever advancing.
#[derive(Debug, Clone, Copy)]
pub struct RouteGoal(pub Vec3);
pub struct FlowTarget(pub FlowField);

/// Marker attached to units spawned by a scripted mission wave so they march
/// across the map to engage hostiles rather than idling outside local aggro range.
pub struct WaveRaider;

pub struct CombatStats {
    pub hp: f32,
    pub max_hp: f32,
    pub armor: f32,
    pub damage: f32,
    pub attack_range: f32,
    pub attack_cooldown: f32,
    pub attack_interval: f32,
    pub alliance: u8, // 0 = Player, 1 = Swarm, 2 = Obsidian, 3 = Neutral Mine
}

pub struct ResourceNode {
    pub resource_type: ResourceType,
    pub amount_remaining: u32,
    pub gold_remaining: u32,
}

pub struct Gatherer {
    pub target_mine: Option<hecs::Entity>,
    pub harvest_cooldown: f32,
}

/// A structure drawing from a resource it has to be built next to.
///
/// Separate from [`Gatherer`] because the two are different activities, not
/// variants of one. A gatherer walks out to a field, fills a hold, and walks the
/// hold home. An extractor does not move and has no hold: it is attached to a
/// node in range and draws straight into the treasury, which is the only shape
/// that works for a building that has `speed: 0.0` and a vent that only admits
/// one collector.
#[derive(Debug, Clone, Copy)]
pub struct Extractor {
    pub node: hecs::Entity,
    pub cooldown: f32,
}

impl Default for GameState {
    fn default() -> Self {
        Self::new()
    }
}

impl GameState {
    pub fn check_game_status(&self) -> GameStatus {
        let mut player_count = 0;
        let mut enemy_count = 0;

        for (_, stats) in self.world.query::<&CombatStats>().iter() {
            if stats.alliance == 0 && stats.hp > 0.0 {
                player_count += 1;
            } else if (stats.alliance == 1 || stats.alliance == 2) && stats.hp > 0.0 {
                enemy_count += 1;
            }
        }

        if player_count == 0 {
            return GameStatus::Defeat;
        }

        // Inside a mission, victory is whatever the mission says it is. Total
        // annihilation was the default, which is why every mission felt the
        // same: wipe the enemies and you win, regardless of the objective.
        if self.mission.is_some() {
            return if self.objectives_complete() {
                GameStatus::Victory
            } else {
                GameStatus::Playing
            };
        }

        if enemy_count == 0 {
            GameStatus::Victory
        } else {
            GameStatus::Playing
        }
    }

    pub fn new() -> Self {
        let mut state = Self {
            world: World::new(),
            map: Map::new(),
            // `camera_pos` is the legacy half of the pair; [Self::set_camera]
            // keeps it in step with `camera` so no caller can read a stale one.
            camera_pos: Vec3::ZERO,
            camera: Camera::default(),
            mission: None,
            tick_count: 0,
            player_gold: 300,
            player_aether: 100,
            player_gold_spent: 0,
            tracers: Vec::new(),
            bursts: Vec::new(),
            order_pings: Vec::new(),
            audio_events: Vec::new(),
            fog_of_war_enabled: false,
            visibility: [[2; MAP_SIZE]; MAP_SIZE],
            skirmish_ai_enabled: false,
            last_alert_pos: None,
            last_alert_tick: 0,
        };

        // Paint elevation ridge with chokepoint pass at (0.0, 0.0)
        state.paint_elevation(0.0, 0.0, 0.4, 1.5);
        state.paint_obstacle(0.0, 0.0, false);

        // Spawn Player Commander & Squad (alliance = 0)
        state.spawn_unit(-0.8, -0.8, 0);
        for _ in 0..3 {
            state.spawn_unit(-0.7, -0.7, 0);
        }
        for _ in 0..4 {
            state.spawn_unit(-0.6, -0.7, 0);
        }

        // Spawn Enemy Guard Towers & Garrison (alliance = 1)
        state.spawn_unit(0.2, 0.2, 1);
        state.spawn_unit(0.4, 0.4, 1);
        for _ in 0..5 {
            state.spawn_unit(0.7, 0.7, 1);
        }

        // Spawn Gold Mines (alliance = 2)
        state.spawn_unit(-0.7, 0.7, 2);
        state.spawn_unit(0.7, -0.7, 2);

        state
    }

    /// The authoritative camera setter.
    ///
    /// Dart holds a mirror of this for painting, but the value it adopts always
    /// comes back from here, so the mirror cannot drift: the engine clamps, and
    /// the client obeys.
    pub fn set_camera(&mut self, x: f32, y: f32, zoom: f32) -> Camera {
        self.camera = Camera {
            pos: Vec3::new(x, y, 0.0),
            zoom,
        }
        .clamped();
        self.camera_pos = self.camera.pos;
        self.camera
    }

    pub fn pan_camera(&mut self, dx: f32, dy: f32) -> Camera {
        let mut c = self.camera;
        c.pan(dx, dy);
        self.set_camera(c.pos.x, c.pos.y, c.zoom)
    }

    pub fn zoom_camera(&mut self, factor: f32, focus: Vec3) -> Camera {
        let mut c = self.camera;
        c.zoom_by(factor, focus);
        self.set_camera(c.pos.x, c.pos.y, c.zoom)
    }

    /// Read-only accessor. Named `camera_view` rather than `camera` so it does
    /// not shadow the field at every call site.
    pub fn camera_view(&self) -> Camera {
        self.camera
    }

    pub fn tick(&mut self) {
        self.tick_count += 1;

        let dt = 1.0 / 60.0;
        let mut to_remove = Vec::new();

        // 1. Move units along FlowFields or legacy paths
        let mut completed_flow_targets = Vec::new();
        let mut flow_moves = Vec::new();

        for (id, (unit, flow_target)) in self.world.query::<(&Unit, &FlowTarget)>().iter() {
            let flow_field = &flow_target.0;
            let dist_to_target = (flow_field.target_world - unit.position).length();

            if dist_to_target < 0.035 {
                completed_flow_targets.push(id);
            } else {
                let grid_pos = (
                    (((unit.position.x + 1.0) / 2.0 * MAP_SIZE as f32) as i32)
                        .clamp(0, MAP_SIZE as i32 - 1) as usize,
                    (((unit.position.y + 1.0) / 2.0 * MAP_SIZE as f32) as i32)
                        .clamp(0, MAP_SIZE as i32 - 1) as usize,
                );
                let dir2d = flow_field.get_direction(grid_pos.0, grid_pos.1);

                let dir = if dir2d.length_squared() > 0.0 {
                    Vec3::new(dir2d.x, dir2d.y, 0.0)
                } else {
                    (flow_field.target_world - unit.position).normalize_or_zero()
                };

                if dir.length_squared() > 0.0 {
                    flow_moves.push((id, dir * unit.speed * WORLD_MOVE_SCALE * dt));
                }
            }
        }

        for (id, move_delta) in flow_moves {
            if let Ok(mut unit) = self.world.get::<&mut Unit>(id) {
                unit.position += move_delta;
                if move_delta.x * move_delta.x + move_delta.y * move_delta.y > 1e-8 {
                    unit.facing = move_delta.y.atan2(move_delta.x);
                }
            }
        }

        for id in completed_flow_targets {
            let _ = self.world.remove_one::<FlowTarget>(id);
        }

        // 1b. Fallback: Move units along legacy paths
        for (id, (unit, path)) in self.world.query_mut::<(&mut Unit, &mut Path)>() {
            if let Some(target) = path.0.first() {
                let dir = *target - unit.position;
                let dist = dir.length();
                if dist < 0.025 {
                    path.0.remove(0);
                } else {
                    let velocity = dir.normalize() * unit.speed * WORLD_MOVE_SCALE;
                    unit.position += velocity * dt;
                    if dir.x * dir.x + dir.y * dir.y > 1e-8 {
                        unit.facing = dir.y.atan2(dir.x);
                    }
                }
            } else {
                to_remove.push(id);
            }
        }

        for id in to_remove {
            let _ = self.world.remove_one::<Path>(id);
        }

        // 2. Economy: production queues and worker delivery loops.
        self.tick_production(dt);
        self.tick_extract(dt);
        self.tick_harvest(dt);

        // 2d. Mission scripting: timed waves, the escort's follow behaviour,
        // and objective progress. After the economy so a wave spawned this tick
        // also moves this tick.
        // The convoy is not scripted to move. It is cargo: the player selects it
        // and walks it east like any other unit, and the mission is about funding
        // the escorts that go with it.
        if self.mission.is_some() {
            self.run_mission_triggers();
            self.evaluate_objectives();
        } else if self.skirmish_ai_enabled {
            self.tick_skirmish_ai();
        }

        // Signature support & repair abilities (deterministic fixed-tick cadence).
        if self.tick_count.is_multiple_of(240) {
            self.tick_paladin_heal_pulse();
        }
        if self.tick_count.is_multiple_of(30) {
            self.tick_worker_repair();
        }

        // Recompute Fog of War vision at 10 Hz when active.
        if self.fog_of_war_enabled && self.tick_count.is_multiple_of(6) {
            self.recompute_visibility();
        }

        // 2b. Autonomous Enemy Aggro, 3-Faction Skirmish & Wave Assault AI
        // Mobile enemy combatants (alliance 1 or 2) scan for any opposing
        // combatant (true 3-faction hostility: Swarm vs Obsidian vs Vanguard).
        // Garrison defenders engage within local aggro_radius; scripted
        // WaveRaiders march across the entire map to engage the nearest hostile.
        let mut aggro_orders = Vec::new();
        {
            let live_combatants: Vec<(Vec3, u8)> = self
                .world
                .query::<(&Unit, &CombatStats)>()
                .iter()
                .filter(|(_, (_, s))| s.alliance != 3 && s.hp > 0.0)
                .map(|(_, (u, s))| (u.position, s.alliance))
                .collect();

            if !live_combatants.is_empty() {
                for (id, (unit, stats)) in self.world.query::<(&Unit, &CombatStats)>().iter() {
                    if (stats.alliance == 1 || stats.alliance == 2)
                        && stats.hp > 0.0
                        && unit.speed > 0.0
                    {
                        let has_flow = self.world.get::<&FlowTarget>(id).is_ok();
                        let has_path = self.world.get::<&Path>(id).is_ok();
                        if !has_flow && !has_path {
                            let is_raider = self.world.get::<&WaveRaider>(id).is_ok();
                            let aggro_radius = if is_raider {
                                f32::INFINITY
                            } else if stats.alliance == 1 {
                                0.45
                            } else {
                                0.38
                            };
                            let mut nearest_hostile = None;
                            let mut min_d = aggro_radius;
                            for &(hp, other_alliance) in &live_combatants {
                                if other_alliance == stats.alliance {
                                    continue;
                                }
                                let d = (hp - unit.position).length();
                                if d < min_d {
                                    min_d = d;
                                    nearest_hostile = Some(hp);
                                }
                            }
                            // Only chase if the nearest hostile is outside comfortable firing range.
                            if let Some(target_pos) = nearest_hostile
                                && min_d > stats.attack_range * 0.95
                            {
                                aggro_orders.push((id, target_pos));
                            }
                        }
                    }
                }
            }
        }

        // Reuse one flow field per destination cell so a wave of raiders shares a single BFS.
        let mut flow_cache: Vec<((usize, usize), FlowField)> = Vec::new();
        for (id, target_pos) in aggro_orders {
            let grid_pos = self.world_to_grid(target_pos);
            let target_grid = (
                grid_pos.0.clamp(0, MAP_SIZE as i32 - 1) as usize,
                grid_pos.1.clamp(0, MAP_SIZE as i32 - 1) as usize,
            );
            let flow = if let Some((_, cached)) =
                flow_cache.iter().find(|(cell, _)| *cell == target_grid)
            {
                cached.clone()
            } else {
                let built = FlowField::new(target_grid, target_pos, &self.map);
                flow_cache.push((target_grid, built.clone()));
                built
            };
            let _ = self.world.insert_one(id, FlowTarget(flow));
            let _ = self.world.insert_one(id, UnitStance(Stance::Aggressive));
        }

        // 2c. Attack-move: a unit walking under an aggressive order stops to
        // fight rather than walking past the battle. Without this the order is
        // indistinguishable from a plain move, which is the whole reason it
        // exists.
        {
            let engaging: Vec<hecs::Entity> = self
                .world
                .query::<&UnitStance>()
                .iter()
                .filter(|(_, s)| s.0 == Stance::Aggressive)
                .map(|(id, _)| id)
                .collect();

            for id in engaging {
                // Already stopped: nothing to interrupt.
                if self.world.get::<&FlowTarget>(id).is_err()
                    && self.world.get::<&Path>(id).is_err()
                {
                    continue;
                }
                // Copy the two fields out; holding the borrow across the
                // mutation below is not possible.
                let Some((pos, alliance, attack_range)) = self
                    .world
                    .get::<&Unit>(id)
                    .ok()
                    .zip(self.world.get::<&CombatStats>(id).ok())
                    .map(|(u, c)| (u.position, c.alliance, c.attack_range))
                else {
                    continue;
                };

                let enemy = self
                    .world
                    .query::<(&Unit, &CombatStats)>()
                    .iter()
                    // Neutral resource nodes (alliance 3) are not valid targets:
                    // walking through a mine should not start a fight.
                    .filter(|(_, (_other, o))| {
                        o.alliance != alliance && o.alliance != 3 && o.hp > 0.0
                    })
                    .filter_map(|(oid, (other, _o))| {
                        let d = (other.position - pos).length();
                        (d <= attack_range).then_some((oid, d))
                    })
                    .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));

                if let Some((_enemy, _)) = enemy {
                    let _ = self.world.remove_one::<FlowTarget>(id);
                    let _ = self.world.remove_one::<Path>(id);
                    let _ = self.world.insert_one(id, UnitStance(Stance::Idle));
                }
            }
        }

        // Advance and retire transient combat VFX tracers, bursts, order pings, and hit flashes.
        for tracer in &mut self.tracers {
            tracer.age += dt;
        }
        self.tracers.retain(|t| t.age < t.lifetime);

        for burst in &mut self.bursts {
            burst.age += dt;
        }
        self.bursts.retain(|b| b.age < b.lifetime);

        for ping in &mut self.order_pings {
            ping.age += dt;
        }
        self.order_pings.retain(|p| p.age < p.lifetime);

        let mut expired_flashes = Vec::new();
        for (id, flash) in self.world.query_mut::<&mut HitFlash>() {
            flash.0 -= dt;
            if flash.0 <= 0.0 {
                expired_flashes.push(id);
            }
        }
        for id in expired_flashes {
            let _ = self.world.remove_one::<HitFlash>(id);
        }

        // 3. Auto-Combat targeting and damage resolution
        let mut attacks = Vec::new();
        {
            let combatants: Vec<(hecs::Entity, Vec3, u8)> = self
                .world
                .query::<(&Unit, &CombatStats)>()
                .iter()
                .map(|(id, (unit, stats))| (id, unit.position, stats.alliance))
                .collect();

            // Living Vanguard Commanders grant a +20% tactical damage aura to
            // friendly units within 0.26 world units.
            let commander_auras: Vec<Vec3> = self
                .world
                .query::<(&Unit, &CombatStats, &DefinitionRef)>()
                .iter()
                .filter(|(_, (_, s, d))| {
                    s.alliance == PLAYER_ALLIANCE && s.hp > 0.0 && d.0 == "vanguard_commander"
                })
                .map(|(_, (u, _, _))| u.position)
                .collect();

            for (attacker_id, (unit, stats, def_ref)) in
                self.world
                    .query_mut::<(&Unit, &mut CombatStats, &DefinitionRef)>()
            {
                if stats.attack_cooldown > 0.0 {
                    stats.attack_cooldown -= dt;
                }

                // Combatants only attack opposing alliance
                if (stats.alliance == 0 || stats.alliance == 1 || stats.alliance == 2)
                    && stats.attack_cooldown <= 0.0
                    && stats.damage > 0.0
                {
                    let mut nearest_enemy: Option<(hecs::Entity, Vec3)> = None;
                    let mut min_enemy_dist = stats.attack_range;

                    for &(other_id, other_pos, other_alliance) in &combatants {
                        // True 3-faction combat: Vanguard (0), Crimson Swarm (1),
                        // and Obsidian Order (2) are all mutually hostile; neutral
                        // resource nodes (3) are never targeted.
                        let is_hostile = other_alliance != stats.alliance && other_alliance != 3;

                        if is_hostile {
                            let dist = (other_pos - unit.position).length();
                            if dist < min_enemy_dist {
                                min_enemy_dist = dist;
                                nearest_enemy = Some((other_id, other_pos));
                            }
                        }
                    }

                    if let Some((target_id, target_pos)) = nearest_enemy {
                        let mut dmg = stats.damage;
                        if stats.alliance == PLAYER_ALLIANCE
                            && commander_auras
                                .iter()
                                .any(|&cpos| (cpos - unit.position).length() <= 0.26)
                        {
                            dmg *= 1.20;
                        }
                        let splash_radius = match def_ref.0 {
                            "vanguard_tank" => 0.11,
                            "obsidian_colossus" => 0.12,
                            _ => 0.0,
                        };
                        attacks.push((
                            attacker_id,
                            target_id,
                            dmg,
                            splash_radius,
                            unit.position,
                            target_pos,
                            stats.alliance,
                        ));
                        stats.attack_cooldown = stats.attack_interval;
                    }
                }
            }
        }

        for (attacker_id, target_id, damage, splash_radius, from_pos, to_pos, alliance) in attacks {
            let aim = to_pos - from_pos;
            if aim.x * aim.x + aim.y * aim.y > 1e-8
                && let Ok(mut u) = self.world.get::<&mut Unit>(attacker_id)
                && u.speed > 0.0
            {
                u.facing = aim.y.atan2(aim.x);
            }
            let is_hero = self
                .world
                .get::<&Archetype>(attacker_id)
                .map(|a| a.kind == UnitKind::Commander)
                .unwrap_or(false);
            let bolt_color = match alliance {
                0 if is_hero => [1.0, 0.88, 0.30], // Radiant solar gold for heroes/commanders
                0 => [0.35, 0.96, 1.0],            // Vanguard plasma cyan
                1 => [1.0, 0.30, 0.18],            // Crimson Swarm bio-bolt
                _ => [0.85, 0.38, 1.0],            // Obsidian Order amethyst beam
            };
            if self.tracers.len() < 256 {
                self.tracers.push(CombatTracer {
                    from: from_pos,
                    to: to_pos,
                    color: bolt_color,
                    age: 0.0,
                    lifetime: 0.34,
                });
            }
            let mut hit_player = false;
            if let Ok(mut target_stats) = self.world.get::<&mut CombatStats>(target_id) {
                // Flat armor mitigation with a minimum 1.0 damage floor so light
                // swarm units tickle heavy armor while anti-armor weapons punch through.
                let effective_damage = (damage - target_stats.armor).max(1.0);
                target_stats.hp -= effective_damage;
                hit_player = target_stats.alliance == PLAYER_ALLIANCE;
            }
            let _ = self.world.insert_one(target_id, HitFlash(0.14));
            if hit_player {
                self.record_alert(to_pos);
            }

            // Heavy artillery splash (Ironclad Siege Tank & Obsidian Colossus):
            // 50% splash damage to nearby hostiles around the impact site.
            if splash_radius > 0.0 {
                let splash_targets: Vec<hecs::Entity> = self
                    .world
                    .query::<(&Unit, &CombatStats)>()
                    .iter()
                    .filter(|(oid, (u, s))| {
                        *oid != target_id
                            && s.alliance != alliance
                            && s.alliance != 3
                            && s.hp > 0.0
                            && (u.position - to_pos).length() <= splash_radius
                    })
                    .map(|(oid, _)| oid)
                    .collect();
                for sid in splash_targets {
                    if let Ok(mut sstats) = self.world.get::<&mut CombatStats>(sid) {
                        let splash_dmg = (damage * 0.50 - sstats.armor).max(1.0);
                        sstats.hp -= splash_dmg;
                    }
                    let _ = self.world.insert_one(sid, HitFlash(0.12));
                }
                if self.bursts.len() < 128 {
                    self.bursts.push(CombatBurst {
                        position: to_pos,
                        color: bolt_color,
                        max_radius: splash_radius * 0.85,
                        age: 0.0,
                        lifetime: 0.28,
                        sparks: 3,
                    });
                }
            }
            self.push_audio("weapon_fire", alliance, damage >= 20.0);
        }

        let mut dead_entities = Vec::new();
        let mut destroyed_footprints: Vec<(Vec3, f32)> = Vec::new();
        let mut death_bursts: Vec<(Vec3, u8, bool)> = Vec::new();
        let content_table = crate::content::content();
        for (id, stats) in self.world.query::<&CombatStats>().iter() {
            if stats.hp <= 0.0 {
                dead_entities.push(id);
                let is_building = self.world.get::<&crate::economy::Building>(id).is_ok();
                let is_heavy = is_building || stats.max_hp >= 200.0;
                if let Ok(unit) = self.world.get::<&Unit>(id) {
                    death_bursts.push((unit.position, stats.alliance, is_heavy));
                    if is_building && let Ok(def_ref) = self.world.get::<&DefinitionRef>(id) {
                        let radius = content_table
                            .get(def_ref.0)
                            .map(|d| d.radius)
                            .unwrap_or(0.06);
                        destroyed_footprints.push((unit.position, radius));
                    }
                }
            }
        }
        for entity in dead_entities {
            let _ = self.world.despawn(entity);
        }
        for (pos, alliance, is_heavy) in death_bursts {
            let color = match alliance {
                0 => [0.40, 0.96, 1.0],
                1 => [1.0, 0.42, 0.16],
                2 => [0.82, 0.36, 1.0],
                _ => [1.0, 0.85, 0.35],
            };
            if self.bursts.len() < 128 {
                self.bursts.push(CombatBurst {
                    position: pos,
                    color,
                    max_radius: if is_heavy { 0.095 } else { 0.052 },
                    age: 0.0,
                    lifetime: if is_heavy { 0.65 } else { 0.42 },
                    sparks: if is_heavy { 6 } else { 4 },
                });
            }
            self.push_audio("unit_death", alliance, is_heavy);
        }
        if !destroyed_footprints.is_empty() {
            for (pos, radius) in destroyed_footprints {
                let (cx, cy) = self.world_to_grid(pos);
                let r = crate::economy::footprint_radius_cells(radius);
                for dx in -r..=r {
                    for dy in -r..=r {
                        let (gx, gy) = (cx + dx, cy + dy);
                        if gx < 0 || gx >= MAP_SIZE as i32 || gy < 0 || gy >= MAP_SIZE as i32 {
                            continue;
                        }
                        self.map.occupied[gx as usize][gy as usize] = false;
                    }
                }
            }
            self.invalidate_flow_fields();
        }

        // 4. Local avoidance: push overlapping units apart using each entity's real
        // footprint radius so squads stay crisp while never clipping into buildings or mines.
        let table = crate::content::content();
        let mut entities: Vec<(hecs::Entity, Vec3, f32, f32)> = self
            .world
            .query::<(&Unit, &DefinitionRef)>()
            .iter()
            .map(|(id, (unit, def))| {
                let base_r = table.get(def.0).map(|d| d.radius).unwrap_or(0.026);
                let eff_r = if unit.speed == 0.0 {
                    base_r + 0.018
                } else {
                    base_r
                };
                (id, unit.position, unit.speed, eff_r)
            })
            .collect();

        for _ in 0..2 {
            for i in 0..entities.len() {
                for j in (i + 1)..entities.len() {
                    let pos_i = entities[i].1;
                    let pos_j = entities[j].1;
                    let speed_i = entities[i].2;
                    let speed_j = entities[j].2;
                    let min_dist = entities[i].3 + entities[j].3;
                    let dir = pos_j - pos_i;
                    let dist = dir.length();
                    if dist < min_dist && dist > 0.001 {
                        let overlap = min_dist - dist;
                        let push = dir.normalize() * (overlap * 0.5);
                        if speed_i > 0.0 && speed_j > 0.0 {
                            entities[i].1 -= push;
                            entities[j].1 += push;
                        } else if speed_i > 0.0 {
                            entities[i].1 -= push * 2.0;
                        } else if speed_j > 0.0 {
                            entities[j].1 += push * 2.0;
                        }
                    }
                }
            }
        }

        for (id, pos, _, _) in entities {
            if let Ok(mut unit) = self.world.get::<&mut Unit>(id) {
                unit.position.x = pos.x.clamp(-1.0, 1.0);
                unit.position.y = pos.y.clamp(-1.0, 1.0);
            }
        }
    }

    /// Stable content ID for an archetype, kept as an explicit table so the
    /// old `(faction, kind)` vocabulary keeps working for scenarios while new
    /// content is addressed by ID.
    pub fn archetype_def_id(faction: Faction, kind: UnitKind) -> &'static str {
        match (faction, kind) {
            (Faction::Vanguard, UnitKind::Commander) => "vanguard_commander",
            (Faction::Vanguard, UnitKind::Worker) => "vanguard_worker",
            (Faction::Vanguard, UnitKind::Infantry) => "vanguard_infantry",
            (Faction::Vanguard, UnitKind::HeadQuarters) => "vanguard_headquarters",
            (Faction::Vanguard, UnitKind::Barracks) => "vanguard_barracks",
            (Faction::Vanguard, UnitKind::Refinery) => "vanguard_refinery",
            (Faction::Vanguard, UnitKind::SupplyDepot) => "vanguard_supply_depot",
            (Faction::Vanguard, UnitKind::Tower) => "vanguard_tower",
            (Faction::CrimsonSwarm, UnitKind::SwarmInfantry) => "swarm_spawnling",
            (Faction::ObsidianOrder, UnitKind::ObsidianTower) => "obsidian_tower",
            (Faction::ObsidianOrder, _) => "obsidian_sentinel",
            (Faction::Neutral, UnitKind::Mine) => "gold_mine",
            (Faction::Neutral, UnitKind::AetherRift) => "aether_rift",
            _ => "swarm_spawnling",
        }
    }

    /// Spawn from a stable content ID. The only spawn path.
    ///
    /// Stats come from `content/units.json`, so a balance change is a data
    /// edit rather than a recompile, and an unknown ID is a loud failure
    /// instead of a grey unit with default stats.
    pub fn spawn_definition(
        &mut self,
        def_id: &'static str,
        x: f32,
        y: f32,
        extra: Option<crate::economy::Building>,
    ) -> hecs::Entity {
        let def = crate::content::content().require(def_id).clone();

        let alliance: u8 = match def.faction {
            crate::content::FactionId::Vanguard => 0,
            crate::content::FactionId::CrimsonSwarm => 1,
            crate::content::FactionId::ObsidianOrder => 2,
            crate::content::FactionId::Neutral => 3,
        };

        let default_facing = if alliance == 1 || alliance == 2 {
            std::f32::consts::PI
        } else {
            0.0
        };

        let entity = self.world.spawn((
            Unit {
                position: Vec3::new(x, y, 0.0),
                color: def.color,
                speed: def.speed,
                facing: if def.immobile { 0.0 } else { default_facing },
            },
            DefinitionRef(def_id),
            Archetype {
                kind: UnitKind::from_definition(&def),
                faction: Faction::from_definition(&def),
            },
            CombatStats {
                hp: def.hp,
                max_hp: def.hp,
                armor: def.armor,
                damage: def.damage,
                attack_range: def.attack_range,
                attack_cooldown: 0.0,
                attack_interval: def.attack_cooldown.max(0.1),
                alliance,
            },
        ));

        // Resource nodes carry their own remaining amount.
        match def.kind {
            crate::content::UnitKindId::Mine => {
                let _ = self.world.insert_one(
                    entity,
                    ResourceNode {
                        resource_type: ResourceType::Gold,
                        amount_remaining: 1000,
                        gold_remaining: 1000,
                    },
                );
            }
            crate::content::UnitKindId::AetherRift => {
                let _ = self.world.insert_one(
                    entity,
                    ResourceNode {
                        resource_type: ResourceType::Aether,
                        amount_remaining: 500,
                        gold_remaining: 500,
                    },
                );
            }
            _ => {}
        }

        if let Some(building) = extra {
            self.claim_cells(entity, x, y, def.radius);
            let _ = self.world.insert_one(entity, building);
        }

        // Workers carry cargo and can gather. The marker is what the harvest
        // system queries on, so it has to be attached at spawn or the worker is
        // invisible to the economy.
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
                Gatherer {
                    target_mine: None,
                    harvest_cooldown: 0.0,
                },
            );
        }

        entity
    }

    /// Spawn any built-in or user-authored definition by its stable ID.
    ///
    /// Attaches a live `Building` component for structures so HQ, Barracks,
    /// Supply Depots, Refineries, and Towers placed in the Studio work
    /// immediately in playtest without extra wiring.
    pub fn spawn_by_def_id(&mut self, def_id: &str, x: f32, y: f32) -> Result<u64, String> {
        let (stable_id, is_structure, is_resource) = {
            let table = crate::content::content();
            let def = table
                .get(def_id)
                .ok_or_else(|| format!("unknown unit definition {def_id:?}"))?;
            let is_res = matches!(
                def.kind,
                crate::content::UnitKindId::Mine | crate::content::UnitKindId::AetherRift
            );
            (
                crate::content::intern_id(&def.id),
                def.is_structure(),
                is_res,
            )
        };

        let extra = if is_structure && !is_resource {
            Some(crate::economy::Building::new(stable_id))
        } else {
            None
        };
        let entity =
            self.spawn_definition(stable_id, x.clamp(-0.98, 0.98), y.clamp(-0.98, 0.98), extra);
        let _ = self.world.insert_one(entity, FreeUnit);
        Ok(entity.to_bits().get())
    }

    /// Walkable cells ringing a structure, nearest ring first.
    ///
    /// Structures occupy their own footprint, so a route *to* one always fails:
    /// the target cell is blocked by definition. Approaching means choosing a
    /// neighbour.
    pub fn walkable_neighbours(&self, target: Vec3, max_radius: i32) -> Vec<Vec3> {
        let (cx, cy) = self.world_to_grid(target);
        let mut out = Vec::new();
        if self.map.is_walkable(cx, cy) {
            out.push(self.grid_to_world((cx, cy)));
        }
        for radius in 1..=max_radius {
            for dx in -radius..=radius {
                for dy in -radius..=radius {
                    if dx.abs() != radius && dy.abs() != radius {
                        continue; // ring only
                    }
                    let (gx, gy) = (cx + dx, cy + dy);
                    if gx < 0 || gx >= MAP_SIZE as i32 || gy < 0 || gy >= MAP_SIZE as i32 {
                        continue;
                    }
                    if self.map.is_walkable(gx, gy) {
                        let w = self.grid_to_world((gx, gy));
                        if !out.iter().any(|e: &Vec3| e.distance(w) < 1e-4) {
                            out.push(w);
                        }
                    }
                }
            }
        }
        out.sort_by(|a, b| {
            a.distance_squared(target)
                .partial_cmp(&b.distance_squared(target))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        out
    }

    /// Does this unit need a fresh route to `goal`?
    ///
    /// Existence of a `Path` is not enough. A path survives the moment its
    /// destination changes, and a worker whose trip flips from mine to refinery
    /// would otherwise keep walking the old route forever. Comparing the
    /// route's final waypoint against the actual goal catches both a stale
    /// path and one built for a different target.
    pub fn needs_route(&self, entity: hecs::Entity, goal: Vec3) -> bool {
        let Ok(path) = self.world.get::<&Path>(entity) else {
            return true;
        };
        if path.0.is_empty() {
            return true;
        }
        // The route is reusable only if it was built for this goal and still
        // has waypoints left to walk.
        match self.world.get::<&RouteGoal>(entity) {
            Ok(existing) => existing.0.distance(goal) > 0.05,
            Err(_) => true,
        }
    }

    /// How many cells out from `target` the first walkable cell is.
    ///
    /// `route_to_structure` has to search *outside* a structure to find a cell a
    /// worker can stand on, so its ring must be wider than the structure's own
    /// footprint.
    ///
    /// The ring used to be a literal `3`. That is a cell count standing in for a
    /// world-space distance, and it only worked by coincidence: footprints are
    /// world radii, so they cover 5 cells at 20x20 but 16 at 64x64. Finer grid,
    /// wider footprint, and the whole search sat *inside* the structure's own
    /// occupied cells -- finding nothing, leaving workers at their destination
    /// holding a full load forever.
    ///
    /// Derived from the occupied map rather than from the content tables, because
    /// the radius actually stamped into `map.occupied` is not always the one in
    /// the definition: a structure placed by archetype claims a different
    /// footprint than the authored content says. Asking the map what it really
    /// contains cannot fall behind either.
    pub fn escape_radius_cells(&self, target: Vec3) -> i32 {
        let (cx, cy) = self.world_to_grid(target);
        // The target cell itself counts as "not needing an escape".
        for r in 1..=MAP_SIZE as i32 {
            let mut ring_has_walkable = false;
            let mut found = false;
            for dx in -r..=r {
                for dy in -r..=r {
                    if dx.abs() != r && dy.abs() != r {
                        continue; // ring only
                    }
                    let (gx, gy) = (cx + dx, cy + dy);
                    if gx < 0 || gy < 0 || gx >= MAP_SIZE as i32 || gy >= MAP_SIZE as i32 {
                        continue;
                    }
                    if self.map.is_walkable(gx, gy) {
                        ring_has_walkable = true;
                        found = true;
                        break;
                    }
                }
                if found {
                    break;
                }
            }
            if ring_has_walkable {
                return r;
            }
        }
        MAP_SIZE as i32
    }

    /// Route to a structure, choosing a neighbour that is actually reachable.
    ///
    /// "Walkable" is not enough: a cell can be open and still be sealed off by
    /// terrain, so candidates are validated with a real path query and the
    /// first one that works wins. Without this a unit can pick a legal-looking
    /// cell, fail to path, and stand still forever.
    pub fn route_to_structure(&self, from: Vec3, target: Vec3) -> Option<(Vec3, Vec<Vec3>)> {
        for candidate in self.walkable_neighbours(target, self.escape_radius_cells(target)) {
            if let Some(path) = self.find_path(from, candidate)
                && !path.is_empty()
            {
                return Some((candidate, path));
            }
        }
        // Already standing on it: no route needed.
        None
    }

    /// Order a worker to a specific resource node.
    ///
    /// Self-assignment picks the *nearest* node, which is fine for an idle
    /// worker but wrong the moment a base has several: a player balancing two
    /// mines, or one that only wants aether, has no way to say so.
    pub fn assign_worker_to_node(&mut self, worker: hecs::Entity, node: hecs::Entity) -> bool {
        if self.world.get::<&crate::economy::Cargo>(worker).is_err() {
            return false;
        }
        if self.world.get::<&ResourceNode>(node).is_err() {
            return false;
        }
        match self.world.get::<&mut Gatherer>(worker) {
            Ok(mut g) => {
                g.target_mine = Some(node);
                g.harvest_cooldown = 0.0;
            }
            Err(_) => return false,
        }

        // Send it there.
        //
        // Setting the target without a path left the worker standing still: it
        // knew what to mine and had no way to walk to it. `move_selected` has
        // always done both halves, and the browser check only caught this once
        // workers stopped self-starting -- a player who right-clicked a node
        // watched a stationary worker for the rest of the match.
        let from = self
            .world
            .get::<&Unit>(worker)
            .map(|u| u.position)
            .unwrap_or(Vec3::ZERO);
        let to = self
            .world
            .get::<&Unit>(node)
            .map(|u| u.position)
            .unwrap_or(from);
        if let Some(path) = self.find_path(from, to) {
            let _ = self.world.insert_one(worker, Path(path));
        } else if let Ok(mut g) = self.world.get::<&mut Gatherer>(worker) {
            // No route: the target would strand it. Undo rather than promise a
            // delivery that cannot happen.
            g.target_mine = None;
            return false;
        }
        true
    }

    /// Closest resource node to a position, if any remain.
    pub fn nearest_resource_node(&self, from: Vec3) -> Option<hecs::Entity> {
        let mut best: Option<(hecs::Entity, f32)> = None;
        for (id, (unit, _node)) in self.world.query::<(&Unit, &ResourceNode)>().iter() {
            let d = (unit.position - from).length();
            if best.map(|(_, bd)| d < bd).unwrap_or(true) {
                best = Some((id, d));
            }
        }
        best.map(|(id, _)| id)
    }

    /// Mark the cells a structure covers so pathfinding routes around it.
    pub fn claim_cells(&mut self, _entity: hecs::Entity, x: f32, y: f32, radius: f32) {
        let (cx, cy) = self.world_to_grid(Vec3::new(x, y, 0.0));
        let r = (radius / (2.0 / MAP_SIZE as f32)).ceil() as i32;
        for dx in -r..=r {
            for dy in -r..=r {
                let gx = cx + dx;
                let gy = cy + dy;
                if gx < 0 || gx >= MAP_SIZE as i32 || gy < 0 || gy >= MAP_SIZE as i32 {
                    continue;
                }
                self.map.occupied[gx as usize][gy as usize] = true;
            }
        }
        self.invalidate_flow_fields();
    }

    /// Drop every cached flow field.
    ///
    /// Routes were solved against the walkability that existed when they were
    /// built. After a structure appears or dies those routes are stale, and a
    /// unit following one walks into a wall. Dropping them costs one re-solve
    /// per ordered unit and is always correct.
    pub fn invalidate_flow_fields(&mut self) {
        let cached: Vec<hecs::Entity> = self
            .world
            .query::<&FlowTarget>()
            .iter()
            .map(|(id, _)| id)
            .collect();
        for id in cached {
            let _ = self.world.remove_one::<FlowTarget>(id);
        }
    }

    pub fn spawn_unit_archetype(
        &mut self,
        faction: Faction,
        kind: UnitKind,
        x: f32,
        y: f32,
    ) -> hecs::Entity {
        let def_id = Self::archetype_def_id(faction, kind);
        // Scenario placement is free; see [FreeUnit].
        let extra = match kind {
            UnitKind::HeadQuarters | UnitKind::Barracks | UnitKind::Refinery | UnitKind::Tower => {
                Some(crate::economy::Building::new(def_id))
            }
            _ => None,
        };
        let entity = self.spawn_definition(def_id, x, y, extra);
        let _ = self.world.insert_one(entity, FreeUnit);
        entity
    }

    pub fn spawn_unit(&mut self, x: f32, y: f32, alliance: u8) {
        match alliance {
            0 => {
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, x, y);
            }
            1 => {
                self.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, x, y);
            }
            2 => {
                // Historically alliance 2 was also used for gold mines or towers
                self.spawn_unit_archetype(Faction::Neutral, UnitKind::Mine, x, y);
            }
            _ => {
                self.spawn_unit_archetype(Faction::Neutral, UnitKind::Mine, x, y);
            }
        }
    }

    /// Load a mission by catalogue index.
    ///
    /// Kept as a thin shim over [Self::load_mission] because a dozen call
    /// sites and the Dart bridge refer to missions positionally; the mission
    /// *content* now lives entirely in `content/missions/*.json`, so adding one
    /// never touches this file.
    pub fn load_campaign_mission(&mut self, mission_index: usize) -> bool {
        let catalogue = crate::missions::catalogue();
        let Some(id) = catalogue.all().get(mission_index).map(|m| m.id.clone()) else {
            return false;
        };
        self.load_mission(&id).is_ok()
    }

    /// Load a mission by stable ID.
    pub fn load_campaign_mission_id(&mut self, mission_id: &str) -> bool {
        self.load_mission(mission_id).is_ok()
    }

    pub fn save_scene(&self) -> String {
        let mut grid = Vec::with_capacity(MAP_SIZE * MAP_SIZE);
        let mut elevation = Vec::with_capacity(MAP_SIZE * MAP_SIZE);
        let mut water = Vec::with_capacity(MAP_SIZE * MAP_SIZE);
        // Row-major (y outer, x inner) to match every other serialization
        // boundary and the Flutter minimap. See `MapGrid` in coords.dart.
        for y in 0..MAP_SIZE {
            for x in 0..MAP_SIZE {
                grid.push(self.map.grid[x][y]);
                elevation.push(self.map.elevation[x][y]);
                water.push(self.map.water[x][y]);
            }
        }

        let mut units = Vec::new();
        for (id, (unit, arch)) in self.world.query::<(&Unit, &Archetype)>().iter() {
            let hp = self
                .world
                .get::<&CombatStats>(id)
                .map(|s| s.hp)
                .unwrap_or(100.0);
            let def_id = self
                .world
                .get::<&DefinitionRef>(id)
                .ok()
                .map(|d| d.0.to_string());
            let resource_amount = self
                .world
                .get::<&ResourceNode>(id)
                .ok()
                .map(|r| r.amount_remaining);
            units.push(UnitSceneEntry {
                x: unit.position.x,
                y: unit.position.y,
                kind: arch.kind,
                faction: arch.faction,
                hp,
                def_id,
                resource_amount,
            });
        }

        let scene = SceneData {
            version: 1,
            player_gold: self.player_gold,
            player_aether: self.player_aether,
            camera: Some(self.camera),
            theme: self.map.theme,
            grid,
            elevation,
            water,
            units,
        };

        // Previously `unwrap_or_default()`, which returned an empty string on
        // failure. Dart wrote that empty string to disk and reported success,
        // so a serialisation error destroyed a scene silently. Now the reason
        // is recorded and the empty payload is treated as a failure by the
        // Dart side rather than as a valid document.
        match serde_json::to_string_pretty(&scene) {
            Ok(json) => json,
            Err(e) => {
                diagnostics::error(
                    "io",
                    format!("save_scene: scene serialisation failed, refusing to save: {e}"),
                );
                String::new()
            }
        }
    }

    pub fn load_scene(&mut self, json_str: &str) -> bool {
        if let Ok(scene) = serde_json::from_str::<SceneData>(json_str) {
            self.clear_units();
            self.player_gold = scene.player_gold;
            self.player_aether = scene.player_aether;

            self.map.occupied = [[false; MAP_SIZE]; MAP_SIZE];
            self.map.water = [[false; MAP_SIZE]; MAP_SIZE];
            self.map.theme = scene.theme;
            let mut idx = 0;
            for y in 0..MAP_SIZE {
                for x in 0..MAP_SIZE {
                    if idx < scene.grid.len() {
                        self.map.grid[x][y] = scene.grid[idx];
                    }
                    if idx < scene.elevation.len() {
                        self.map.elevation[x][y] = scene.elevation[idx];
                    }
                    if idx < scene.water.len() {
                        self.map.water[x][y] = scene.water[idx];
                    }
                    idx += 1;
                }
            }

            // Absent in pre-camera scenes, in which case the authored view is
            // the whole map.
            if let Some(camera) = scene.camera {
                self.set_camera(camera.pos.x, camera.pos.y, camera.zoom);
            } else {
                self.set_camera(0.0, 0.0, 1.0);
            }

            for entry in scene.units {
                let entity = if let Some(ref did) = entry.def_id
                    && crate::content::content().get(did).is_some()
                {
                    let bits = self.spawn_by_def_id(did, entry.x, entry.y).ok();
                    bits.and_then(hecs::Entity::from_bits).unwrap_or_else(|| {
                        self.spawn_unit_archetype(entry.faction, entry.kind, entry.x, entry.y)
                    })
                } else {
                    self.spawn_unit_archetype(entry.faction, entry.kind, entry.x, entry.y)
                };
                if let Ok(mut stats) = self.world.get::<&mut CombatStats>(entity) {
                    stats.hp = entry.hp.min(stats.max_hp);
                }
                if let Some(amount) = entry.resource_amount
                    && let Ok(mut res) = self.world.get::<&mut ResourceNode>(entity)
                {
                    res.amount_remaining = amount;
                    res.gold_remaining = amount;
                }
            }
            self.invalidate_flow_fields();
            true
        } else {
            false
        }
    }

    /// Walkability in canonical row-major order (`index == y * MAP_SIZE + x`).
    ///
    /// This is the single definition of grid serialization order. `save_map`,
    /// `save_scene` and the bridge accessors must all agree with it, or the
    /// Flutter minimap and 2D canvas painter display a transposed map.
    pub fn map_grid_row_major(&self) -> Vec<bool> {
        let mut out = Vec::with_capacity(MAP_SIZE * MAP_SIZE);
        for y in 0..MAP_SIZE {
            for x in 0..MAP_SIZE {
                out.push(self.map.grid[x][y]);
            }
        }
        out
    }

    /// Elevation in canonical row-major order. See `map_grid_row_major`.
    /// The surface-water mask in row-major order, matching
    /// [Self::save_map]'s fourth line.
    pub fn map_water_row_major(&self) -> Vec<bool> {
        let mut out = Vec::with_capacity(MAP_SIZE * MAP_SIZE);
        for y in 0..MAP_SIZE {
            for x in 0..MAP_SIZE {
                out.push(self.map.water[x][y]);
            }
        }
        out
    }

    pub fn map_elevation_row_major(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(MAP_SIZE * MAP_SIZE);
        for y in 0..MAP_SIZE {
            for x in 0..MAP_SIZE {
                out.push(self.map.elevation[x][y]);
            }
        }
        out
    }

    /// Whether this entity belongs to the player.
    ///
    /// The single gate on selection. Everything the player can order runs
    /// through `Selected`, so this is also the gate on *issuing* orders, and it
    /// is the reason an enemy can no longer be picked up by a selection drag and
    /// sent somewhere by a right-click.
    ///
    /// Structures are included: they are the player's, and the inspector,
    /// demolish and cancel all operate on a selection. Whether a selected
    /// structure *accepts* a movement order is a separate question, answered by
    /// [`Self::is_mobile`].
    fn is_player_owned(&self, id: hecs::Entity) -> bool {
        self.world
            .get::<&CombatStats>(id)
            .map(|s| s.alliance == PLAYER_ALLIANCE)
            .unwrap_or(false)
    }

    /// Whether this entity can be given a movement or gathering order.
    ///
    /// A refinery has a position and it has a `Path` component, so nothing about
    /// the type system stops it being ordered to walk to a gold mine. It would
    /// not move -- every structure has `speed: 0.0` -- but it would carry a
    /// `Gatherer` and a `Path` it can never complete, forever, and the player
    /// would have no reason to know it was selected.
    fn is_mobile(&self, id: hecs::Entity) -> bool {
        self.world
            .get::<&DefinitionRef>(id)
            .ok()
            .map(|d| d.0)
            .and_then(|did| {
                crate::content::content()
                    .get(did)
                    .map(|d| !d.is_structure())
            })
            .unwrap_or(false)
    }

    /// Editor-mode click selection: picks any entity (ally, enemy, structure,
    /// or resource node) so authors can inspect, tweak, or delete everything
    /// they placed on the map.
    pub fn select_any_at(&mut self, x: f32, y: f32) {
        self.clear_selection();
        let mut nearest = None;
        let mut min_dist = 0.16;
        let click_pos = Vec3::new(x, y, 0.0);
        for (id, unit) in self.world.query::<&Unit>().iter() {
            let dist = (unit.position - click_pos).length();
            if dist < min_dist {
                min_dist = dist;
                nearest = Some(id);
            }
        }
        if let Some(id) = nearest {
            let _ = self.world.insert_one(id, Selected);
        }
    }

    /// Editor-mode box selection: selects all entities inside the rectangle
    /// regardless of faction so authors can batch-delete or restyle squads.
    pub fn select_any_area(&mut self, x1: f32, y1: f32, x2: f32, y2: f32) {
        self.clear_selection();
        let min_x = x1.min(x2);
        let max_x = x1.max(x2);
        let min_y = y1.min(y2);
        let max_y = y1.max(y2);

        let mut to_select = Vec::new();
        for (id, unit) in self.world.query::<&Unit>().iter() {
            let up = unit.position;
            if up.x >= min_x && up.x <= max_x && up.y >= min_y && up.y <= max_y {
                to_select.push(id);
            }
        }
        for id in to_select {
            let _ = self.world.insert_one(id, Selected);
        }
    }

    pub fn select_at(&mut self, x: f32, y: f32) {
        let mut to_remove = Vec::new();
        for (id, _) in self.world.query::<&Selected>().iter() {
            to_remove.push(id);
        }
        for id in to_remove {
            let _ = self.world.remove_one::<Selected>(id);
        }

        let mut nearest = None;
        let mut min_dist = 0.085; // crisp selection radius scaled to realistic unit footprints
        let click_pos = Vec3::new(x, y, 0.0);
        for (id, unit) in self.world.query::<&Unit>().iter() {
            if !self.is_player_owned(id) {
                continue;
            }
            let dist = (unit.position - click_pos).length();
            if dist < min_dist {
                min_dist = dist;
                nearest = Some(id);
            }
        }
        if let Some(id) = nearest {
            let _ = self.world.insert_one(id, Selected);
        }
    }

    pub fn select_area(&mut self, x1: f32, y1: f32, x2: f32, y2: f32) {
        let mut to_remove = Vec::new();
        for (id, _) in self.world.query::<&Selected>().iter() {
            to_remove.push(id);
        }
        for id in to_remove {
            let _ = self.world.remove_one::<Selected>(id);
        }

        let min_x = x1.min(x2);
        let max_x = x1.max(x2);
        let min_y = y1.min(y2);
        let max_y = y1.max(y2);

        let mut to_select = Vec::new();
        for (id, unit) in self.world.query::<&Unit>().iter() {
            if !self.is_player_owned(id) {
                continue;
            }
            let up = unit.position;
            if up.x >= min_x && up.x <= max_x && up.y >= min_y && up.y <= max_y {
                to_select.push(id);
            }
        }
        for id in to_select {
            let _ = self.world.insert_one(id, Selected);
        }
    }

    pub fn move_selected(&mut self, target_x: f32, target_y: f32) {
        // Structures are the player's and can be selected -- the inspector,
        // demolish and cancel all work off a selection -- but they do not accept
        // movement or gathering orders. They cannot obey one either: every
        // structure has `speed: 0.0`, so a `Path` handed to a refinery is one it
        // can never complete and never clear, leaving permanent order state on a
        // building the player has no reason to think they selected.
        let mut to_update = Vec::new();
        for (id, (unit, _)) in self.world.query::<(&Unit, &Selected)>().iter() {
            if !self.is_mobile(id) {
                continue;
            }
            to_update.push((id, unit.position));
        }

        // Check if clicked near a Gold Mine (alliance == 2)
        let click_pos = Vec3::new(target_x, target_y, 0.0);
        let mut clicked_mine = None;
        for (mine_id, (unit, _)) in self.world.query::<(&Unit, &ResourceNode)>().iter() {
            let dist = (unit.position - click_pos).length();
            if dist < 0.15 {
                clicked_mine = Some(mine_id);
                break;
            }
        }

        let mine_pos = if let Some(mine_entity) = clicked_mine {
            if let Ok(mine_unit) = self.world.get::<&Unit>(mine_entity) {
                Some(mine_unit.position)
            } else {
                None
            }
        } else {
            None
        };

        let target_world = Vec3::new(target_x, target_y, 0.0);
        let target_grid_pos = self.world_to_grid(target_world);
        let target_grid = (
            target_grid_pos.0.clamp(0, MAP_SIZE as i32 - 1) as usize,
            target_grid_pos.1.clamp(0, MAP_SIZE as i32 - 1) as usize,
        );

        let shared_flow_field = FlowField::new(target_grid, target_world, &self.map);

        let had_movers = !to_update.is_empty();
        let mover_ids: Vec<hecs::Entity> = to_update.iter().map(|(id, _)| *id).collect();
        for (id, start_pos) in to_update {
            let _ = self.world.remove_one::<Path>(id);

            if let Some(mine_entity) = clicked_mine {
                let _ = self.world.insert_one(
                    id,
                    Gatherer {
                        target_mine: Some(mine_entity),
                        harvest_cooldown: 0.0,
                    },
                );
                if let Some(pos) = mine_pos
                    && let Some(path) = self.find_path(start_pos, pos)
                {
                    let _ = self.world.insert_one(id, Path(path));
                }
            } else {
                let _ = self.world.remove_one::<Gatherer>(id);
                let _ = self
                    .world
                    .insert_one(id, FlowTarget(shared_flow_field.clone()));
            }
        }
        if had_movers {
            let ping_pos = mine_pos.unwrap_or(target_world);
            let ping_color = if clicked_mine.is_some() {
                [1.0, 0.85, 0.25]
            } else {
                [0.25, 0.96, 0.72]
            };
            self.push_order_ping(ping_pos, ping_color);
            let kind = if clicked_mine.is_some() {
                "order_gather"
            } else {
                "order_move"
            };
            self.push_order_audio(kind, mover_ids);
        }
    }

    /// Cancel every order on the selected units.
    pub fn order_stop(&mut self) -> usize {
        let targets: Vec<hecs::Entity> = self
            .world
            .query::<&Selected>()
            .iter()
            .map(|(id, _)| id)
            .collect();
        let n = targets.len();
        for &id in &targets {
            let _ = self.world.remove_one::<Path>(id);
            let _ = self.world.remove_one::<FlowTarget>(id);
            let _ = self.world.remove_one::<Gatherer>(id);
            // Cargo also identifies workers that can accept future collect orders.
            let _ = self.world.insert_one(id, UnitStance(Stance::Idle));
        }
        if n > 0 {
            self.push_order_audio("order_stop", targets);
        }
        n
    }

    /// Hold position. Units keep fighting but will not walk.
    /// Hold: stop and stand where you are.
    ///
    /// Returns the number of units given the order, and refuses without side
    /// effects when nothing is selected: no orders cleared, no stance written.
    ///
    /// Asserted rather than assumed, because "hold with an empty selection" is
    /// reachable in ordinary play -- a click that emptied the selection, a hotkey
    /// pressed a moment later -- and a version that quietly acted on whatever it
    /// found anyway would turn a no-op into data loss.
    pub fn order_hold(&mut self) -> usize {
        let targets: Vec<hecs::Entity> = self
            .world
            .query::<&Selected>()
            .iter()
            .map(|(id, _)| id)
            .collect();
        let n = targets.len();
        for &id in &targets {
            let _ = self.world.remove_one::<Path>(id);
            let _ = self.world.remove_one::<FlowTarget>(id);
            let _ = self.world.remove_one::<Gatherer>(id);
            let _ = self.world.insert_one(id, UnitStance(Stance::Holding));
        }
        if n > 0 {
            self.push_order_audio("order_hold", targets);
        }
        n
    }

    /// Attack-move to a point: walk there, stopping to engage anything in range.
    ///
    /// This is the order that makes the flow-field AI legible. A plain move
    /// walks past a battle; attack-move stops and fights it, which is what a
    /// player means by "go there and deal with what is in the way".
    /// Right-click on a target: attack that unit.
    ///
    /// Selection is restricted to what the player owns, so a hostile unit can no
    /// longer be picked up by a click and then ordered somewhere. Attacking has
    /// to be its own gesture, aimed at the target rather than routed through the
    /// selection. Right-clicking a hostile walks the selection to it; right-
    /// clicking anything else is an ordinary move, so one button does both and
    /// the player never has to pick a mode to hit an enemy.
    ///
    /// Returns the number of units given the order, so a click on empty terrain
    /// reports honestly instead of silently doing nothing.
    pub fn order_attack_target(&mut self, target_x: f32, target_y: f32) -> usize {
        let click = Vec3::new(target_x, target_y, 0.0);
        let mut hostile: Option<(hecs::Entity, f32)> = None;
        for (id, (unit, stats)) in self.world.query::<(&Unit, &CombatStats)>().iter() {
            if stats.alliance == PLAYER_ALLIANCE {
                continue;
            }
            // A resource node is not an enemy. It is neutral, and right-clicking
            // one is a gather order, which `move_selected` handles by sniffing
            // for a node.
            if self.world.get::<&ResourceNode>(id).is_ok() {
                continue;
            }
            let d = (unit.position - click).length();
            if d < 0.2 && hostile.map(|(_, hd)| d < hd).unwrap_or(true) {
                hostile = Some((id, d));
            }
        }

        // A resource node under the cursor is a collect order, not an attack and
        // not a move. Checked before the hostile branch so a vent standing beside
        // an enemy still reads as the vent.
        if let Some(node) = self.node_at(click) {
            return self.order_selected_collect(node);
        }

        match hostile {
            Some((id, _)) => {
                let pos = self
                    .world
                    .get::<&Unit>(id)
                    .ok()
                    .map(|u| u.position)
                    .unwrap_or(click);
                self.order_attack_move(pos.x, pos.y)
            }
            // Not a target, so it is a move.
            None => {
                let n = self.selected_mobile_count();
                self.move_selected(target_x, target_y);
                n
            }
        }
    }

    /// The resource node under a click, if any.
    fn node_at(&self, at: Vec3) -> Option<hecs::Entity> {
        self.world
            .query::<(&Unit, &crate::game::ResourceNode)>()
            .iter()
            .find(|(_, (u, _))| (u.position - at).length() < 0.2)
            .map(|(id, _)| id)
    }

    /// Send the selection to a resource node.
    ///
    /// Workers and refineries answer the same gesture. A worker walks out and
    /// carries the hold home; a refinery attaches and draws where it stands,
    /// which only works if the node takes one collector and only if the refinery
    /// is in range. Refusals are counted rather than swallowed and the first is
    /// logged, so "that needs a refinery beside it" reaches the player instead of
    /// the order failing in silence.
    pub fn order_selected_collect(&mut self, node: hecs::Entity) -> usize {
        let selection: Vec<hecs::Entity> = self
            .world
            .query::<&Selected>()
            .iter()
            .map(|(id, _)| id)
            .collect();
        let mut ordered = 0usize;
        let mut ordered_ids: Vec<hecs::Entity> = Vec::new();
        let mut first_refusal: Option<crate::economy::Refusal> = None;
        for id in selection {
            match self.order_collect(id, node) {
                Ok(()) => {
                    ordered += 1;
                    ordered_ids.push(id);
                }
                Err(e) => {
                    if first_refusal.is_none() {
                        first_refusal = Some(e);
                    }
                }
            }
        }
        if ordered == 0
            && let Some(e) = first_refusal
        {
            crate::diagnostics::warn("orders", format!("collect refused: {}", e.reason()));
        }
        if ordered > 0 {
            self.push_order_audio("order_gather", ordered_ids);
        }
        ordered
    }

    /// How many of the selected units can actually be given an order.
    fn selected_mobile_count(&self) -> usize {
        self.world
            .query::<(&Unit, &Selected)>()
            .iter()
            .filter(|(id, _)| self.is_mobile(*id))
            .count()
    }

    pub fn order_attack_move(&mut self, target_x: f32, target_y: f32) -> usize {
        let targets: Vec<(hecs::Entity, Vec3)> = self
            .world
            .query::<(&Unit, &Selected)>()
            .iter()
            .map(|(id, (unit, _))| (id, unit.position))
            .collect();
        let n = targets.len();
        if n == 0 {
            return 0;
        }

        let target_world = Vec3::new(target_x, target_y, 0.0);
        let grid = self.world_to_grid(target_world);
        let target_grid = (
            grid.0.clamp(0, MAP_SIZE as i32 - 1) as usize,
            grid.1.clamp(0, MAP_SIZE as i32 - 1) as usize,
        );
        let shared = FlowField::new(target_grid, target_world, &self.map);

        let ids: Vec<hecs::Entity> = targets.iter().map(|(id, _)| *id).collect();
        for (id, _pos) in targets {
            let _ = self.world.remove_one::<Path>(id);
            let _ = self.world.remove_one::<Gatherer>(id);
            let _ = self.world.insert_one(id, FlowTarget(shared.clone()));
            let _ = self.world.insert_one(id, UnitStance(Stance::Aggressive));
        }
        self.push_order_ping(target_world, [1.0, 0.34, 0.22]);
        self.push_order_audio("order_attack", ids);
        n
    }

    /// Add to the selection instead of replacing it.
    pub fn select_add_at(&mut self, x: f32, y: f32) {
        let click = Vec3::new(x, y, 0.0);
        let mut best: Option<(hecs::Entity, f32)> = None;
        for (id, unit) in self.world.query::<&Unit>().iter() {
            if !self.is_player_owned(id) {
                continue;
            }
            let d = (unit.position - click).length();
            if d < 0.15 && best.map(|(_, bd)| d < bd).unwrap_or(true) {
                best = Some((id, d));
            }
        }
        if let Some((id, _)) = best
            && self.world.get::<&Selected>(id).is_err()
        {
            let _ = self.world.insert_one(id, Selected);
        }
    }

    /// Remove one unit from the selection.
    pub fn select_remove_at(&mut self, x: f32, y: f32) {
        let click = Vec3::new(x, y, 0.0);
        let mut best: Option<(hecs::Entity, f32)> = None;
        for (id, unit) in self.world.query::<&Unit>().iter() {
            if !self.is_player_owned(id) {
                continue;
            }
            let d = (unit.position - click).length();
            if d < 0.15 && best.map(|(_, bd)| d < bd).unwrap_or(true) {
                best = Some((id, d));
            }
        }
        if let Some((id, _)) = best {
            let _ = self.world.remove_one::<Selected>(id);
        }
    }

    /// Select every player unit sharing the type of whatever sits under the
    /// cursor. Double-click behaviour.
    ///
    /// Replaces the selection rather than extending it, matching the convention
    /// every RTS uses. Adding instead makes "select all infantry" accumulate
    /// whatever happened to be selected before, so the command is not
    /// idempotent and a second press changes nothing -- the player cannot tell
    /// whether it worked.
    pub fn select_same_type_at(&mut self, x: f32, y: f32) {
        let click = Vec3::new(x, y, 0.0);
        let mut best: Option<(hecs::Entity, f32)> = None;
        for (id, unit) in self.world.query::<&Unit>().iter() {
            if !self.is_player_owned(id) {
                continue;
            }
            let d = (unit.position - click).length();
            if d < 0.15 && best.map(|(_, bd)| d < bd).unwrap_or(true) {
                best = Some((id, d));
            }
        }
        let Some((seed, _)) = best else { return };

        let seed_info = self
            .world
            .get::<&DefinitionRef>(seed)
            .ok()
            .map(|d| d.0)
            .and_then(|did| {
                crate::content::content().get(did).map(|def| {
                    (
                        def.faction == crate::content::FactionId::Vanguard,
                        crate::content::intern_id(&def.id),
                    )
                })
            });
        let Some((is_player, id)) = seed_info else {
            return;
        };

        // Only now that there is something to select: a double-click on empty
        // terrain should leave the current selection alone.
        self.clear_selection();

        // Collected first: inserting while iterating the same query borrows the
        // world both ways.
        let matching: Vec<hecs::Entity> = self
            .world
            .query::<&DefinitionRef>()
            .iter()
            .filter(|(_, dref)| dref.0 == id)
            .map(|(eid, _)| eid)
            .collect();
        if is_player {
            for eid in matching {
                let _ = self.world.insert_one(eid, Selected);
            }
        }
    }

    /// Add a rectangle to the selection rather than replacing it.
    pub fn select_add_area(&mut self, x1: f32, y1: f32, x2: f32, y2: f32) {
        let (min_x, max_x) = (x1.min(x2), x1.max(x2));
        let (min_y, max_y) = (y1.min(y2), y1.max(y2));
        let inside: Vec<hecs::Entity> = self
            .world
            .query::<(&Unit, &CombatStats)>()
            .iter()
            .filter(|(_, (unit, stats))| {
                let p = unit.position;
                p.x >= min_x
                    && p.x <= max_x
                    && p.y >= min_y
                    && p.y <= max_y
                    && stats.alliance == PLAYER_ALLIANCE
            })
            .map(|(id, _)| id)
            .collect();
        for id in inside {
            let _ = self.world.insert_one(id, Selected);
        }
    }

    pub fn clear_selection(&mut self) {
        let ids: Vec<hecs::Entity> = self
            .world
            .query::<&Selected>()
            .iter()
            .map(|(id, _)| id)
            .collect();
        for id in ids {
            let _ = self.world.remove_one::<Selected>(id);
        }
    }

    pub fn compute_state_checksum(&self) -> u64 {
        let mut hasher: u64 = 0x1505; // djb2 hash seed
        hasher = hasher.wrapping_mul(33).wrapping_add(self.tick_count);
        hasher = hasher
            .wrapping_mul(33)
            .wrapping_add(self.player_gold as u64);
        hasher = hasher
            .wrapping_mul(33)
            .wrapping_add(self.player_aether as u64);

        let mut unit_data: Vec<([u32; 3], u32, Option<[u32; 2]>)> = self
            .world
            .query::<(&Unit, Option<&CombatStats>)>()
            .iter()
            .map(|(_, (unit, stats))| {
                let pos = [
                    unit.position.x.to_bits(),
                    unit.position.y.to_bits(),
                    unit.position.z.to_bits(),
                ];
                let speed = unit.speed.to_bits();
                let cs = stats.map(|s| [s.hp.to_bits(), s.alliance as u32]);
                (pos, speed, cs)
            })
            .collect();

        unit_data.sort_by_key(|(pos, speed, _)| (*pos, *speed));

        for (pos, speed, cs) in unit_data {
            hasher = hasher.wrapping_mul(33).wrapping_add(pos[0] as u64);
            hasher = hasher.wrapping_mul(33).wrapping_add(pos[1] as u64);
            hasher = hasher.wrapping_mul(33).wrapping_add(speed as u64);
            if let Some([hp, alliance]) = cs {
                hasher = hasher.wrapping_mul(33).wrapping_add(hp as u64);
                hasher = hasher.wrapping_mul(33).wrapping_add(alliance as u64);
            }
        }

        hasher
    }

    pub fn find_path(&self, start: Vec3, end: Vec3) -> Option<Vec<Vec3>> {
        let start_grid = self.world_to_grid(start);
        let end_grid = self.world_to_grid(end);

        let result = astar(
            &start_grid,
            |&(x, y)| {
                let mut successors = Vec::new();
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let nx = x + dx;
                        let ny = y + dy;
                        if self.map.is_walkable(nx, ny) {
                            let cost = if dx == 0 || dy == 0 { 10 } else { 14 }; // 1.0 vs 1.414 scaled
                            successors.push(((nx, ny), cost));
                        }
                    }
                }
                successors
            },
            |&(x, y)| ((x - end_grid.0).abs() + (y - end_grid.1).abs()) * 10,
            |&(x, y)| x == end_grid.0 && y == end_grid.1,
        );

        result.map(|(path, _)| path.into_iter().map(|p| self.grid_to_world(p)).collect())
    }

    pub fn world_to_grid(&self, pos: Vec3) -> (i32, i32) {
        let x = (((pos.x + 1.0) / 2.0 * MAP_SIZE as f32) as i32).clamp(0, MAP_SIZE as i32 - 1);
        let y = (((pos.y + 1.0) / 2.0 * MAP_SIZE as f32) as i32).clamp(0, MAP_SIZE as i32 - 1);
        (x, y)
    }

    pub fn grid_to_world(&self, grid: (i32, i32)) -> Vec3 {
        let x = (grid.0 as f32 / MAP_SIZE as f32) * 2.0 - 1.0 + (1.0 / MAP_SIZE as f32);
        let y = (grid.1 as f32 / MAP_SIZE as f32) * 2.0 - 1.0 + (1.0 / MAP_SIZE as f32);
        Vec3::new(x, y, 0.0)
    }

    pub fn move_camera(&mut self, dx: f32, dy: f32) {
        self.camera_pos.x += dx;
        self.camera_pos.y += dy;
    }

    pub fn clear_units(&mut self) {
        let entities: Vec<hecs::Entity> = self.world.iter().map(|item| item.entity()).collect();
        for entity in entities {
            let _ = self.world.despawn(entity);
        }
        self.tracers.clear();
        self.bursts.clear();
        self.order_pings.clear();
        self.audio_events.clear();
        self.last_alert_pos = None;
        self.last_alert_tick = 0;
        if self.fog_of_war_enabled {
            self.visibility = [[0; MAP_SIZE]; MAP_SIZE];
        } else {
            self.visibility = [[2; MAP_SIZE]; MAP_SIZE];
        }
    }

    /// Enable or disable Fog of War. Turning it on resets unexplored shroud and
    /// immediately stamps vision around all living player units and structures.
    pub fn set_fog_of_war(&mut self, enabled: bool) {
        self.fog_of_war_enabled = enabled;
        if enabled {
            self.visibility = [[0; MAP_SIZE]; MAP_SIZE];
            self.recompute_visibility();
        } else {
            self.visibility = [[2; MAP_SIZE]; MAP_SIZE];
        }
    }

    /// Recompute player line-of-sight from every living Vanguard unit & structure's
    /// `sight` radius in `units.json`. Previously seen cells stay explored (`1`).
    pub fn recompute_visibility(&mut self) {
        for row in &mut self.visibility {
            for cell in row.iter_mut() {
                if *cell == 2 {
                    *cell = 1;
                }
            }
        }
        let table = crate::content::content();
        let cell_w = 2.0 / MAP_SIZE as f32;
        let sight_sources: Vec<(Vec3, f32)> = self
            .world
            .query::<(&Unit, &CombatStats, &DefinitionRef)>()
            .iter()
            .filter(|(_, (_, s, _))| s.alliance == PLAYER_ALLIANCE && s.hp > 0.0)
            .map(|(_, (u, _, d))| {
                let sight = table.get(d.0).map(|def| def.sight).unwrap_or(0.42);
                (u.position, sight.max(0.18))
            })
            .collect();

        for (pos, sight) in sight_sources {
            let (cx, cy) = self.world_to_grid(pos);
            let r_cells = (sight / cell_w).ceil() as i32;
            let sight_sq = sight * sight;
            let x0 = (cx - r_cells).max(0);
            let x1 = (cx + r_cells).min(MAP_SIZE as i32 - 1);
            let y0 = (cy - r_cells).max(0);
            let y1 = (cy + r_cells).min(MAP_SIZE as i32 - 1);
            for gx in x0..=x1 {
                for gy in y0..=y1 {
                    let wp = self.grid_to_world((gx, gy));
                    let dx = wp.x - pos.x;
                    let dy = wp.y - pos.y;
                    if dx * dx + dy * dy <= sight_sq {
                        self.visibility[gx as usize][gy as usize] = 2;
                    }
                }
            }
        }
    }

    /// True if `pos` is currently inside active player sight (or Fog of War is off).
    pub fn is_visible_to_player(&self, pos: Vec3) -> bool {
        if !self.fog_of_war_enabled {
            return true;
        }
        let (gx, gy) = self.world_to_grid(pos);
        let cx = gx.clamp(0, MAP_SIZE as i32 - 1) as usize;
        let cy = gy.clamp(0, MAP_SIZE as i32 - 1) as usize;
        self.visibility[cx][cy] >= 2
    }

    /// True if `pos` has been explored at any point (or Fog of War is off).
    pub fn is_explored_by_player(&self, pos: Vec3) -> bool {
        if !self.fog_of_war_enabled {
            return true;
        }
        let (gx, gy) = self.world_to_grid(pos);
        let cx = gx.clamp(0, MAP_SIZE as i32 - 1) as usize;
        let cy = gy.clamp(0, MAP_SIZE as i32 - 1) as usize;
        self.visibility[cx][cy] >= 1
    }

    /// Row-major `MAP_SIZE * MAP_SIZE` visibility bytes (`0`/`1`/`2`) for the minimap.
    pub fn visibility_grid_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(MAP_SIZE * MAP_SIZE);
        for y in 0..MAP_SIZE {
            for x in 0..MAP_SIZE {
                out.push(if self.fog_of_war_enabled {
                    self.visibility[x][y]
                } else {
                    2
                });
            }
        }
        out
    }

    /// Record a battlefield alert position (throttled to every 4s for combat hits).
    pub fn record_alert(&mut self, pos: Vec3) {
        if self.last_alert_pos.is_none() || self.tick_count >= self.last_alert_tick + 240 {
            self.last_alert_pos = Some(pos);
            self.last_alert_tick = self.tick_count;
        }
    }

    /// Latest battlefield alert coordinates as JSON `{"x":..,"y":..}`, or empty string.
    pub fn last_alert_json(&self) -> String {
        match self.last_alert_pos {
            Some(p) => format!("{{\"x\":{:.4},\"y\":{:.4}}}", p.x, p.y),
            None => String::new(),
        }
    }

    /// Select a specific set of live player-owned entities by raw `Entity::to_bits()`.
    /// Used by RTS Control Groups (`1..9`).
    pub fn select_entity_ids(&mut self, ids: &[u64]) -> usize {
        self.clear_selection();
        let mut count = 0usize;
        for &bits in ids {
            if let Some(entity) = hecs::Entity::from_bits(bits)
                && self.world.contains(entity)
                && self.is_player_owned(entity)
            {
                let _ = self.world.insert_one(entity, Selected);
                count += 1;
            }
        }
        count
    }

    /// Solar Paladin signature ability: every 4s, heals wounded nearby Vanguard
    /// units within 0.25 world units for +18 HP with a golden radiant burst.
    fn tick_paladin_heal_pulse(&mut self) {
        let paladins: Vec<Vec3> = self
            .world
            .query::<(&Unit, &CombatStats, &DefinitionRef)>()
            .iter()
            .filter(|(_, (_, s, d))| {
                s.alliance == PLAYER_ALLIANCE && s.hp > 0.0 && d.0 == "vanguard_paladin"
            })
            .map(|(_, (u, _, _))| u.position)
            .collect();
        if paladins.is_empty() {
            return;
        }

        let mut pulsed_paladins = Vec::new();
        for ppos in paladins {
            let mut healed_any = false;
            for (_, (u, stats)) in self.world.query_mut::<(&Unit, &mut CombatStats)>() {
                if stats.alliance == PLAYER_ALLIANCE
                    && stats.hp > 0.0
                    && stats.hp < stats.max_hp
                    && (u.position - ppos).length() <= 0.25
                {
                    stats.hp = (stats.hp + 18.0).min(stats.max_hp);
                    healed_any = true;
                }
            }
            if healed_any {
                pulsed_paladins.push(ppos);
            }
        }
        for ppos in pulsed_paladins {
            if self.bursts.len() < 128 {
                self.bursts.push(CombatBurst {
                    position: ppos,
                    color: [1.0, 0.90, 0.32],
                    max_radius: 0.14,
                    age: 0.0,
                    lifetime: 0.45,
                    sparks: 5,
                });
            }
            self.push_audio("unit_trained", 0, false);
        }
    }

    /// Idle Vanguard Harvesters near a damaged friendly building automatically
    /// repair it (+12 HP/s) so forward towers and HQs can be sustained in sieges.
    fn tick_worker_repair(&mut self) {
        let idle_workers: Vec<Vec3> = self
            .world
            .query::<(&Unit, &CombatStats, &DefinitionRef)>()
            .iter()
            .filter(|(id, (_, s, d))| {
                s.alliance == PLAYER_ALLIANCE
                    && s.hp > 0.0
                    && d.0 == "vanguard_worker"
                    && self.world.get::<&Path>(*id).is_err()
                    && self.world.get::<&FlowTarget>(*id).is_err()
                    && self
                        .world
                        .get::<&Gatherer>(*id)
                        .map(|g| g.target_mine.is_none())
                        .unwrap_or(true)
            })
            .map(|(_, (u, _, _))| u.position)
            .collect();
        if idle_workers.is_empty() {
            return;
        }

        let mut repaired_positions = Vec::new();
        for wpos in idle_workers {
            let mut target: Option<(hecs::Entity, Vec3, f32)> = None;
            for (bid, (u, stats, _)) in self
                .world
                .query::<(&Unit, &CombatStats, &crate::economy::Building)>()
                .iter()
            {
                if stats.alliance == PLAYER_ALLIANCE && stats.hp > 0.0 && stats.hp < stats.max_hp {
                    let d = (u.position - wpos).length();
                    if d <= 0.22 && target.map(|(_, _, bd)| d < bd).unwrap_or(true) {
                        target = Some((bid, u.position, d));
                    }
                }
            }
            if let Some((bid, bpos, _)) = target
                && let Ok(mut stats) = self.world.get::<&mut CombatStats>(bid)
            {
                stats.hp = (stats.hp + 6.0).min(stats.max_hp);
                repaired_positions.push(bpos);
            }
        }
        for bpos in repaired_positions {
            if self.bursts.len() < 128 {
                self.bursts.push(CombatBurst {
                    position: bpos,
                    color: [0.30, 0.96, 0.85],
                    max_radius: 0.045,
                    age: 0.0,
                    lifetime: 0.24,
                    sparks: 0,
                });
            }
        }
    }

    /// Autonomous Skirmish AI director: escalates hostile raiding waves from
    /// living enemy strongholds in non-mission Skirmish matches.
    fn tick_skirmish_ai(&mut self) {
        // Fire every 22 seconds (1320 ticks) once the match is underway.
        if self.tick_count == 0 || !self.tick_count.is_multiple_of(1320) {
            return;
        }
        let hostile_count = self
            .world
            .query::<&CombatStats>()
            .iter()
            .filter(|(_, s)| (s.alliance == 1 || s.alliance == 2) && s.hp > 0.0)
            .count();
        if hostile_count == 0 || hostile_count >= 28 {
            return;
        }

        // Anchor spawns at a living enemy structure or the northeast flank.
        let anchor = self
            .world
            .query::<(&Unit, &CombatStats, &crate::economy::Building)>()
            .iter()
            .find(|(_, (_, s, _))| (s.alliance == 1 || s.alliance == 2) && s.hp > 0.0)
            .map(|(_, (u, s, _))| (u.position, s.alliance))
            .unwrap_or((Vec3::new(0.72, 0.72, 0.0), 1));

        let wave_num = (self.tick_count / 1320) as usize;
        let squad: &[&'static str] = match (anchor.1, wave_num) {
            (2, 1) => &[
                "obsidian_sentinel",
                "obsidian_sentinel",
                "obsidian_sentinel",
            ],
            (2, 2) => &["obsidian_sentinel", "obsidian_sentinel", "obsidian_warden"],
            (2, _) => &["obsidian_sentinel", "obsidian_warden", "obsidian_colossus"],
            (_, 1) => &[
                "swarm_spawnling",
                "swarm_spawnling",
                "swarm_spawnling",
                "swarm_mite",
            ],
            (_, 2) => &[
                "swarm_spawnling",
                "swarm_spawnling",
                "swarm_broodling",
                "swarm_broodling",
            ],
            (_, _) => &[
                "swarm_spawnling",
                "swarm_broodling",
                "swarm_ravager",
                "swarm_ravager",
            ],
        };

        for (i, &def_id) in squad.iter().enumerate() {
            let angle = (i as f32 / squad.len() as f32) * std::f32::consts::TAU;
            let sx = (anchor.0.x + angle.cos() * 0.09).clamp(-0.95, 0.95);
            let sy = (anchor.0.y + angle.sin() * 0.09).clamp(-0.95, 0.95);
            let entity = self.spawn_definition(def_id, sx, sy, None);
            let _ = self.world.insert_one(entity, WaveRaider);
        }
        self.record_alert(anchor.0);
        self.push_audio("radio_message", 0, false);
    }

    /// Queue a transient ground confirmation ping (capped to keep VFX bounded).
    pub fn push_order_ping(&mut self, position: Vec3, color: [f32; 3]) {
        if self.order_pings.len() < 32 {
            self.order_pings.push(OrderPing {
                position,
                color,
                age: 0.0,
                lifetime: 0.48,
            });
        }
    }

    /// Queue a transient audio event for Flutter's procedural audio layer.
    /// Throttles repeated identical weapon fire events in the same frame so
    /// large battles sound punchy rather than clipping.
    pub fn push_audio(&mut self, kind: &'static str, alliance: u8, heavy: bool) {
        self.push_audio_voiced(kind, alliance, heavy, "", "");
    }

    /// Like [Self::push_audio] but tags the cue with the acknowledging unit's
    /// faction voice and definition id, so the client can pick a per-faction
    /// variant and a text bark.
    pub fn push_audio_voiced(
        &mut self,
        kind: &'static str,
        alliance: u8,
        heavy: bool,
        voice: &'static str,
        unit: &'static str,
    ) {
        if self.audio_events.len() >= 32 {
            return;
        }
        if kind == "weapon_fire" {
            let same_fire = self
                .audio_events
                .iter()
                .filter(|e| e.kind == "weapon_fire" && e.alliance == alliance)
                .count();
            if same_fire >= 2 {
                return;
            }
        }
        self.audio_events.push(AudioEvent {
            kind,
            alliance,
            heavy,
            voice,
            unit,
        });
    }

    /// Emit an order acknowledgement voiced by the leading unit of `ids`
    /// (lowest entity id, preferring mobile units so a structure in a mixed
    /// selection never speaks for it).
    fn push_order_audio<I: IntoIterator<Item = hecs::Entity>>(
        &mut self,
        kind: &'static str,
        ids: I,
    ) {
        let ids: Vec<hecs::Entity> = ids.into_iter().collect();
        let lead = ids
            .iter()
            .copied()
            .filter(|id| self.is_mobile(*id))
            .min_by_key(|id| id.to_bits())
            .or_else(|| ids.iter().copied().min_by_key(|id| id.to_bits()));
        let unit = lead
            .and_then(|id| self.world.get::<&DefinitionRef>(id).ok().map(|d| d.0))
            .unwrap_or("");
        self.push_audio_voiced(kind, 0, false, voice_for_def(unit), unit);
    }

    /// Drain queued audio events as a JSON array for the Flutter audio synthesizer.
    pub fn drain_audio_events_json(&mut self) -> String {
        if self.audio_events.is_empty() {
            return "[]".to_string();
        }
        let drained = std::mem::take(&mut self.audio_events);
        serde_json::to_string(&drained).unwrap_or_else(|_| "[]".to_string())
    }

    pub fn despawn_selected(&mut self) {
        let mut to_despawn = Vec::new();
        for (id, _) in self.world.query::<&Selected>().iter() {
            to_despawn.push(id);
        }
        for id in to_despawn {
            let _ = self.world.despawn(id);
        }
    }

    pub fn set_unit_properties(&mut self, id_bits: u64, speed: f32, r: f32, g: f32, b: f32) {
        if let Some(entity) = hecs::Entity::from_bits(id_bits)
            && let Ok(mut unit) = self.world.get::<&mut Unit>(entity)
        {
            unit.speed = speed;
            unit.color = [r, g, b];
        }
    }

    pub fn paint_obstacle(&mut self, x: f32, y: f32, is_obstacle: bool) {
        let grid_pos = self.world_to_grid(Vec3::new(x, y, 0.0));
        let gx = grid_pos.0;
        let gy = grid_pos.1;
        if gx >= 0 && gx < MAP_SIZE as i32 && gy >= 0 && gy < MAP_SIZE as i32 {
            self.map.grid[gx as usize][gy as usize] = !is_obstacle;
        }
    }

    pub fn paint_elevation(&mut self, x: f32, y: f32, radius: f32, amount: f32) {
        let grid_pos = self.world_to_grid(Vec3::new(x, y, 0.0));
        let gx = grid_pos.0;
        let gy = grid_pos.1;

        // The world spans 2 units, so a cell is `2.0 / MAP_SIZE`. This was
        // `radius * MAP_SIZE`, missing the halving -- every elevation and water
        // brush painted a circle twice the radius it was asked for, at any grid
        // size. At 20x20 that was merely wrong; at 64x64 it made a 0.16-radius
        // pool ten cells across instead of five, and because water is impassable
        // it walled off enough of the map to strand units mid-escort.
        let r_cells = (radius / (2.0 / MAP_SIZE as f32)).round() as i32;

        for dx in -r_cells..=r_cells {
            for dy in -r_cells..=r_cells {
                let nx = gx + dx;
                let ny = gy + dy;
                if nx >= 0 && nx < MAP_SIZE as i32 && ny >= 0 && ny < MAP_SIZE as i32 {
                    let dist = ((dx * dx + dy * dy) as f32).sqrt();
                    let max_dist = r_cells as f32;
                    let factor = if max_dist > 0.0 {
                        (1.0 - (dist / max_dist)).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    self.map.elevation[nx as usize][ny as usize] += amount * factor;
                    self.map.elevation[nx as usize][ny as usize] =
                        self.map.elevation[nx as usize][ny as usize].clamp(-2.0, 2.0);
                }
            }
        }
    }

    /// Paints (or clears) surface water, sinking the bed so the result reads as a
    /// basin rather than as water sitting on top of a ridge.
    ///
    /// The bed is pushed below zero because the waterline is what the biome
    /// shading reads for a shore, and a pool painted onto high ground would
    /// otherwise have a shoreline at the wrong height.
    pub fn paint_water(&mut self, x: f32, y: f32, radius: f32, is_water: bool) {
        let (gx, gy) = self.world_to_grid(Vec3::new(x, y, 0.0));
        // See `paint_elevation`: the world spans 2 units, so cells per world unit
        // is MAP_SIZE / 2, not MAP_SIZE.
        let r_cells = (radius / (2.0 / MAP_SIZE as f32)).round() as i32;
        let max_dist = r_cells as f32;

        for dy in -r_cells..=r_cells {
            for dx in -r_cells..=r_cells {
                let nx = gx + dx;
                let ny = gy + dy;
                if nx < 0 || ny < 0 || nx >= MAP_SIZE as i32 || ny >= MAP_SIZE as i32 {
                    continue;
                }
                let factor = if max_dist > 0.0 {
                    (1.0 - ((dx * dx + dy * dy) as f32).sqrt() / max_dist).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                if factor <= 0.0 {
                    continue;
                }
                let (ux, uy) = (nx as usize, ny as usize);
                self.map.water[ux][uy] = is_water;
                if is_water {
                    // Carve a shallow basin. Scaled by how central the brush is, so
                    // the edge of the brush feathers to the shoreline instead of
                    // ending in a cliff.
                    self.map.elevation[ux][uy] -= 0.35 * factor;
                    self.map.elevation[ux][uy] = self.map.elevation[ux][uy].clamp(-2.0, 2.0);
                }
            }
        }

        if is_water {
            // Water invalidates every cached route exactly as an obstacle does.
            self.invalidate_flow_fields();
        }
    }

    pub fn get_elevation_at(&self, x: f32, y: f32) -> f32 {
        let grid_pos = self.world_to_grid(Vec3::new(x, y, 0.0));
        let gx = grid_pos.0 as usize;
        let gy = grid_pos.1 as usize;
        if gx < MAP_SIZE && gy < MAP_SIZE {
            self.map.elevation[gx][gy]
        } else {
            0.0
        }
    }

    /// Serializes walkability and elevation in canonical row-major order.
    pub fn save_map(&self) -> String {
        let mut s = String::with_capacity(MAP_SIZE * MAP_SIZE * 2 + 128);
        s.push_str(MAP_FORMAT_HEADER);
        s.push('\n');
        for y in 0..MAP_SIZE {
            for x in 0..MAP_SIZE {
                s.push(if self.map.grid[x][y] { '1' } else { '0' });
            }
        }
        s.push('\n');
        let mut elevs = Vec::with_capacity(MAP_SIZE * MAP_SIZE);
        for y in 0..MAP_SIZE {
            for x in 0..MAP_SIZE {
                elevs.push(format!("{:.3}", self.map.elevation[x][y]));
            }
        }
        s.push_str(&elevs.join(","));
        s.push('\n');
        // Water last, so the format grew by appending rather than by inserting.
        // Any reader that already handles v1 reads the first three lines and
        // ignores the rest, which is the property worth paying for.
        for y in 0..MAP_SIZE {
            for x in 0..MAP_SIZE {
                s.push(if self.map.water[x][y] { '1' } else { '0' });
            }
        }
        // Trailing newline so the file is a well-formed text file and git stops
        // reporting "no newline at end of file" on every map edit. The
        // migration command normalises to exactly this shape, which is what
        // makes migrating an already-current map a no-op.
        s.push('\n');
        s
    }

    /// Parses a `.rtsmap` payload.
    ///
    /// Accepts the current header and the one before it. `RTSMAP2` only appended
    /// the water mask, so a `RTSMAP1` payload is fully representable and loads as
    /// a map with no surface water -- there is nothing to guess at. Anything older
    /// or unlabelled is rejected outright, so callers never operate on a
    /// half-understood map; `rts migrate` is the path for those.
    pub fn load_map(&mut self, data: &str) -> bool {
        let mut lines: Vec<&str> = data.lines().collect();
        while lines.last().is_some_and(|l| l.trim().is_empty()) {
            lines.pop();
        }

        let header = lines.first().copied().unwrap_or("").trim();
        let water_part: Option<&str> = match header {
            MAP_FORMAT_HEADER => {
                if lines.len() != 4 {
                    log::error!(
                        "load_map: {} expects 4 lines (header, grid, elevation, water), got {}",
                        MAP_FORMAT_HEADER,
                        lines.len()
                    );
                    return false;
                }
                lines.get(3).copied()
            }
            MAP_FORMAT_HEADER_V1 => {
                if lines.len() != 3 {
                    log::error!(
                        "load_map: {} expects 3 lines (header, grid, elevation), got {}",
                        MAP_FORMAT_HEADER_V1,
                        lines.len()
                    );
                    return false;
                }
                None
            }
            other => {
                log::error!(
                    "load_map: bad header {:?}, expected {:?} or {:?}",
                    other,
                    MAP_FORMAT_HEADER,
                    MAP_FORMAT_HEADER_V1
                );
                return false;
            }
        };

        let grid_part = lines[1];
        let elev_part = lines[2];
        if grid_part.len() != MAP_SIZE * MAP_SIZE {
            log::error!(
                "load_map: grid must be {} cells, got {}",
                MAP_SIZE * MAP_SIZE,
                grid_part.len()
            );
            return false;
        }

        let chars: Vec<char> = grid_part.chars().collect();
        for y in 0..MAP_SIZE {
            for x in 0..MAP_SIZE {
                self.map.grid[x][y] = chars[y * MAP_SIZE + x] == '1';
            }
        }

        let elev_vals: Vec<&str> = elev_part.split(',').collect();
        if elev_vals.len() != MAP_SIZE * MAP_SIZE {
            log::error!(
                "load_map: elevation must have {} values, got {}",
                MAP_SIZE * MAP_SIZE,
                elev_vals.len()
            );
            return false;
        }
        for y in 0..MAP_SIZE {
            for x in 0..MAP_SIZE {
                let idx = y * MAP_SIZE + x;
                match elev_vals[idx].trim().parse::<f32>() {
                    Ok(v) => self.map.elevation[x][y] = v,
                    Err(_) => {
                        log::error!(
                            "load_map: elevation[{}] is not a number: {:?}",
                            idx,
                            elev_vals[idx]
                        );
                        return false;
                    }
                }
            }
        }

        // Water is cleared before it is set, so loading a `RTSMAP1` map over one
        // that had water leaves none behind. Parsing straight into the field
        // without clearing would let an old file inherit a previous map's water.
        self.map.water = [[false; MAP_SIZE]; MAP_SIZE];
        if let Some(part) = water_part {
            if part.len() != MAP_SIZE * MAP_SIZE {
                log::error!(
                    "load_map: water must be {} cells, got {}",
                    MAP_SIZE * MAP_SIZE,
                    part.len()
                );
                return false;
            }
            let water_chars: Vec<char> = part.chars().collect();
            for y in 0..MAP_SIZE {
                for x in 0..MAP_SIZE {
                    let c = water_chars[y * MAP_SIZE + x];
                    if c != '0' && c != '1' {
                        log::error!(
                            "load_map: water cell ({x},{y}) is {:?}, expected '0' or '1'",
                            c
                        );
                        return false;
                    }
                    self.map.water[x][y] = c == '1';
                }
            }
        }
        true
    }

    pub fn save_snapshot(&self) -> Vec<u8> {
        #[derive(serde::Serialize)]
        struct UnitSnapshot {
            position: [f32; 3],
            color: [f32; 3],
            speed: f32,
            is_selected: bool,
            combat_stats: Option<CombatStatsSnapshot>,
            resource_node: Option<ResourceNodeSnapshot>,
            gatherer: Option<GathererSnapshot>,
        }

        #[derive(serde::Serialize)]
        struct CombatStatsSnapshot {
            hp: f32,
            max_hp: f32,
            armor: f32,
            damage: f32,
            attack_range: f32,
            attack_cooldown: f32,
            attack_interval: f32,
            alliance: u8,
        }

        #[derive(serde::Serialize)]
        struct ResourceNodeSnapshot {
            resource_type: u8,
            amount_remaining: u32,
            gold_remaining: u32,
        }

        #[derive(serde::Serialize)]
        struct GathererSnapshot {
            harvest_cooldown: f32,
        }

        // Flat: serde's array traits stop at 32 elements, so a 64x64 grid cannot
        // be a nested array. This changes the snapshot wire format -- a snapshot
        // from an older build will not restore. Accepted: a snapshot is session
        // state, not authored content, and there is deliberately no migration.
        #[derive(serde::Serialize)]
        struct GameSnapshot {
            grid: Vec<bool>,
            elevation: Vec<f32>,
            water: Vec<bool>,
            camera_pos: [f32; 3],
            tick_count: u64,
            player_gold: u32,
            player_aether: u32,
            units: Vec<UnitSnapshot>,
        }

        let mut units = Vec::new();
        for (id, unit) in self.world.query::<&Unit>().iter() {
            let is_selected = self.world.get::<&Selected>(id).is_ok();
            let combat_stats =
                self.world
                    .get::<&CombatStats>(id)
                    .ok()
                    .map(|cs| CombatStatsSnapshot {
                        hp: cs.hp,
                        max_hp: cs.max_hp,
                        armor: cs.armor,
                        damage: cs.damage,
                        attack_range: cs.attack_range,
                        attack_cooldown: cs.attack_cooldown,
                        attack_interval: cs.attack_interval,
                        alliance: cs.alliance,
                    });
            let resource_node =
                self.world
                    .get::<&ResourceNode>(id)
                    .ok()
                    .map(|rn| ResourceNodeSnapshot {
                        resource_type: rn.resource_type as u8,
                        amount_remaining: rn.amount_remaining,
                        gold_remaining: rn.gold_remaining,
                    });
            let gatherer = self
                .world
                .get::<&Gatherer>(id)
                .ok()
                .map(|g| GathererSnapshot {
                    harvest_cooldown: g.harvest_cooldown,
                });

            units.push(UnitSnapshot {
                position: [unit.position.x, unit.position.y, unit.position.z],
                color: unit.color,
                speed: unit.speed,
                is_selected,
                combat_stats,
                resource_node,
                gatherer,
            });
        }

        let snapshot = GameSnapshot {
            grid: self.map.grid.iter().flatten().copied().collect(),
            elevation: self.map.elevation.iter().flatten().copied().collect(),
            water: self.map.water.iter().flatten().copied().collect(),
            camera_pos: [self.camera_pos.x, self.camera_pos.y, self.camera_pos.z],
            tick_count: self.tick_count,
            player_gold: self.player_gold,
            player_aether: self.player_aether,
            units,
        };

        // Same failure mode as `save_scene`: an empty byte slice is not a
        // valid snapshot, so it must not be mistaken for one.
        match bincode::serialize(&snapshot) {
            Ok(bytes) => bytes,
            Err(e) => {
                diagnostics::error("io", format!("save_snapshot: serialisation failed: {e}"));
                Vec::new()
            }
        }
    }

    pub fn restore_snapshot(&mut self, data: &[u8]) -> bool {
        #[derive(serde::Deserialize)]
        struct UnitSnapshot {
            position: [f32; 3],
            color: [f32; 3],
            speed: f32,
            is_selected: bool,
            combat_stats: Option<CombatStatsSnapshot>,
            resource_node: Option<ResourceNodeSnapshot>,
            gatherer: Option<GathererSnapshot>,
        }

        #[derive(serde::Deserialize)]
        struct CombatStatsSnapshot {
            hp: f32,
            max_hp: f32,
            #[serde(default)]
            armor: f32,
            damage: f32,
            attack_range: f32,
            attack_cooldown: f32,
            #[serde(default)]
            attack_interval: f32,
            alliance: u8,
        }

        #[derive(serde::Deserialize)]
        struct ResourceNodeSnapshot {
            resource_type: u8,
            amount_remaining: u32,
            gold_remaining: u32,
        }

        #[derive(serde::Deserialize)]
        struct GathererSnapshot {
            harvest_cooldown: f32,
        }

        #[derive(serde::Deserialize)]
        // Flat, to match the writer.
        struct GameSnapshot {
            grid: Vec<bool>,
            elevation: Vec<f32>,
            #[serde(default)]
            water: Vec<bool>,
            camera_pos: [f32; 3],
            tick_count: u64,
            player_gold: u32,
            #[serde(default)]
            player_aether: u32,
            units: Vec<UnitSnapshot>,
        }

        let snapshot: GameSnapshot = match bincode::deserialize(data) {
            Ok(s) => s,
            Err(_) => return false,
        };

        self.clear_units();
        // Checked before applying: a short slice would leave part of the map
        // stale, and a mismatched snapshot is better refused than half-applied.
        let cells = MAP_SIZE * MAP_SIZE;
        if snapshot.grid.len() != cells || snapshot.elevation.len() != cells {
            diagnostics::error(
                "io",
                format!(
                    "restore_snapshot: the map is {cells} cells but the snapshot carries \
                     {} grid and {} elevation values",
                    snapshot.grid.len(),
                    snapshot.elevation.len(),
                ),
            );
            return false;
        }
        for y in 0..MAP_SIZE {
            for x in 0..MAP_SIZE {
                self.map.grid[x][y] = snapshot.grid[y * MAP_SIZE + x];
                self.map.elevation[x][y] = snapshot.elevation[y * MAP_SIZE + x];
            }
        }
        // Cleared before parsing, so a map with no water cannot inherit any.
        self.map.water = [[false; MAP_SIZE]; MAP_SIZE];
        if snapshot.water.len() == cells {
            for y in 0..MAP_SIZE {
                for x in 0..MAP_SIZE {
                    self.map.water[x][y] = snapshot.water[y * MAP_SIZE + x];
                }
            }
        }
        self.camera_pos = Vec3::new(
            snapshot.camera_pos[0],
            snapshot.camera_pos[1],
            snapshot.camera_pos[2],
        );
        self.tick_count = snapshot.tick_count;
        self.player_gold = snapshot.player_gold;
        self.player_aether = snapshot.player_aether;

        for u in snapshot.units {
            let default_facing = match u.combat_stats.as_ref().map(|c| c.alliance) {
                Some(1 | 2) if u.speed > 0.0 => std::f32::consts::PI,
                _ => 0.0,
            };
            let entity = self.world.spawn((Unit {
                position: Vec3::new(u.position[0], u.position[1], u.position[2]),
                color: u.color,
                speed: u.speed,
                facing: default_facing,
            },));

            if u.is_selected {
                let _ = self.world.insert_one(entity, Selected);
            }

            if let Some(cs) = u.combat_stats {
                let _ = self.world.insert_one(
                    entity,
                    CombatStats {
                        hp: cs.hp,
                        max_hp: cs.max_hp,
                        armor: cs.armor,
                        damage: cs.damage,
                        attack_range: cs.attack_range,
                        attack_cooldown: cs.attack_cooldown,
                        attack_interval: if cs.attack_interval > 0.0 {
                            cs.attack_interval
                        } else {
                            1.0
                        },
                        alliance: cs.alliance,
                    },
                );
            }

            if let Some(rn) = u.resource_node {
                let rtype = if rn.resource_type == 1 {
                    ResourceType::Aether
                } else {
                    ResourceType::Gold
                };
                let _ = self.world.insert_one(
                    entity,
                    ResourceNode {
                        resource_type: rtype,
                        amount_remaining: if rn.amount_remaining > 0 {
                            rn.amount_remaining
                        } else {
                            rn.gold_remaining
                        },
                        gold_remaining: rn.gold_remaining,
                    },
                );
            }

            if let Some(g) = u.gatherer {
                let _ = self.world.insert_one(
                    entity,
                    Gatherer {
                        target_mine: None,
                        harvest_cooldown: g.harvest_cooldown,
                    },
                );
            }
        }

        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Order the player-selected units to a resource node, exactly as a click
    /// does: `move_selected` sniffs the click for a node and turns the selection
    /// into gatherers.
    ///
    /// Workers no longer self-start, so every economy test has to say who is
    /// gathering. Going through `move_selected` rather than inserting a
    /// `Gatherer` directly is the point -- the order the player gives is the
    /// thing under test.
    fn order_workers_to_mine(game: &mut GameState, x: f32, y: f32) {
        let workers: Vec<_> = game
            .world
            .query::<(&Unit, &CombatStats)>()
            .iter()
            .filter(|(_, (_, s))| s.alliance == PLAYER_ALLIANCE)
            .map(|(id, _)| id)
            .collect();
        for id in workers {
            let _ = game.world.insert_one(id, crate::game::Selected);
        }
        game.move_selected(x, y);
    }

    #[test]
    fn test_save_and_restore_snapshot() {
        let mut game = GameState::new();
        game.spawn_unit(-0.5, -0.5, 0);
        game.spawn_unit(0.5, 0.5, 1);
        game.spawn_unit(0.0, 0.0, 2);
        game.player_gold = 1234;
        game.tick();

        let initial_checksum = game.compute_state_checksum();
        let initial_positions: Vec<Vec3> = game
            .world
            .query::<&Unit>()
            .iter()
            .map(|(_, u)| u.position)
            .collect();

        let snapshot = game.save_snapshot();
        assert!(!snapshot.is_empty());

        // Mutate game state significantly
        game.spawn_unit(0.8, 0.8, 0);
        game.player_gold = 9999;
        game.tick();
        game.paint_obstacle(0.0, 0.0, true);

        assert_ne!(game.compute_state_checksum(), initial_checksum);

        // Restore snapshot
        let restored = game.restore_snapshot(&snapshot);
        assert!(restored);

        assert_eq!(game.compute_state_checksum(), initial_checksum);

        let restored_positions: Vec<Vec3> = game
            .world
            .query::<&Unit>()
            .iter()
            .map(|(_, u)| u.position)
            .collect();
        assert_eq!(restored_positions, initial_positions);
    }

    #[test]
    fn test_flow_field_generation() {
        let map = Map::new();
        let target_grid = (0, 0);
        let target_world = Vec3::new(-0.95, -0.95, 0.0);
        let flow_field = FlowField::new(target_grid, target_world, &map);

        assert_eq!(flow_field.integration_field[0][0], 0);
        assert!(flow_field.integration_field[1][0] < u16::MAX);
        assert_ne!(flow_field.vector_field[1][0], Vec2::ZERO);
    }

    #[test]
    fn test_flow_field_unit_movement() {
        let mut game = GameState::new();
        game.spawn_unit(-0.8, -0.8, 0);

        let unit_id = game.world.query::<&Unit>().iter().next().unwrap().0;
        game.world.insert_one(unit_id, Selected).unwrap();

        game.move_selected(0.8, 0.8);

        let initial_pos = game.world.get::<&Unit>(unit_id).unwrap().position;
        for _ in 0..10 {
            game.tick();
        }
        let updated_pos = game.world.get::<&Unit>(unit_id).unwrap().position;

        assert!((updated_pos - initial_pos).length() > 0.0);
    }

    #[test]
    fn test_select_area_and_group_flow_field_movement() {
        let mut game = GameState::new();
        game.clear_units();
        game.spawn_unit(-0.5, -0.5, 0);
        game.spawn_unit(-0.4, -0.4, 0);
        game.spawn_unit(0.8, 0.8, 1);

        // Select all units in bounding box [-0.6..-0.3, -0.6..-0.3]
        game.select_area(-0.6, -0.6, -0.3, -0.3);

        let selected_count = game.world.query::<&Selected>().iter().count();
        assert_eq!(
            selected_count, 2,
            "Should have selected exactly 2 player units"
        );

        // Issue group movement order to target position (0.5, 0.5)
        game.move_selected(0.5, 0.5);

        let flow_target_count = game
            .world
            .query::<(&Selected, &FlowTarget)>()
            .iter()
            .count();
        assert_eq!(
            flow_target_count, 2,
            "Both selected units should receive FlowTarget component"
        );

        // Run simulation ticks
        for _ in 0..60 {
            game.tick();
        }

        // Verify units moved closer to target (0.5, 0.5)
        for (_, unit) in game.world.query::<&Unit>().iter() {
            if unit.color[0] < 0.5 {
                // Player unit
                assert!(
                    unit.position.x > -0.5,
                    "Selected unit should move towards target along flow field"
                );
            }
        }
    }

    #[test]
    fn test_lockstep_simulation_determinism() {
        let mut sim_a = GameState::new();
        let mut sim_b = GameState::new();
        sim_a.clear_units();
        sim_b.clear_units();

        // Populate identical initial states
        sim_a.spawn_unit(-0.6, -0.6, 0);
        sim_a.spawn_unit(0.6, 0.6, 1);
        sim_b.spawn_unit(-0.6, -0.6, 0);
        sim_b.spawn_unit(0.6, 0.6, 1);

        assert_eq!(
            sim_a.compute_state_checksum(),
            sim_b.compute_state_checksum(),
            "Initial states must produce identical checksums"
        );

        // Issue identical move commands
        sim_a.select_area(-0.7, -0.7, -0.5, -0.5);
        sim_a.move_selected(0.0, 0.0);

        sim_b.select_area(-0.7, -0.7, -0.5, -0.5);
        sim_b.move_selected(0.0, 0.0);

        // Step simulation for 120 fixed ticks (2 seconds)
        for _ in 0..120 {
            sim_a.tick();
            sim_b.tick();
            assert_eq!(
                sim_a.compute_state_checksum(),
                sim_b.compute_state_checksum(),
                "Simulation states diverged at tick {}",
                sim_a.tick_count
            );
        }
    }

    #[test]
    fn test_siege_of_iron_pass_scenario() {
        let mut game = GameState::new();

        // Simulating load_scenario("Siege of Iron Pass")
        game.clear_units();
        game.player_gold = 300;
        game.paint_elevation(0.0, 0.0, 0.4, 1.5);
        game.paint_obstacle(0.0, 0.0, false);

        // Player Commander (-0.8, -0.8), 3 Workers (-0.7, -0.7), 4 Infantry (-0.6, -0.7)
        game.spawn_unit(-0.8, -0.8, 0);
        for _ in 0..3 {
            game.spawn_unit(-0.7, -0.7, 0);
        }
        for _ in 0..4 {
            game.spawn_unit(-0.6, -0.7, 0);
        }

        // 2 Enemy Guard Towers (0.2, 0.2) & (0.4, 0.4) and 5 Enemy Garrison units (0.7, 0.7)
        game.spawn_unit(0.2, 0.2, 1);
        game.spawn_unit(0.4, 0.4, 1);
        for _ in 0..5 {
            game.spawn_unit(0.7, 0.7, 1);
        }

        // 2 Gold Mines (-0.7, 0.7) & (0.7, -0.7)
        game.spawn_unit(-0.7, 0.7, 2);
        game.spawn_unit(0.7, -0.7, 2);

        assert_eq!(game.player_gold, 300);
        assert_eq!(game.check_game_status(), GameStatus::Playing);

        // Remove all enemy units -> Victory
        let enemies: Vec<hecs::Entity> = game
            .world
            .query::<&CombatStats>()
            .iter()
            .filter(|(_, s)| s.alliance == 1)
            .map(|(e, _)| e)
            .collect();
        for e in enemies {
            game.world.despawn(e).unwrap();
        }
        assert_eq!(game.check_game_status(), GameStatus::Victory);

        // Remove all player units -> Defeat
        let players: Vec<hecs::Entity> = game
            .world
            .query::<&CombatStats>()
            .iter()
            .filter(|(_, s)| s.alliance == 0)
            .map(|(e, _)| e)
            .collect();
        for e in players {
            game.world.despawn(e).unwrap();
        }
        assert_eq!(game.check_game_status(), GameStatus::Defeat);
    }
    #[test]
    fn test_spawn_archetypes_and_stats() {
        let mut game = GameState::new();
        game.clear_units();

        let cmd = game.spawn_unit_archetype(Faction::Vanguard, UnitKind::Commander, 0.0, 0.0);
        let worker = game.spawn_unit_archetype(Faction::Vanguard, UnitKind::Worker, 0.1, 0.1);
        let swarm =
            game.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, 0.2, 0.2);
        let tower =
            game.spawn_unit_archetype(Faction::ObsidianOrder, UnitKind::ObsidianTower, 0.3, 0.3);

        let content = crate::content::content();
        let cmd_def = content.require("vanguard_commander");
        let cmd_stats = game.world.get::<&CombatStats>(cmd).unwrap();
        assert_eq!(cmd_stats.hp, cmd_def.hp);
        assert_eq!(cmd_stats.damage, cmd_def.damage);
        assert_eq!(cmd_stats.armor, cmd_def.armor);
        assert_eq!(cmd_stats.attack_interval, cmd_def.attack_cooldown);

        let worker_def = content.require("vanguard_worker");
        let worker_stats = game.world.get::<&CombatStats>(worker).unwrap();
        assert_eq!(worker_stats.hp, worker_def.hp);

        let swarm_def = content.require("swarm_spawnling");
        let swarm_stats = game.world.get::<&CombatStats>(swarm).unwrap();
        assert_eq!(swarm_stats.hp, swarm_def.hp);
        assert_eq!(swarm_stats.alliance, 1);

        let tower_def = content.require("obsidian_tower");
        let tower_stats = game.world.get::<&CombatStats>(tower).unwrap();
        assert_eq!(tower_stats.hp, tower_def.hp);
        assert_eq!(tower_stats.armor, tower_def.armor);
        assert_eq!(tower_stats.alliance, 2);
        let tower_unit = game.world.get::<&Unit>(tower).unwrap();
        assert_eq!(tower_unit.speed, 0.0, "Towers must be immobile");
    }

    #[test]
    fn test_enemy_aggro_pursuit() {
        let mut game = GameState::new();
        game.clear_units();

        // Spawn player unit at (0.0, 0.0)
        game.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, 0.0, 0.0);
        // Spawn Swarm enemy at (0.4, 0.0) - well within aggro radius of 0.75
        let swarm_id =
            game.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, 0.4, 0.0);

        let initial_dist =
            (game.world.get::<&Unit>(swarm_id).unwrap().position - Vec3::ZERO).length();
        assert!((initial_dist - 0.4).abs() < 0.01);

        // Step ticks so enemy aggro triggers and charges
        for _ in 0..15 {
            game.tick();
        }

        let current_pos = game.world.get::<&Unit>(swarm_id).unwrap().position;
        let current_dist = (current_pos - Vec3::ZERO).length();
        assert!(
            current_dist < initial_dist,
            "Swarm unit must aggressively pursue player unit"
        );
    }

    #[test]
    fn mined_gold_is_not_banked_until_it_reaches_a_refinery() {
        // This is the whole point of Slice 4. Previously a worker credited the
        // treasury the instant it touched a mine, so income was free and
        // undefendable. Now the load must be carried home.
        let mut game = GameState::new();
        game.clear_units();
        game.player_gold = 0;

        let mine = game.spawn_unit_archetype(Faction::Neutral, UnitKind::Mine, -0.55, -0.55);
        let _worker = game.spawn_unit_archetype(Faction::Vanguard, UnitKind::Worker, -0.50, -0.55);
        order_workers_to_mine(&mut game, -0.55, -0.55);

        for _ in 0..120 {
            game.tick();
        }

        let mined = game
            .world
            .get::<&ResourceNode>(mine)
            .map(|r| r.gold_remaining);
        assert!(
            mined.map(|g| g < 1000).unwrap_or(false),
            "the mine should have been worked"
        );
        assert_eq!(
            game.player_gold, 0,
            "gold must not appear in the treasury without a refinery to deliver to"
        );
    }

    #[test]
    fn a_full_delivery_loop_banks_gold_and_depletes_the_mine() {
        let mut game = GameState::new();
        game.clear_units();
        game.player_gold = 0;

        let mine = game.spawn_unit_archetype(Faction::Neutral, UnitKind::Mine, -0.55, -0.55);
        let _refinery =
            game.spawn_unit_archetype(Faction::Vanguard, UnitKind::Refinery, -0.10, -0.60);
        let _worker = game.spawn_unit_archetype(Faction::Vanguard, UnitKind::Worker, -0.50, -0.55);
        order_workers_to_mine(&mut game, -0.55, -0.55);

        for _ in 0..600 {
            game.tick();
        }

        assert!(
            game.player_gold >= 10,
            "a completed trip should bank a full load, got {}",
            game.player_gold
        );
        assert!(
            game.world
                .get::<&ResourceNode>(mine)
                .map(|r| r.gold_remaining)
                .unwrap_or(0)
                < 1000,
            "the mine should be depleted as the worker carries loads away"
        );
    }

    #[test]
    fn cargo_is_lost_when_the_refinery_is_destroyed_in_transit() {
        // Interrupting a trip must cost something, or raids on miners are free.
        // The refinery is pulled at the instant a load is in transit, rather
        // than after a fixed delay, because trip time depends on layout.
        let mut game = GameState::new();
        game.clear_units();
        game.player_gold = 0;

        game.spawn_unit_archetype(Faction::Neutral, UnitKind::Mine, -0.55, -0.55);
        let refinery =
            game.spawn_unit_archetype(Faction::Vanguard, UnitKind::Refinery, -0.10, -0.60);
        let worker = game.spawn_unit_archetype(Faction::Vanguard, UnitKind::Worker, -0.50, -0.55);
        order_workers_to_mine(&mut game, -0.55, -0.55);

        let mut interrupted = false;
        for _ in 0..600 {
            game.tick();
            let carried = game
                .world
                .get::<&crate::economy::Cargo>(worker)
                .map(|c| c.amount)
                .unwrap_or(0);
            if carried > 0 && game.player_gold == 0 {
                assert!(game.demolish_building(refinery));
                interrupted = true;
                break;
            }
        }
        assert!(interrupted, "worker never picked up a load worth stealing");

        for _ in 0..240 {
            game.tick();
        }
        assert_eq!(
            game.player_gold, 0,
            "a destroyed refinery must not bank the load it was holding"
        );
    }

    #[test]
    fn aether_requires_a_refinery_too() {
        let mut game = GameState::new();
        game.clear_units();
        game.player_aether = 0;

        let rift = game.spawn_unit_archetype(Faction::Neutral, UnitKind::AetherRift, -0.55, -0.55);
        let _refinery =
            game.spawn_unit_archetype(Faction::Vanguard, UnitKind::Refinery, -0.10, -0.60);
        let worker = game.spawn_unit_archetype(Faction::Vanguard, UnitKind::Worker, -0.50, -0.55);
        order_workers_to_mine(&mut game, -0.55, -0.55);
        assert!(
            game.assign_worker_to_node(worker, rift),
            "worker should accept a mine order"
        );

        for _ in 0..900 {
            game.tick();
        }

        assert!(
            game.player_aether >= 5,
            "worker should bank aether after delivering, got {}",
            game.player_aether
        );
        // A round trip on this layout is only a handful of ticks, so the rift
        // can be drained outright inside 900. Either outcome proves the worker
        // was harvesting it; what matters is that aether was *delivered*.
        let rift_left = game
            .world
            .get::<&ResourceNode>(rift)
            .ok()
            .map(|r| r.amount_remaining);
        assert!(
            matches!(rift_left, Some(n) if n < 500) || rift_left.is_none(),
            "the rift should have been worked, got {rift_left:?}"
        );
    }

    #[test]
    fn every_definition_survives_a_scene_save() {
        // `save_scene` queries (&Unit, &Archetype). If a definition spawns
        // without an Archetype it is silently dropped from the file, which is
        // data loss with no error. Spawn one of everything and insist the
        // count round-trips.
        let mut game = GameState::new();
        game.clear_units();

        let defs: Vec<&'static str> = crate::content::content()
            .all()
            .iter()
            .map(|d| crate::content::intern_id(&d.id))
            .collect();
        assert!(defs.len() >= 10, "content table looks unexpectedly small");

        for (i, id) in defs.iter().enumerate() {
            let x = -0.8 + (i % 5) as f32 * 0.05;
            let y = -0.8 + (i / 5) as f32 * 0.05;
            let extra = if crate::content::content().require(id).is_structure() {
                Some(crate::economy::Building::new(id))
            } else {
                None
            };
            game.spawn_definition(id, x, y, extra);
        }

        let spawned = game.world.query::<&Unit>().iter().count();
        let json = game.save_scene();

        let mut reloaded = GameState::new();
        reloaded.clear_units();
        reloaded.load_scene(&json);
        let after = reloaded.world.query::<&Unit>().iter().count();

        assert_eq!(
            after, spawned,
            "scene save dropped entities: {spawned} spawned, {after} restored"
        );
        assert_eq!(after, defs.len(), "every definition must round-trip");
    }

    #[test]
    fn test_scene_serialization_round_trip() {
        let mut game = GameState::new();
        game.clear_units();
        game.player_gold = 750;
        game.paint_elevation(0.3, 0.3, 0.4, 2.0);

        game.spawn_unit_archetype(Faction::Vanguard, UnitKind::Commander, -0.5, -0.5);
        game.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, 0.5, 0.5);

        let json = game.save_scene();
        assert!(!json.is_empty());
        assert!(json.contains("Vanguard"));
        assert!(json.contains("CrimsonSwarm"));

        // Mutate game
        game.clear_units();
        game.player_gold = 0;
        assert_eq!(game.world.query::<&Unit>().iter().count(), 0);

        // Load scene back
        let success = game.load_scene(&json);
        assert!(success);
        assert_eq!(game.player_gold, 750);
        assert_eq!(game.world.query::<&Unit>().iter().count(), 2);
    }

    #[test]
    fn test_campaign_missions_load_from_data() {
        // Replaces a test that asserted hardcoded gold and unit counts. Those
        // numbers live in `content/missions/*.json` now, so a test that pins
        // them would fail every time a designer tunes a mission -- which is the
        // point of the slice. What is asserted instead is the contract.
        let mut game = GameState::new();
        let catalogue = crate::missions::catalogue();
        assert!(catalogue.len() >= 3, "the campaign should have grown");

        for (index, mission) in catalogue.all().iter().enumerate() {
            assert!(
                game.load_campaign_mission(index),
                "mission {} ({}) failed to load",
                index,
                mission.id
            );
            assert_eq!(
                game.player_gold, mission.player.gold,
                "the mission declares its own economy"
            );
            assert!(
                game.mission.is_some(),
                "loading a mission must install its runtime"
            );
            assert_eq!(
                game.check_game_status(),
                GameStatus::Playing,
                "{} must not start already decided",
                mission.id
            );
            assert!(
                !game.objectives_complete(),
                "{} must not start already won",
                mission.id
            );
        }
    }

    #[test]
    fn test_an_unknown_mission_index_is_refused() {
        let mut game = GameState::new();
        assert!(
            !game.load_campaign_mission(99),
            "an out-of-range index must report failure rather than silently loading nothing"
        );
    }
}

#[cfg(test)]
mod authority_tests {
    use super::*;

    /// A player infantry, a player refinery, an Obsidian sentinel and a mine.
    fn scene() -> GameState {
        let mut g = GameState::new();
        g.clear_units();
        g.map.grid = [[true; MAP_SIZE]; MAP_SIZE];
        g.map.water = [[false; MAP_SIZE]; MAP_SIZE];
        g.map.occupied = [[false; MAP_SIZE]; MAP_SIZE];
        g.map.elevation = [[0.0; MAP_SIZE]; MAP_SIZE];
        g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.6, 0.0);
        g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Refinery, -0.4, 0.0);
        g.spawn_unit_archetype(Faction::ObsidianOrder, UnitKind::ObsidianSentinel, 0.6, 0.0);
        g.spawn_unit_archetype(Faction::Neutral, UnitKind::Mine, 0.4, 0.0);
        g
    }

    fn selected(g: &GameState) -> Vec<&'static str> {
        let mut out: Vec<&'static str> = g
            .world
            .query::<(&DefinitionRef, &Selected)>()
            .iter()
            .map(|(_, (d, _))| d.0)
            .collect();
        out.sort();
        out
    }

    #[test]
    fn a_box_select_takes_the_players_units_and_structures_and_nothing_else() {
        // The rule that started this: selection is what you own, because every
        // order runs through it. A drag that happened to cross an enemy used to
        // select it, and the next right-click sent it somewhere.
        let mut g = scene();
        g.select_area(-1.0, -0.5, 1.0, 0.5);
        assert_eq!(
            selected(&g),
            vec!["vanguard_infantry", "vanguard_refinery"],
            "structures are the player's and are selectable; the enemy and the \\
             mine in the same box are not"
        );
    }

    #[test]
    fn a_click_never_selects_an_enemy_or_a_resource_node() {
        let mut g = scene();
        g.select_at(0.6, 0.0);
        assert!(
            selected(&g).is_empty(),
            "clicking the sentinel selects nothing"
        );

        g.select_at(0.4, 0.0);
        assert!(
            selected(&g).is_empty(),
            "clicking a mine selects nothing; a node is not a unit you command"
        );
    }

    #[test]
    fn a_selected_structure_never_gains_a_gatherer_or_a_path() {
        // It cannot obey one: `speed: 0.0` means the `Path` is never completed
        // and never cleared, so the building carries dead order state for the
        // rest of the match with nothing on screen to explain it.
        let mut g = scene();
        g.select_area(-0.5, -0.5, -0.3, 0.5); // the refinery at -0.4, not the infantry at -0.6
        assert_eq!(selected(&g), vec!["vanguard_refinery"]);

        g.move_selected(0.4, 0.0); // right-click the mine

        let refinery: Vec<_> = g
            .world
            .query::<(&DefinitionRef, &Unit)>()
            .iter()
            .filter(|(_, (d, _))| d.0 == "vanguard_refinery")
            .map(|(id, _)| id)
            .collect();
        assert_eq!(refinery.len(), 1, "the fixture should have one refinery");
        let id = refinery[0];
        assert!(
            g.world.get::<&Gatherer>(id).is_err(),
            "a refinery must not become a gatherer: it has no cargo and cannot move"
        );
        assert!(
            g.world.get::<&Path>(id).is_err(),
            "a refinery must not be given a path it can never complete"
        );
        assert!(g.world.get::<&FlowTarget>(id).is_err(), "nor a flow field");
    }

    #[test]
    fn right_clicking_a_hostile_attacks_it_and_right_clicking_ground_moves() {
        let mut g = scene();
        let infantry: Vec<_> = g
            .world
            .query::<(&DefinitionRef, &Unit)>()
            .iter()
            .filter(|(_, (d, _))| d.0 == "vanguard_infantry")
            .map(|(id, _)| id)
            .collect();
        for id in &infantry {
            let _ = g.world.insert_one(*id, Selected);
        }

        let ordered = g.order_attack_target(0.6, 0.0);
        assert_eq!(ordered, 1, "the infantry was ordered onto the sentinel");
        let id = infantry[0];
        assert!(
            g.world.get::<&FlowTarget>(id).is_ok(),
            "an attack order is a flow field to the target"
        );

        // Ground is still a move, so one button does both.
        g.order_attack_target(0.0, -0.5);
        let moved = g
            .world
            .get::<&FlowTarget>(id)
            .map(|f| f.0.target_world.y)
            .unwrap_or(99.0);
        assert!(
            (moved + 0.5).abs() < 0.01,
            "a right-click on ground should move there, target y was {moved}"
        );
    }
}

#[cfg(test)]
mod order_tests {
    use super::*;

    fn scene() -> GameState {
        let mut g = GameState::new();
        g.clear_units();
        g.map.grid = [[true; MAP_SIZE]; MAP_SIZE];
        g.map.water = [[false; MAP_SIZE]; MAP_SIZE];
        g.map.occupied = [[false; MAP_SIZE]; MAP_SIZE];
        g.map.elevation = [[0.0; MAP_SIZE]; MAP_SIZE];
        g
    }

    fn infantry(g: &mut GameState, n: usize) -> Vec<hecs::Entity> {
        (0..n)
            .map(|i| {
                g.spawn_unit_archetype(
                    Faction::Vanguard,
                    UnitKind::Infantry,
                    -0.5 + i as f32 * 0.05,
                    0.0,
                )
            })
            .collect()
    }

    fn stances(g: &GameState) -> Vec<Stance> {
        let mut v: Vec<Stance> = g
            .world
            .query::<&UnitStance>()
            .iter()
            .map(|(_, s)| s.0)
            .collect();
        v.sort_by_key(|s| format!("{s:?}"));
        v
    }

    #[test]
    fn hold_applies_to_everything_selected_and_reports_how_many() {
        let mut g = scene();
        let units = infantry(&mut g, 4);
        for id in &units {
            let _ = g.world.insert_one(*id, Selected);
        }
        assert_eq!(g.order_hold(), 4);
        assert!(stances(&g).iter().all(|s| *s == Stance::Holding));
    }

    #[test]
    fn hold_with_an_empty_selection_is_a_no_op() {
        // The contract that was worth pinning. A player can empty the selection
        // and press the hotkey a moment later, and "nothing selected" has to mean
        // nothing happened -- not "act on whatever is still lying around".
        let mut g = scene();
        let _units = infantry(&mut g, 3);

        assert_eq!(g.order_hold(), 0);
        assert!(
            stances(&g).is_empty(),
            "an empty selection must not gain stances, got {:?}",
            stances(&g)
        );
    }

    #[test]
    fn hold_cancels_movement_and_gathering_but_leaves_the_unit_alone() {
        let mut g = scene();
        let units = infantry(&mut g, 2);
        let id = units[0];
        let _ = g.world.insert_one(id, Selected);
        let _ = g.world.insert_one(
            id,
            FlowTarget(FlowField::new((10, 10), Vec3::new(0.5, 0.5, 0.0), &g.map)),
        );
        let _ = g.world.insert_one(
            id,
            Gatherer {
                target_mine: None,
                harvest_cooldown: 0.0,
            },
        );

        assert_eq!(g.order_hold(), 1);
        assert!(
            g.world.get::<&FlowTarget>(id).is_err(),
            "holding means not walking to a flow target"
        );
        assert!(
            g.world.get::<&Gatherer>(id).is_err(),
            "and not walking to a mine"
        );
        assert!(
            g.world.get::<&Unit>(id).is_ok(),
            "hold is an order, not a despawn"
        );
    }
}
