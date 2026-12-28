use crate::diagnostics;
use glam::{Vec2, Vec3};
use hecs::World;
use pathfinding::prelude::astar;
use std::collections::VecDeque;

/// How far a unit that has not moved yet is turned toward the camera, in radians.
/// Side-on, a soldier hides their own face, chest and weapon.
const IDLE_TURN: f32 = 0.70;

/// Mirrored by MapGrid.size in the client.
pub const MAP_SIZE: usize = 96;
/// Shared by the renderer and movement. One map spans two world units.
pub const TERRAIN_Z_SCALE: f32 = 0.20;
pub fn layer_size(len: usize) -> Option<usize> {
    if len == 4096 {
        return Some(MAP_SIZE);
    }
    let n = len.isqrt();
    (n * n == len && (96..=512).contains(&n)).then_some(n)
}

/// Sample a legacy 64² layer at current cell centres without moving landmarks.
pub(crate) fn upgrade_grid<T: Copy>(values: &mut Vec<T>) {
    if values.len() == 64 * 64 {
        let old = std::mem::take(values);
        let source = |n: usize| (2 * n + 1) * 64 / (2 * MAP_SIZE);
        values.extend(
            (0..MAP_SIZE * MAP_SIZE).map(|i| old[source(i / MAP_SIZE) * 64 + source(i % MAP_SIZE)]),
        );
    }
}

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
    pub integration_field: std::sync::Arc<Vec<Vec<u16>>>,
    pub vector_field: std::sync::Arc<Vec<Vec<Vec2>>>,
}

impl FlowField {
    pub fn new(target_grid: (usize, usize), target_world: Vec3, map: &Map) -> Self {
        let mut integration_field = vec![vec![u16::MAX; map.size()]; map.size()];
        let mut vector_field = vec![vec![Vec2::ZERO; map.size()]; map.size()];

        let target_x = target_grid.0.clamp(0, map.size() - 1);
        let target_y = target_grid.1.clamp(0, map.size() - 1);

        let (target_x, target_y) = if map.is_walkable(target_x as i32, target_y as i32) {
            (target_x, target_y)
        } else {
            let (x, y) = (target_x as i32, target_y as i32);
            let near = (1i32..=40).find_map(|r| {
                (-r..=r)
                    .flat_map(|i| {
                        [
                            (x + i, y - r),
                            (x + i, y + r),
                            (x - r, y + i),
                            (x + r, y + i),
                        ]
                    })
                    .find(|&(a, b)| map.is_walkable(a, b))
            });
            let Some((a, b)) = near else {
                return Self {
                    target_grid,
                    target_world,
                    integration_field: integration_field.into(),
                    vector_field: vector_field.into(),
                };
            };
            (a as usize, b as usize)
        };
        let target_world = if (target_x, target_y) != target_grid {
            Vec3::new(
                (target_x as f32 + 0.5) * 2. / map.size() as f32 - 1.,
                (target_y as f32 + 0.5) * 2. / map.size() as f32 - 1.,
                0.,
            )
        } else {
            target_world
        };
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

                if nx >= 0 && nx < map.size() as i32 && ny >= 0 && ny < map.size() as i32 {
                    let unx = nx as usize;
                    let uny = ny as usize;

                    // Avoid checking terrain and cliff corners for routes that
                    // cannot improve the current distance.
                    let new_cost = current_dist.saturating_add(cost);
                    if new_cost < integration_field[unx][uny]
                        && map.can_step(cx as i32, cy as i32, nx, ny)
                    {
                        integration_field[unx][uny] = new_cost;
                        queue.push_back((unx, uny));
                    }
                }
            }
        }

        // 2. Vector Field Computation
        for x in 0..map.size() {
            for y in 0..map.size() {
                if !map.is_walkable(x as i32, y as i32) || integration_field[x][y] == u16::MAX {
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

                    if nx >= 0 && nx < map.size() as i32 && ny >= 0 && ny < map.size() as i32 {
                        let unx = nx as usize;
                        let uny = ny as usize;
                        let neighbor_val = integration_field[unx][uny];

                        if neighbor_val < min_val && map.can_step(x as i32, y as i32, nx, ny) {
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
            integration_field: integration_field.into(),
            vector_field: vector_field.into(),
        }
    }

    pub fn get_direction(&self, gx: usize, gy: usize) -> Vec2 {
        if gx < self.vector_field.len() && gy < self.vector_field.len() {
            self.vector_field[gx][gy]
        } else {
            Vec2::ZERO
        }
    }
}

pub struct Map {
    pub grid: Vec<Vec<bool>>, // true = walkable terrain
    pub elevation: Vec<Vec<f32>>,
    /// Cells claimed by structures. Kept apart from `grid` so demolishing a
    /// building restores the terrain that was underneath rather than guessing
    /// it, and so a structure is never mistaken for painted terrain.
    pub occupied: Vec<Vec<bool>>,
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
    pub water: Vec<Vec<bool>>,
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
        let mut grid = vec![vec![true; MAP_SIZE]; MAP_SIZE];
        let elevation = vec![vec![0.0; MAP_SIZE]; MAP_SIZE];
        // Simple obstacle in the middle. Iterating the rows directly rather
        // than by index: the index was only ever used to subscript `grid`.
        for row in grid.iter_mut().take(12).skip(8) {
            for cell in row.iter_mut().take(12).skip(8) {
                *cell = false;
            }
        }
        Self {
            occupied: vec![vec![false; MAP_SIZE]; MAP_SIZE],
            water: vec![vec![false; MAP_SIZE]; MAP_SIZE],
            theme: crate::terrain::MapTheme::Temperate,
            grid,
            elevation,
        }
    }

    pub fn size(&self) -> usize {
        self.grid.len()
    }
    pub(crate) fn max_step_rise(&self) -> f32 {
        1.35 * 2.0 / (self.size() as f32 * TERRAIN_Z_SCALE)
    }

    /// Ground units can climb hills but cannot scale a face steeper than
    /// 1.35 units of vertical rise per horizontal unit, in either direction.
    /// Measure the rendered grade so changing grid resolution preserves it.
    pub fn can_step(&self, x: i32, y: i32, nx: i32, ny: i32) -> bool {
        if !self.is_walkable(nx, ny)
            || x < 0
            || y < 0
            || x >= self.size() as i32
            || y >= self.size() as i32
        {
            return false;
        }
        let limit = self.max_step_rise();
        let from = self.elevation[x as usize][y as usize];
        let to = self.elevation[nx as usize][ny as usize];
        if x == nx || y == ny {
            return (from - to).abs() <= limit;
        }
        // Both sides must be clear. A diagonal between two equal-height
        // tiles must not jump across a ravine or cut a cliff corner.
        self.is_walkable(x, ny)
            && self.is_walkable(nx, y)
            && (from - to).abs() <= limit * std::f32::consts::SQRT_2
            && [
                self.elevation[x as usize][ny as usize],
                self.elevation[nx as usize][y as usize],
            ]
            .into_iter()
            .all(|side| (from - side).abs() <= limit && (side - to).abs() <= limit)
    }
    /// Whether a unit can walk straight from `a` to `b` without clipping a corner.
    pub fn clear_line(&self, a: Vec3, b: Vec3) -> bool {
        let half = self.size() as f32 * 0.5;
        let cell = |p: Vec3| {
            (
                ((p.x + 1.) * half).floor() as i32,
                ((p.y + 1.) * half).floor() as i32,
            )
        };
        let steps = ((b - a).length() * half * 4.).ceil().max(1.) as i32;
        let mut at = cell(a);
        (1..=steps).all(|i| {
            let next = cell(a.lerp(b, i as f32 / steps as f32));
            let ok = next == at || self.can_step(at.0, at.1, next.0, next.1);
            at = next;
            ok
        })
    }
    pub fn is_walkable(&self, x: i32, y: i32) -> bool {
        if x < 0 || x >= self.size() as i32 || y < 0 || y >= self.size() as i32 {
            return false;
        }
        let (gx, gy) = (x as usize, y as usize);
        self.grid[gx][gy] && !self.occupied[gx][gy] && !self.water[gx][gy]
    }

    /// True when the cell is water, ignoring structures and painted obstacles.
    pub fn is_water(&self, x: i32, y: i32) -> bool {
        x >= 0
            && x < self.size() as i32
            && y >= 0
            && y < self.size() as i32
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
    #[serde(default = "crate::missions::default_field_scale")]
    pub field_scale: f32,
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
    /// Following the field hospital until given a different order.
    Escorting,
    /// Idle.
    Idle,
}

impl Stance {
    pub fn as_str(self) -> &'static str {
        match self {
            Stance::Moving => "moving",
            Stance::Aggressive => "attacking",
            Stance::Holding => "holding",
            Stance::Escorting => "escorting",
            Stance::Idle => "idle",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct UnitStance(pub Stance);

/// An idle player unit that stepped off its post to join a nearby fight.
/// `goal` is the end of the route it chose for itself; any other route means
/// the player has since given it an order, which releases the post.
#[derive(Debug, Clone, Copy)]
struct Guarding {
    post: Vec3,
    goal: Vec3,
}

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

/// The overview is the widest zoom. Wide battlefields can still pan north
/// and south if their short axis clips the map at this scale.
pub const MIN_ZOOM: f32 = 1.0;

/// Enough that a single unit fills a useful share of the screen on a large map.
pub const MAX_ZOOM: f32 = 16.0;

/// Scales content `speed` values into world units/sec across the `[-1, 1]` map
/// so infantry cross the field in about ten simulation seconds.
const WORLD_MOVE_SCALE: f32 = 0.10;
/// How near a bend counts as rounding it, in world units at field scale 1.
const BEND_CLEARANCE: f32 = 0.06;

/// How far past its own weapon an idle unit will step to help, and how far
/// from its post it will let that take it, in multiples of its attack range.
const GUARD_ACQUIRE: f32 = 1.6;
const GUARD_LEASH: f32 = 2.0;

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

    /// Without a renderer the camera uses its canonical square bounds.
    pub fn clamped(&self) -> Camera {
        self.clamped_to_view(None, |_, _| MAP_HALF_EXTENT)
    }

    fn clamped_to_view(
        &self,
        aspect: Option<f32>,
        north_at: impl FnOnce(f32, f32) -> f32,
    ) -> Camera {
        let zoom = self.zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        let half = MAP_HALF_EXTENT / zoom;
        let (inset_x, inset_y) = match aspect {
            Some(aspect) => {
                let (x, y) = crate::renderer::view_half_extents(half, aspect);
                // Leave a fifth of each edge clear for the marker, its label
                // and the mouse scroll strip. Ground Y is foreshortened.
                (
                    0.6 * x,
                    0.6 * y / crate::coords::TILT_DEGREES.to_radians().cos(),
                )
            }
            None => (half, half),
        };
        let x = (MAP_HALF_EXTENT - inset_x).max(0.0);
        let x = self.pos.x.clamp(-x, x);
        let y = (MAP_HALF_EXTENT - inset_y).max(0.0);
        let north = if self.pos.y > y && aspect.is_some() {
            (north_at(x, inset_x) - inset_y).max(y)
        } else {
            y
        };
        Camera {
            pos: Vec3::new(x, self.pos.y.clamp(-y, north), 0.0),
            zoom,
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
        *self = self.zoomed(factor, focus).clamped();
    }

    fn zoomed(&self, factor: f32, focus: Vec3) -> Camera {
        let before = self.zoom;
        let after = (before * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        if (after - before).abs() < f32::EPSILON {
            return *self;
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

        Camera {
            pos: focus - f * h_after,
            zoom: after,
        }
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
    /// Camera-relative placement, calculated at the instant of the event.
    pub pan: f32,
    pub gain: f32,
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
    pub theater: crate::world::Theater,
    pub field_scale: f32,
    pub world: World,
    pub map: Map,
    /// Legacy single-value camera offset, kept in step with [Self::camera] by
    /// [Self::set_camera]. Kept because scene snapshots still serialise it.
    pub camera_pos: Vec3,
    /// The real camera: position *and* zoom.
    pub camera: Camera,
    viewport_aspect: Option<f32>,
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
    /// Visual links for the last repair pulse, keyed by live worker and recipient.
    pub repair_links: Vec<(hecs::Entity, hecs::Entity)>,
    /// Live explosion shockwaves & radial spark bursts for the renderer.
    pub bursts: Vec<CombatBurst>,
    /// Live ground order-confirmation rings for the renderer.
    pub order_pings: Vec<OrderPing>,
    /// Bounded audio event queue drained by Flutter once per frame.
    pub audio_events: Vec<AudioEvent>,
    /// Fog of War enabled flag (off by default in Editor; active in Game Mode).
    pub fog_of_war_enabled: bool,
    /// What each side wears. Cosmetic, so it survives loading a map and is left
    /// out of saves and state checksums.
    pub liveries: [crate::livery::Livery; crate::livery::SIDES],
    /// Per-cell player vision state: `0` = unexplored shroud, `1` = explored fog,
    /// `2` = active line of sight. Excluded from deterministic state checksums.
    pub visibility: Vec<Vec<u8>>,
    /// Autonomous Skirmish AI opponent (active in non-mission Skirmish matches).
    pub skirmish_ai_enabled: bool,
    /// Most recent battlefield alert position (under attack / incoming wave)
    /// for quick camera jump (`Space`).
    pub last_alert_pos: Option<Vec3>,
    last_alert_tick: u64,
    last_contact_tick: Option<u64>,
}

pub struct Unit {
    pub position: Vec3,
    pub color: [f32; 3],
    pub speed: f32,
    /// Visual yaw in radians (`0` = `+X` east, `PI` = `-X` west). Excluded from
    /// deterministic state checksums so facing stays purely cosmetic.
    pub facing: f32,
    /// Travel since spawn and last moving tick drive the visual gait only.
    pub stride_distance: f32,
    pub moved_at: u64,
    /// Visual displacement of the last step. Never saved or used by simulation.
    pub last_step: Vec3,
}

impl Unit {
    /// One position sample shared by the mesh and the browser HUD.
    pub fn display_position(&self, tick: u64, phase: f32) -> Vec3 {
        if phase < 1.0 && self.moved_at != 0 && self.moved_at == tick {
            self.position - self.last_step * (1.0 - phase)
        } else {
            self.position
        }
    }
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
/// A squad shares a destination. Allocate the map-sized field only if a
/// member actually encounters an obstacle. The straight segment and the
/// per-step collision test still use the map's normal grade and corner rules.
#[derive(Clone)]
pub struct FlowTarget(pub std::sync::Arc<FlowOrder>);

pub struct FlowOrder {
    pub target_grid: (usize, usize),
    pub target_world: Vec3,
    field: std::sync::OnceLock<FlowField>,
}

impl FlowTarget {
    pub(crate) fn new(grid: (usize, usize), goal: Vec3, map: &Map) -> Self {
        // Resolve a blocked destination to its perimeter before testing
        // arrival, as in the full planner.
        if !map.is_walkable(grid.0 as i32, grid.1 as i32) {
            return Self::from(FlowField::new(grid, goal, map));
        }
        Self(std::sync::Arc::new(FlowOrder {
            target_grid: grid,
            target_world: goal,
            field: Default::default(),
        }))
    }
}

impl From<FlowField> for FlowTarget {
    fn from(field: FlowField) -> Self {
        Self(std::sync::Arc::new(FlowOrder {
            target_grid: field.target_grid,
            target_world: field.target_world,
            field: field.into(),
        }))
    }
}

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
    pub(crate) fn has_player_headquarters(&self) -> bool {
        self.world
            .query::<(&Archetype, &CombatStats)>()
            .iter()
            .any(|(_, (a, s))| {
                a.kind == UnitKind::HeadQuarters && s.alliance == PLAYER_ALLIANCE && s.hp > 0.0
            })
    }

    pub(crate) fn headquarters_lost(&self) -> bool {
        self.mission
            .as_ref()
            .is_some_and(|m| m.requires_headquarters)
            && !self.has_player_headquarters()
    }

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

        if player_count == 0
            || self.headquarters_lost()
            || self.mission.as_ref().is_some_and(|m| m.convoy_lost)
        {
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
            viewport_aspect: None,
            mission: None,
            theater: Default::default(),
            field_scale: 1.0,
            tick_count: 0,
            player_gold: 300,
            player_aether: 100,
            player_gold_spent: 0,
            tracers: Vec::new(),
            repair_links: Vec::new(),
            bursts: Vec::new(),
            order_pings: Vec::new(),
            audio_events: Vec::new(),
            fog_of_war_enabled: false,
            liveries: crate::livery::defaults(),
            visibility: vec![vec![2; MAP_SIZE]; MAP_SIZE],
            skirmish_ai_enabled: false,
            last_alert_pos: None,
            last_alert_tick: 0,
            last_contact_tick: None,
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

    /// Update the projection used by pan, focus and zoom on viewport changes.
    pub fn set_camera_viewport(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.viewport_aspect = Some(width as f32 / height as f32);
            let c = self.camera;
            self.set_camera(c.pos.x, c.pos.y, c.zoom);
        }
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
        .clamped_to_view(self.viewport_aspect, |x, inset| {
            // A ridge can project beyond the north boundary of the flat map.
            // Only scan columns in the focus area when entering that margin.
            let column = |x| self.world_to_grid(Vec3::new(x, 0., 0.)).0 as usize;
            let step = 2.0 / self.map.size() as f32;
            let lift = TERRAIN_Z_SCALE * crate::coords::TILT_DEGREES.to_radians().tan();
            self.map.elevation[column(x - inset)..=column(x + inset)]
                .iter()
                .flat_map(|col| col.iter().enumerate())
                .map(|(row, z)| -1.0 + (row + 1) as f32 * step + z * lift)
                .fold(MAP_HALF_EXTENT, f32::max)
        });
        self.camera_pos = self.camera.pos;
        self.camera
    }

    /// Frame the surface of a hill, not the ground plane underneath it.
    pub fn focus_camera(&mut self, x: f32, y: f32, zoom: f32) -> Camera {
        let z = self.get_elevation_at(x, y) * TERRAIN_Z_SCALE;
        self.set_camera(
            x,
            y + z * crate::coords::TILT_DEGREES.to_radians().tan(),
            zoom,
        )
    }

    pub fn pan_camera(&mut self, dx: f32, dy: f32) -> Camera {
        let c = self.camera;
        self.set_camera(c.pos.x + dx, c.pos.y + dy, c.zoom)
    }

    pub fn zoom_camera(&mut self, factor: f32, focus: Vec3) -> Camera {
        let c = self.camera.zoomed(factor, focus);
        self.set_camera(c.pos.x, c.pos.y, c.zoom)
    }

    /// Read-only accessor. Named `camera_view` rather than `camera` so it does
    /// not shadow the field at every call site.
    pub fn camera_view(&self) -> Camera {
        self.camera
    }

    pub fn tick(&mut self) {
        self.tick_count += 1;
        if self.tick_count.is_multiple_of(6) {
            self.tick_world();
            if self.theater.truck.is_some() && self.tick_count.is_multiple_of(24) {
                self.refresh_escort();
            }
        }

        let dt = 1.0 / 60.0;
        let mut to_remove = Vec::new();
        let mut detours = Vec::new();

        let gates: Vec<_> = self
            .world
            .query::<(&Unit, &DefinitionRef)>()
            .iter()
            .filter(|(_, (_, d))| d.0 == "vanguard_gate")
            .map(|(_, (u, _))| u.position)
            .collect();
        let blocked = |id: hecs::Entity, p: Vec3| {
            !gates.is_empty()
                && gates
                    .iter()
                    .any(|g| p.distance(*g) < 0.055 / self.field_scale)
                && self
                    .world
                    .get::<&CombatStats>(id)
                    .is_ok_and(|s| s.alliance != 0)
        };
        // 1. Move units along FlowFields or legacy paths
        let mut completed_flow_targets = Vec::new();
        let mut flow_moves = Vec::new();

        for (id, (unit, flow_target)) in self.world.query::<(&Unit, &FlowTarget)>().iter() {
            if blocked(id, unit.position) {
                continue;
            }
            // Keep the shared destination while fighting. A new order replaces it.
            if self
                .world
                .get::<&UnitStance>(id)
                .is_ok_and(|v| v.0 == Stance::Aggressive)
                && self.world.get::<&CombatStats>(id).is_ok_and(|stats| {
                    stats.alliance == 0
                        && stats.damage > 0.
                        && self
                            .world
                            .query::<(&Unit, &CombatStats)>()
                            .iter()
                            .any(|(_, (u, t))| {
                                matches!(t.alliance, 1 | 2)
                                    && t.hp > 0.
                                    && u.position.distance(unit.position) < stats.attack_range
                            })
                })
            {
                continue;
            }
            let order = &flow_target.0;
            let dist_to_target = (order.target_world - unit.position).length();

            if dist_to_target < 0.035 / self.field_scale {
                completed_flow_targets.push(id);
            } else {
                let grid_pos = (
                    (((unit.position.x + 1.0) / 2.0 * self.map.size() as f32) as i32)
                        .clamp(0, self.map.size() as i32 - 1) as usize,
                    (((unit.position.y + 1.0) / 2.0 * self.map.size() as f32) as i32)
                        .clamp(0, self.map.size() as i32 - 1) as usize,
                );
                if !self.map.is_walkable(grid_pos.0 as i32, grid_pos.1 as i32) {
                    // A new structure or scripting may have enclosed a moving unit.
                    if let Some(exit) = self
                        .walkable_neighbours(unit.position, self.escape_radius_cells(unit.position))
                        .first()
                    {
                        flow_moves.push((id, *exit - unit.position));
                    }
                    continue;
                }

                // A flow vector points at the next cell, not the actual bearing
                // to the order. Following every centre makes diagonal travel zigzag.
                let mut aim = order.target_world;
                if !self.map.clear_line(unit.position, aim) {
                    let flow_field = order.field.get_or_init(|| {
                        FlowField::new(order.target_grid, order.target_world, &self.map)
                    });
                    let dir2d = flow_field.get_direction(grid_pos.0, grid_pos.1);
                    if dir2d == Vec2::ZERO {
                        continue;
                    }
                    let mut next = (
                        grid_pos.0 as i32 + dir2d.x.round() as i32,
                        grid_pos.1 as i32 + dir2d.y.round() as i32,
                    );
                    aim = self.grid_to_world(next);
                    // Look around the upcoming bend only as far as we can walk
                    // in a straight line. Keep the first cell as a fallback.
                    for _ in 0..5 {
                        let d = flow_field.get_direction(next.0 as usize, next.1 as usize);
                        if d == Vec2::ZERO {
                            break;
                        }
                        next.0 += d.x.round() as i32;
                        next.1 += d.y.round() as i32;
                        let candidate = self.grid_to_world(next);
                        if !self.map.clear_line(unit.position, candidate) {
                            break;
                        }
                        aim = candidate;
                    }
                }
                let dir = (aim - unit.position).normalize_or_zero();

                if dir.length_squared() > 0.0 {
                    let delta = dir * unit.speed * WORLD_MOVE_SCALE * dt;
                    if self.map.clear_line(unit.position, unit.position + delta) {
                        flow_moves.push((id, delta));
                    }
                }
            }
        }

        for (id, move_delta) in flow_moves {
            if let Ok(mut unit) = self.world.get::<&mut Unit>(id) {
                unit.last_step = move_delta;
                unit.position += move_delta;
                unit.stride_distance += move_delta.length();
                unit.moved_at = self.tick_count;
                if move_delta.x * move_delta.x + move_delta.y * move_delta.y > 1e-8 {
                    unit.facing = move_delta.y.atan2(move_delta.x);
                }
            }
        }

        for id in completed_flow_targets {
            let _ = self.world.remove_one::<FlowTarget>(id);
        }

        // 1b. Fallback: Move units along legacy paths
        for (id, (unit, path, stats)) in self
            .world
            .query_mut::<(&mut Unit, &mut Path, Option<&CombatStats>)>()
        {
            if stats.is_some_and(|s| s.alliance != 0)
                && gates
                    .iter()
                    .any(|g| unit.position.distance(*g) < 0.055 / self.field_scale)
            {
                continue;
            }
            // A bend is a guide, not a parking space. Neighbours pushing each other
            // off one exact point would otherwise circle it forever, so a unit
            // beside a bend moves on once the way to the next one is clear.
            while path.0.len() > 1
                && path.0[0].distance(unit.position) < BEND_CLEARANCE / self.field_scale
                && self.map.clear_line(unit.position, path.0[1])
            {
                path.0.remove(0);
            }
            if let Some(target) = path.0.first() {
                let dir = *target - unit.position;
                let dist = dir.length();
                // Hit bends exactly. A generous arrival radius on intermediate
                // vertices cuts across the inside of switchbacks and shorelines.
                let step = unit.speed * WORLD_MOVE_SCALE * dt;
                if dist < 1e-6 || (path.0.len() == 1 && dist < 1.55 / self.map.size() as f32) {
                    path.0.remove(0);
                } else {
                    let next = unit.position + dir * (step / dist).min(1.);
                    let cell = |p: f32| ((p + 1.) * 0.5 * self.map.size() as f32).floor() as i32;
                    if !self.map.clear_line(unit.position, next)
                        && self
                            .map
                            .is_walkable(cell(unit.position.x), cell(unit.position.y))
                    {
                        detours.push((id, unit.position, *path.0.last().unwrap()));
                        to_remove.push(id);
                        continue;
                    }
                    unit.last_step = next - unit.position;
                    unit.position = next;
                    unit.stride_distance += step.min(dist);
                    unit.moved_at = self.tick_count;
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

        // Re-route a clipped bend or a rally path blocked by new construction.
        for (id, start, goal) in detours {
            if let Some(mut path) = self.find_path(start, goal) {
                if !path.is_empty() {
                    path.insert(0, self.grid_to_world(self.world_to_grid(start)));
                }
                let _ = self.world.insert_one(id, Path(path));
            }
        }
        // 2. Economy: production queues and worker delivery loops.
        self.tick_construction(dt);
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
        if self.tick_count.is_multiple_of(Self::REPAIR_TICKS) {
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
        let veteran_waves = self
            .mission
            .as_ref()
            .and_then(|rt| rt.active_file.as_ref())
            .is_some_and(|file| file.veteran_waves);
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
                        && self.world.get::<&crate::world::Orders>(id).is_err()
                        && self.world.get::<&crate::world::Freight>(id).is_err()
                    {
                        let has_flow = self.world.get::<&FlowTarget>(id).is_ok();
                        let has_path = self.world.get::<&Path>(id).is_ok_and(|p| !p.0.is_empty());
                        if !has_flow && !has_path {
                            let is_raider = self.world.get::<&WaveRaider>(id).is_ok();
                            // Veteran columns march on the player. They still
                            // fight rival factions encountered along the route.
                            let assault = is_raider && veteran_waves;
                            let aggro_radius = if is_raider {
                                f32::INFINITY
                            } else if stats.alliance == 1 {
                                0.45
                            } else {
                                0.38
                            };
                            let mut nearest_hostile = None;
                            let mut min_d = aggro_radius / self.field_scale;
                            for &(hp, other_alliance) in &live_combatants {
                                if other_alliance == stats.alliance
                                    || (assault && other_alliance != PLAYER_ALLIANCE)
                                {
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
        let mut flow_cache: Vec<((usize, usize), FlowTarget)> = Vec::new();
        for (id, target_pos) in aggro_orders {
            let grid_pos = self.world_to_grid(target_pos);
            let target_grid = (
                grid_pos.0.clamp(0, self.map.size() as i32 - 1) as usize,
                grid_pos.1.clamp(0, self.map.size() as i32 - 1) as usize,
            );
            let flow = if let Some((_, cached)) =
                flow_cache.iter().find(|(cell, _)| *cell == target_grid)
            {
                cached.clone()
            } else {
                let built = FlowTarget::new(target_grid, target_pos, &self.map);
                flow_cache.push((target_grid, built.clone()));
                built
            };
            let _ = self.world.insert_one(id, flow);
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

                if alliance != 0 && enemy.is_some() {
                    let _ = self.world.remove_one::<FlowTarget>(id);
                    let _ = self.world.remove_one::<Path>(id);
                    let _ = self.world.insert_one(id, UnitStance(Stance::Idle));
                }
            }
        }

        // 2e. Idle soldiers cover their neighbours.
        if self.tick_count.is_multiple_of(12) {
            self.tick_guard();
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
                        let is_hostile = (other_alliance != stats.alliance && other_alliance != 3)
                            || (stats.alliance == 0 && self.theater.marked == Some(other_id));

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
                            && commander_auras.iter().any(|&cpos| {
                                (cpos - unit.position).length() <= 0.26 / self.field_scale
                            })
                        {
                            dmg *= 1.20;
                        }
                        let splash_radius = match def_ref.0 {
                            "vanguard_howitzer" => 0.16,
                            "vanguard_tank" => 0.11,
                            "obsidian_colossus" => 0.12,
                            _ => 0.0,
                        };
                        attacks.push((
                            attacker_id,
                            target_id,
                            dmg,
                            splash_radius / self.field_scale,
                            unit.position,
                            target_pos,
                            stats.alliance,
                        ));
                        stats.attack_cooldown = stats.attack_interval;
                    }
                }
            }
        }

        let mut contact = None;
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
            // Woods and masonry protect nearby troops from direct ranged fire.
            // Shells ignore this cover and can destroy it permanently.
            let covered = splash_radius == 0.
                && from_pos.distance(to_pos) > 0.12 / self.field_scale
                && self
                    .world
                    .query::<(&Unit, &DefinitionRef)>()
                    .iter()
                    .any(|(_, (u, d))| {
                        d.0.starts_with("terrain_")
                            && u.position.distance(to_pos) < 0.13 / self.field_scale
                    });
            let mut hit_alliance = None;
            if let Ok(mut target_stats) = self.world.get::<&mut CombatStats>(target_id) {
                // Flat armor mitigation with a minimum 1.0 damage floor so light
                // swarm units tickle heavy armor while anti-armor weapons punch through.
                let effective_damage = (damage
                    * if covered && target_stats.alliance != 3 {
                        0.80
                    } else {
                        1.
                    }
                    - target_stats.armor)
                    .max(1.0);
                target_stats.hp -= effective_damage;
                hit_alliance = Some(target_stats.alliance);
            }
            let _ = self.world.insert_one(target_id, HitFlash(0.14));
            // A hit is heard at the target even when the shooter is in fog.
            // Keep the origin hidden and coalesce volleys at the victim.
            if let Some(side) = hit_alliance {
                self.push_combat_audio("weapon_impact", side, damage >= 20.0, to_pos);
            }
            if hit_alliance == Some(PLAYER_ALLIANCE) {
                contact.get_or_insert(target_id);
                self.record_alert(to_pos);
            } else if alliance == PLAYER_ALLIANCE {
                // Prefer a firing unit over a target that may be unarmed.
                contact = Some(attacker_id);
            }

            // Heavy artillery splash (Ironclad Siege Tank & Obsidian Colossus):
            // 50% splash damage to nearby hostiles around the impact site.
            if splash_radius > 0.0 {
                for (_, (u, d, s)) in self
                    .world
                    .query_mut::<(&Unit, &DefinitionRef, &mut CombatStats)>()
                {
                    if d.0.starts_with("terrain_") && u.position.distance(to_pos) < splash_radius {
                        s.hp -= damage;
                    }
                }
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
            self.push_combat_audio("weapon_fire", alliance, damage >= 20.0, from_pos);
        }

        // One transmission on contact, rearmed by six seconds of quiet.
        if let Some(entity) = contact
            && self
                .last_contact_tick
                .replace(self.tick_count)
                .is_none_or(|last| self.tick_count.saturating_sub(last) >= 360)
        {
            let unit = self.world.get::<&DefinitionRef>(entity).map_or("", |d| d.0);
            self.push_audio_voiced("engaged", PLAYER_ALLIANCE, false, "", unit);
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
                    if is_building
                        && let Ok(def_ref) = self.world.get::<&DefinitionRef>(id)
                        && def_ref.0 != "vanguard_gate"
                    {
                        let radius = content_table
                            .get(def_ref.0)
                            .map(|d| d.radius)
                            .unwrap_or(0.06);
                        destroyed_footprints.push((unit.position, radius / self.field_scale));
                    }
                }
            }
        }
        for entity in dead_entities {
            let _ = self.world.despawn(entity);
        }
        for (pos, alliance, is_heavy) in death_bursts {
            if is_heavy || alliance == 3 {
                if self.theater.scars.len() >= 160 {
                    self.theater.scars.remove(0);
                }
                self.theater.scars.push(pos);
            }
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
                    max_radius: if is_heavy { 0.095 } else { 0.052 } / self.field_scale,
                    age: 0.0,
                    lifetime: if is_heavy { 0.65 } else { 0.42 },
                    sparks: if is_heavy { 6 } else { 4 },
                });
            }
            self.push_combat_audio("unit_death", alliance, is_heavy, pos);
        }
        if !destroyed_footprints.is_empty() {
            for (pos, radius) in destroyed_footprints {
                let (cx, cy) = self.world_to_grid(pos);
                let r = (radius / (2. / self.map.size() as f32)).ceil() as i32;
                for dx in -r..=r {
                    for dy in -r..=r {
                        let (gx, gy) = (cx + dx, cy + dy);
                        if gx < 0
                            || gx >= self.map.size() as i32
                            || gy < 0
                            || gy >= self.map.size() as i32
                        {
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
        let mut entities: Vec<_> = self
            .world
            .query::<(&Unit, &DefinitionRef)>()
            .iter()
            .map(|(id, (unit, def))| {
                let base_r = table.get(def.0).map(|d| d.radius).unwrap_or(0.026);
                let eff_r = if def.0 == "vanguard_gate" {
                    -0.15
                } else if unit.speed == 0.0 {
                    base_r + 0.018
                } else {
                    base_r
                };
                // Haulers share a route in both directions. In a one-cell
                // pass a returning load must be able to cross an outbound cart.
                let haul = self
                    .world
                    .get::<&crate::economy::Cargo>(id)
                    .ok()
                    .and_then(|cargo| {
                        let path = self.world.get::<&Path>(id).ok()?;
                        let heading = (*path.0.first()? - unit.position).normalize_or_zero();
                        if cargo.amount > 0
                            || self
                                .world
                                .get::<&Gatherer>(id)
                                .is_ok_and(|g| g.target_mine.is_some())
                        {
                            Some((cargo.amount > 0, heading))
                        } else {
                            None
                        }
                    })
                    .or_else(|| {
                        let f = self.world.get::<&crate::world::Freight>(id).ok()?;
                        let p = self.world.get::<&Path>(id).ok()?;
                        Some((
                            f.cargo > 0,
                            (*p.0.first()? - unit.position).normalize_or_zero(),
                        ))
                    });
                (
                    id,
                    unit.position,
                    unit.speed,
                    eff_r / self.field_scale,
                    haul,
                )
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
                    if speed_i == 0. && speed_j == 0. {
                        continue;
                    }
                    let dir = pos_j - pos_i;
                    let dist = dir.length();
                    if dist < min_dist && dist > 0.001 {
                        // Only yield on a head-on approach. Crossing traffic
                        // and workers queuing for the same destination keep spacing.
                        if let (Some((loaded_a, a)), Some((loaded_b, b))) =
                            (entities[i].4, entities[j].4)
                            && loaded_a != loaded_b
                            && a.dot(b) < -0.85
                            && a.dot(dir).abs() > dist * 0.9
                        {
                            continue;
                        }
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

        for (id, pos, _, _, _) in entities {
            let (x, y) = self.world_to_grid(pos);
            if !self.map.is_walkable(x, y) {
                continue;
            }
            if let Ok(mut unit) = self.world.get::<&mut Unit>(id) {
                if unit.position != pos && !self.map.clear_line(unit.position, pos) {
                    continue;
                }
                let before = unit.position;
                unit.position.x = pos.x.clamp(-1.0, 1.0);
                unit.position.y = pos.y.clamp(-1.0, 1.0);
                // Interpolate the net movement, including separation. Otherwise
                // the start of the next frame jumps by the collision correction.
                if unit.position != before {
                    let correction = unit.position - before;
                    if unit.moved_at == self.tick_count {
                        unit.last_step += correction;
                    } else {
                        unit.last_step = correction;
                        unit.moved_at = self.tick_count;
                    }
                }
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

        let alliance = def.faction.alliance();

        let default_facing = if alliance == 1 || alliance == 2 {
            -std::f32::consts::PI + IDLE_TURN
        } else {
            -IDLE_TURN
        };

        let entity = self.world.spawn((
            Unit {
                position: Vec3::new(x, y, 0.0),
                color: def.color,
                speed: def.speed / self.field_scale,
                facing: if def.immobile { 0.0 } else { default_facing },
                stride_distance: 0.0,
                moved_at: 0,
                last_step: Vec3::ZERO,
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
                attack_range: def.attack_range / self.field_scale,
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
            if def_id != "vanguard_gate" {
                self.claim_cells(entity, x, y, def.radius / self.field_scale);
            }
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

        if alliance == 0
            && let Ok(mut stats) = self.world.get::<&mut CombatStats>(entity)
        {
            for tech in &self.theater.tech {
                crate::world::upgrade(&mut stats, tech);
            }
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
                    if gx < 0
                        || gx >= self.map.size() as i32
                        || gy < 0
                        || gy >= self.map.size() as i32
                    {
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
        for r in 1..=self.map.size() as i32 {
            let mut ring_has_walkable = false;
            let mut found = false;
            for dx in -r..=r {
                for dy in -r..=r {
                    if dx.abs() != r && dy.abs() != r {
                        continue; // ring only
                    }
                    let (gx, gy) = (cx + dx, cy + dy);
                    if gx < 0
                        || gy < 0
                        || gx >= self.map.size() as i32
                        || gy >= self.map.size() as i32
                    {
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
        self.map.size() as i32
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
        let r = (radius / (2.0 / self.map.size() as f32)).ceil() as i32;
        for dx in -r..=r {
            for dy in -r..=r {
                let gx = cx + dx;
                let gy = cy + dy;
                if gx < 0 || gx >= self.map.size() as i32 || gy < 0 || gy >= self.map.size() as i32
                {
                    continue;
                }
                self.map.occupied[gx as usize][gy as usize] = true;
            }
        }
        self.invalidate_flow_fields();
    }

    /// Rebuild each shared field once. Dropping the component also dropped the
    /// player's order whenever a building was placed or destroyed.
    pub fn invalidate_flow_fields(&mut self) {
        let mut fields = std::collections::HashMap::new();
        for (_, target) in self.world.query::<&mut FlowTarget>().iter() {
            let grid = target.0.target_grid;
            let goal = target.0.target_world;
            let field = fields
                .entry(grid)
                .or_insert_with(|| FlowTarget::new(grid, goal, &self.map));
            *target = field.clone();
            // A newly occupied goal is redirected to its walkable perimeter.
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
        let mut grid = Vec::with_capacity(self.map.size() * self.map.size());
        let mut elevation = Vec::with_capacity(self.map.size() * self.map.size());
        let mut water = Vec::with_capacity(self.map.size() * self.map.size());
        // Row-major (y outer, x inner) to match every other serialization
        // boundary and the Flutter minimap. See `MapGrid` in coords.dart.
        for y in 0..self.map.size() {
            for x in 0..self.map.size() {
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
            field_scale: self.field_scale,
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
        if let Ok(mut scene) = serde_json::from_str::<SceneData>(json_str) {
            upgrade_grid(&mut scene.grid);
            upgrade_grid(&mut scene.elevation);
            upgrade_grid(&mut scene.water);
            self.clear_units();
            self.field_scale = scene.field_scale.clamp(1.0, 6.0);
            if let Some(n) = layer_size(scene.grid.len()) {
                self.resize_map(n);
            }
            self.player_gold = scene.player_gold;
            self.player_aether = scene.player_aether;

            self.map.occupied = vec![vec![false; self.map.size()]; self.map.size()];
            self.map.water = vec![vec![false; self.map.size()]; self.map.size()];
            self.map.theme = scene.theme;
            let mut idx = 0;
            for y in 0..self.map.size() {
                for x in 0..self.map.size() {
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

    /// Walkability in canonical row-major order (`index == y * self.map.size() + x`).
    ///
    /// This is the single definition of grid serialization order. `save_map`,
    /// `save_scene` and the bridge accessors must all agree with it, or the
    /// Flutter minimap and 2D canvas painter display a transposed map.
    pub fn map_grid_row_major(&self) -> Vec<bool> {
        let mut out = Vec::with_capacity(self.map.size() * self.map.size());
        for y in 0..self.map.size() {
            for x in 0..self.map.size() {
                out.push(self.map.grid[x][y]);
            }
        }
        out
    }

    /// Elevation in canonical row-major order. See `map_grid_row_major`.
    /// The surface-water mask in row-major order, matching
    /// [Self::save_map]'s fourth line.
    pub fn map_water_row_major(&self) -> Vec<bool> {
        let mut out = Vec::with_capacity(self.map.size() * self.map.size());
        for y in 0..self.map.size() {
            for x in 0..self.map.size() {
                out.push(self.map.water[x][y]);
            }
        }
        out
    }

    pub fn map_elevation_row_major(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(self.map.size() * self.map.size());
        for y in 0..self.map.size() {
            for x in 0..self.map.size() {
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
        if self.theater.truck == Some(id) {
            return false;
        }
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
    pub(crate) fn is_mobile(&self, id: hecs::Entity) -> bool {
        self.world
            .get::<&DefinitionRef>(id)
            .ok()
            .map(|d| d.0)
            .and_then(|did| {
                crate::content::content()
                    .get(did)
                    .map(|d| !d.is_structure() && !d.immobile)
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
        let movers: Vec<_> = self
            .world
            .query::<&Selected>()
            .iter()
            .map(|(id, _)| id)
            .filter(|&id| self.is_mobile(id))
            .collect();
        if movers.is_empty() {
            return;
        }
        let target_world = Vec3::new(target_x.clamp(-1.0, 1.0), target_y.clamp(-1.0, 1.0), 0.0);
        if let Some(node) = self.node_at(target_world)
            && movers
                .iter()
                .any(|id| self.world.get::<&crate::economy::Cargo>(*id).is_ok())
        {
            self.order_selected_collect(node);
            return;
        }
        let target_grid_pos = self.world_to_grid(target_world);
        let target_grid = (
            target_grid_pos.0.clamp(0, self.map.size() as i32 - 1) as usize,
            target_grid_pos.1.clamp(0, self.map.size() as i32 - 1) as usize,
        );

        let shared_flow_field = FlowTarget::new(target_grid, target_world, &self.map);

        for &id in &movers {
            let _ = self.world.remove_one::<Path>(id);
            let _ = self.world.remove_one::<Gatherer>(id);
            let _ = self.world.insert_one(id, UnitStance(Stance::Idle));
            let _ = self.world.insert_one(id, shared_flow_field.clone());
        }
        self.push_order_ping(target_world, [0.25, 0.96, 0.72]);
        self.push_order_audio("order_move", movers);
    }

    // Share one route among stragglers. Guards already beside Six can fire
    // without constantly receiving new paths or chasing a moving pixel.
    fn refresh_escort(&mut self) {
        let Some(pos) = self
            .theater
            .truck
            .and_then(|e| self.world.get::<&Unit>(e).ok().map(|u| u.position))
        else {
            return;
        };
        let mut escorts: Vec<_> = self
            .world
            .query::<(&Unit, &UnitStance, Option<&FlowTarget>)>()
            .iter()
            .filter(|(_, (_, s, _))| s.0 == Stance::Escorting)
            .map(|(id, (u, _, order))| (id, u.position, order.map(|f| f.0.target_world)))
            .collect();
        if escorts.is_empty() {
            return;
        }
        escorts.sort_unstable_by_key(|e| e.0);
        let (x, y) = self.world_to_grid(pos);
        let flow = FlowTarget::new((x as usize, y as usize), pos, &self.map);
        for (i, (id, at, order)) in escorts.into_iter().enumerate() {
            // Close guards fan out instead of stacking on the cab. Keep the
            // shared long-distance order until they reach the convoy.
            let near = at.distance(pos) < 0.115;
            let target = if near {
                let angle = i as f32 * 2.399963;
                let (sin, cos) = angle.sin_cos();
                let offset = Vec3::new(cos, sin, 0.) * if i % 2 == 0 { 0.039 } else { 0.056 };
                let slot = pos + offset;
                let (a, b) = self.world_to_grid(slot);
                if self.map.is_walkable(a, b) {
                    slot
                } else {
                    pos
                }
            } else {
                pos
            };
            if at.distance(target) < 0.022
                || order.is_some_and(|goal| goal.distance(target) < 0.017)
            {
                continue;
            }
            let route = if near {
                let (a, b) = self.world_to_grid(target);
                FlowTarget::new((a as usize, b as usize), target, &self.map)
            } else {
                flow.clone()
            };
            let _ = self.world.remove_one::<Path>(id);
            let _ = self.world.insert_one(id, route);
        }
    }

    /// Idle combat units step up to hostiles just outside their weapon range,
    /// then walk back to where they were standing. Without this a squad parked
    /// beside a convoy watches it die to attackers on its far side. Units told
    /// to hold position, and any unit under orders, are left alone.
    fn tick_guard(&mut self) {
        let hostiles: Vec<Vec3> = self
            .world
            .query::<(&Unit, &CombatStats)>()
            .iter()
            .filter(|(_, (u, s))| matches!(s.alliance, 1 | 2) && s.hp > 0.0 && u.speed > 0.0)
            .map(|(_, (u, _))| u.position)
            .collect();
        let mut released = Vec::new();
        let mut moves: Vec<(hecs::Entity, Vec3, Vec3, Option<Vec3>, f32)> = Vec::new();
        for (id, (unit, stats, kind, path, guard, stance)) in self
            .world
            .query::<(
                &Unit,
                &CombatStats,
                &Archetype,
                Option<&Path>,
                Option<&Guarding>,
                Option<&UnitStance>,
            )>()
            .iter()
        {
            if stats.alliance != PLAYER_ALLIANCE
                || stats.hp <= 0.0
                || stats.damage <= 0.0
                || unit.speed <= 0.0
                || kind.kind == UnitKind::Worker
            {
                continue;
            }
            let end = path.and_then(|p| p.0.last());
            let own_route = guard.is_some_and(|g| end.is_none_or(|e| e.distance(g.goal) < 1e-4));
            if (end.is_some() && !own_route)
                || self.world.get::<&FlowTarget>(id).is_ok()
                || stance.is_some_and(|s| {
                    matches!(s.0, Stance::Holding | Stance::Moving | Stance::Escorting)
                })
            {
                if guard.is_some() {
                    released.push(id);
                }
                continue;
            }
            let range = stats.attack_range;
            let post = guard.map_or(unit.position, |g| g.post);
            let contact = hostiles
                .iter()
                .filter(|h| {
                    h.distance(unit.position) < range * GUARD_ACQUIRE
                        && h.distance(post) < range * GUARD_LEASH
                })
                .min_by(|a, b| {
                    a.distance(unit.position)
                        .total_cmp(&b.distance(unit.position))
                });
            match contact {
                // Close enough to shoot: stand and fight.
                Some(h) if h.distance(unit.position) < range * 0.95 => {
                    if end.is_some() {
                        moves.push((id, unit.position, post, None, range));
                    }
                }
                Some(h) => {
                    if end.is_none_or(|e| e.distance(*h) > range * 0.5) {
                        moves.push((id, unit.position, post, Some(*h), range));
                    }
                }
                None if guard.is_some() => {
                    if post.distance(unit.position) < 0.03 {
                        released.push(id);
                    } else if end.is_none_or(|e| e.distance(post) > 0.02) {
                        moves.push((id, unit.position, post, Some(post), f32::INFINITY));
                    }
                }
                None => {}
            }
        }
        for id in released {
            let _ = self.world.remove_one::<Guarding>(id);
        }
        for (id, from, post, goal, range) in moves {
            let _ = self.world.remove_one::<Path>(id);
            let Some(goal) = goal else {
                let _ = self.world.insert_one(id, Guarding { post, goal: from });
                continue;
            };
            let Some(route) = self.find_path(from, goal).filter(|r| !r.is_empty()) else {
                continue;
            };
            // A neighbour across a cliff is not a neighbour.
            let length = route
                .iter()
                .fold((0.0, from), |(d, p), v| (d + p.distance(*v), *v))
                .0;
            if length > range * GUARD_LEASH {
                continue;
            }
            let goal = *route.last().unwrap();
            let _ = self
                .world
                .insert(id, (Guarding { post, goal }, Path(route)));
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
            let _ = self.world.remove_one::<Guarding>(id);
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
            let _ = self.world.remove_one::<Guarding>(id);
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
        // Give a precise click on Six priority over an enemy nearby. Orders
        // elsewhere still interrupt the escort normally, including Hold/Stop.
        if let Some(truck) = self.theater.truck
            && let Some(pos) = self.world.get::<&Unit>(truck).ok().map(|u| u.position)
            && pos.distance(click) < 0.04
        {
            let ids: Vec<_> = self
                .world
                .query::<&Selected>()
                .iter()
                .map(|(id, _)| id)
                .filter(|id| self.is_mobile(*id))
                .collect();
            for &id in &ids {
                let _ = self.world.remove_one::<Gatherer>(id);
                let _ = self.world.remove_one::<Guarding>(id);
                let _ = self.world.remove_one::<Path>(id);
                let _ = self.world.remove_one::<FlowTarget>(id);
                let _ = self.world.insert_one(id, UnitStance(Stance::Escorting));
            }
            self.refresh_escort();
            let count = ids.len();
            if count > 0 {
                self.push_order_ping(pos, [0.25, 0.96, 0.72]);
                self.push_order_audio("order_move", ids);
            }
            return count;
        }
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
            if d < 0.065 && hostile.map(|(_, hd)| d < hd).unwrap_or(true) {
                hostile = Some((id, d));
            }
        }

        // A resource node under the cursor is a collect order, not an attack and
        // not a move. Checked before the hostile branch so a vent standing beside
        // an enemy still reads as the vent.
        if let Some(node) = self.node_at(click) {
            let ordered = self.order_selected_collect(node);
            if ordered > 0
                || self
                    .world
                    .query::<(&Selected, &crate::economy::Cargo)>()
                    .iter()
                    .next()
                    .is_some()
            {
                return ordered;
            }
            // Soldiers can still move to a deposit even though they cannot mine.
        }

        match hostile {
            Some((id, _)) => {
                self.theater.marked = self
                    .world
                    .get::<&DefinitionRef>(id)
                    .is_ok_and(|d| d.0.starts_with("terrain_"))
                    .then_some(id);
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
            .map(|(id, (u, _))| (id, u.position.distance_squared(at)))
            .filter(|(_, distance)| *distance <= 0.065 * 0.065)
            .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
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
            grid.0.clamp(0, self.map.size() as i32 - 1) as usize,
            grid.1.clamp(0, self.map.size() as i32 - 1) as usize,
        );
        let shared = FlowTarget::new(target_grid, target_world, &self.map);

        let ids: Vec<hecs::Entity> = targets.iter().map(|(id, _)| *id).collect();
        for (id, _pos) in targets {
            let _ = self.world.remove_one::<Path>(id);
            let _ = self.world.remove_one::<Gatherer>(id);
            let _ = self.world.insert_one(id, shared.clone());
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
        if !self.map.is_walkable(end_grid.0, end_grid.1) {
            return None;
        }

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
                        if self.map.can_step(x, y, nx, ny) {
                            let cost = if dx == 0 || dy == 0 { 10 } else { 14 }; // 1.0 vs 1.414 scaled
                            successors.push(((nx, ny), cost));
                        }
                    }
                }
                successors
            },
            |&(x, y)| {
                let dx = (x - end_grid.0).abs();
                let dy = (y - end_grid.1).abs();
                10 * dx.max(dy) + 4 * dx.min(dy)
            },
            |&(x, y)| x == end_grid.0 && y == end_grid.1,
        );

        result.map(|(path, _)| {
            // Keep bends, not every cell centre. Paired workers must be able to
            // approach the same vein in parallel without fighting over a point.
            let mut result = Vec::new();
            for (i, &p) in path.iter().enumerate().skip(1) {
                if i + 1 == path.len()
                    || (p.0 - path[i - 1].0, p.1 - path[i - 1].1)
                        != (path[i + 1].0 - p.0, path[i + 1].1 - p.1)
                {
                    result.push(self.grid_to_world(p));
                }
            }
            result
        })
    }

    pub fn world_to_grid(&self, pos: Vec3) -> (i32, i32) {
        let x = (((pos.x + 1.0) / 2.0 * self.map.size() as f32) as i32)
            .clamp(0, self.map.size() as i32 - 1);
        let y = (((pos.y + 1.0) / 2.0 * self.map.size() as f32) as i32)
            .clamp(0, self.map.size() as i32 - 1);
        (x, y)
    }

    pub fn grid_to_world(&self, grid: (i32, i32)) -> Vec3 {
        let x =
            (grid.0 as f32 / self.map.size() as f32) * 2.0 - 1.0 + (1.0 / self.map.size() as f32);
        let y =
            (grid.1 as f32 / self.map.size() as f32) * 2.0 - 1.0 + (1.0 / self.map.size() as f32);
        Vec3::new(x, y, 0.0)
    }

    pub fn move_camera(&mut self, dx: f32, dy: f32) {
        self.camera_pos.x += dx;
        self.camera_pos.y += dy;
    }

    pub fn resize_map(&mut self, n: usize) {
        self.theater.surfaces.clear();
        if self.map.size() == n {
            return;
        }
        self.map.grid = vec![vec![true; n]; n];
        self.map.occupied = vec![vec![false; n]; n];
        self.map.elevation = vec![vec![0.; n]; n];
        self.map.water = vec![vec![false; n]; n];
        self.visibility = vec![vec![if self.fog_of_war_enabled { 0 } else { 2 }; n]; n];
    }

    pub fn clear_units(&mut self) {
        self.mission = None;
        self.theater = Default::default();
        self.field_scale = 1.0;
        for row in &mut self.map.occupied {
            row.fill(false);
        }
        let entities: Vec<hecs::Entity> = self.world.iter().map(|item| item.entity()).collect();
        for entity in entities {
            let _ = self.world.despawn(entity);
        }
        self.tracers.clear();
        self.repair_links.clear();
        self.bursts.clear();
        self.order_pings.clear();
        self.audio_events.clear();
        self.last_alert_pos = None;
        self.last_alert_tick = 0;
        self.last_contact_tick = None;
        if self.fog_of_war_enabled {
            self.visibility = vec![vec![0; self.map.size()]; self.map.size()];
        } else {
            self.visibility = vec![vec![2; self.map.size()]; self.map.size()];
        }
    }

    /// Enable or disable Fog of War. Turning it on resets unexplored shroud and
    /// immediately stamps vision around all living player units and structures.
    pub fn set_fog_of_war(&mut self, enabled: bool) {
        self.fog_of_war_enabled = enabled;
        if enabled {
            self.visibility = vec![vec![0; self.map.size()]; self.map.size()];
            self.recompute_visibility();
        } else {
            self.visibility = vec![vec![2; self.map.size()]; self.map.size()];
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
        let cell_w = 2.0 / self.map.size() as f32;
        let sight_sources: Vec<(Vec3, f32)> = self
            .world
            .query::<(&Unit, &CombatStats, &DefinitionRef)>()
            .iter()
            .filter(|(_, (_, s, _))| s.alliance == PLAYER_ALLIANCE && s.hp > 0.0)
            .map(|(_, (u, _, d))| {
                let sight = table.get(d.0).map(|def| def.sight).unwrap_or(0.42);
                (u.position, sight.max(0.18) / self.field_scale)
            })
            .collect();

        for (pos, sight) in sight_sources {
            let (cx, cy) = self.world_to_grid(pos);
            let r_cells = (sight / cell_w).ceil() as i32;
            let sight_sq = sight * sight;
            let x0 = (cx - r_cells).max(0);
            let x1 = (cx + r_cells).min(self.map.size() as i32 - 1);
            let y0 = (cy - r_cells).max(0);
            let y1 = (cy + r_cells).min(self.map.size() as i32 - 1);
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
        let cx = gx.clamp(0, self.map.size() as i32 - 1) as usize;
        let cy = gy.clamp(0, self.map.size() as i32 - 1) as usize;
        self.visibility[cx][cy] >= 2
    }

    /// True if `pos` has been explored at any point (or Fog of War is off).
    pub fn is_explored_by_player(&self, pos: Vec3) -> bool {
        if !self.fog_of_war_enabled {
            return true;
        }
        let (gx, gy) = self.world_to_grid(pos);
        let cx = gx.clamp(0, self.map.size() as i32 - 1) as usize;
        let cy = gy.clamp(0, self.map.size() as i32 - 1) as usize;
        self.visibility[cx][cy] >= 1
    }

    /// Row-major `self.map.size() * self.map.size()` visibility bytes (`0`/`1`/`2`) for the minimap.
    pub fn visibility_grid_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.map.size() * self.map.size());
        for y in 0..self.map.size() {
            for x in 0..self.map.size() {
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
                    && (u.position - ppos).length() <= 0.25 / self.field_scale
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
                    max_radius: 0.14 / self.field_scale,
                    age: 0.0,
                    lifetime: 0.45,
                    sparks: 5,
                });
            }
            self.push_audio("unit_trained", 0, false);
        }
    }

    pub const REPAIR_TICKS: u64 = 30;

    /// Harvesters service one nearby ally per half-second without interrupting
    /// orders. Each target receives at most one repair per pulse.
    fn tick_worker_repair(&mut self) {
        let mut workers: Vec<_> = self
            .world
            .query::<(&Unit, &CombatStats, &DefinitionRef)>()
            .iter()
            .filter(|(_, (_, s, d))| {
                s.alliance == PLAYER_ALLIANCE && s.hp > 0.0 && d.0 == "vanguard_worker"
            })
            .map(|(id, (u, _, _))| (id, u.position))
            .collect();
        workers.sort_unstable_by_key(|(id, _)| *id);
        self.repair_links.clear();
        let mut serviced = std::collections::HashSet::new();
        for (worker, pos) in workers {
            let target = self
                .world
                .query::<(&Unit, &CombatStats)>()
                .iter()
                .filter(|(id, (_, s))| {
                    *id != worker
                        && !serviced.contains(id)
                        && s.alliance == PLAYER_ALLIANCE
                        && s.hp > 0.0
                        && s.hp < s.max_hp
                })
                .map(|(id, (u, _))| (id, u.position, pos.distance_squared(u.position)))
                .filter(|(_, _, distance)| *distance <= (0.22 / self.field_scale).powi(2))
                .min_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)));
            if let Some((id, _, _)) = target {
                let building = self.world.get::<&crate::economy::Building>(id).is_ok();
                if let Ok(mut stats) = self.world.get::<&mut CombatStats>(id) {
                    stats.hp = (stats.hp + if building { 6.0 } else { 3.0 }).min(stats.max_hp);
                    serviced.insert(id);
                    self.repair_links.push((worker, id));
                }
            }
        }
    }

    /// Commission the economy of each authored stronghold on the first tick.
    fn tick_skirmish_ai(&mut self) {
        if self.theater.managed || self.tick_count != 1 {
            return;
        }
        let bases = self
            .world
            .query::<(&Unit, &CombatStats, &DefinitionRef)>()
            .iter()
            .filter(|(_, (_, s, d))| matches!(d.0, "swarm_hive" | "obsidian_obelisk") && s.hp > 0.)
            .map(|(_, (u, s, _))| {
                let p = u.position;
                crate::world::BasePlan {
                    alliance: s.alliance,
                    home: [p.x, p.y],
                    mine: [
                        (p.x - if p.x >= 0. { 0.18 } else { -0.18 }).clamp(-0.95, 0.95),
                        p.y,
                    ],
                    interval: 22,
                    patrol: vec![[0., 0.], [-p.x, -p.y]],
                    ..Default::default()
                }
            })
            .collect();
        self.install_world(&crate::world::WorldPlan {
            bases,
            ..Default::default()
        });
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
        self.queue_cue(AudioEvent {
            kind,
            alliance,
            heavy,
            voice,
            unit,
            pan: 0.0,
            gain: 1.0,
        });
    }

    fn push_combat_audio(&mut self, kind: &'static str, alliance: u8, heavy: bool, pos: Vec3) {
        if alliance != 0 && !self.is_visible_to_player(pos) {
            return;
        }
        let delta = (pos - self.camera.pos) / self.camera.half_extent();
        let distance = delta.truncate().length();
        // Keep distant friendly battles audible even at tactical zoom.
        let gain = 0.22 + 0.78 / (1.0 + 0.42 * distance * distance);
        self.queue_cue(AudioEvent {
            kind,
            alliance,
            heavy,
            voice: "",
            unit: "",
            pan: (delta.x * 0.78).clamp(-0.85, 0.85),
            gain,
        });
    }

    fn queue_cue(&mut self, cue: AudioEvent) {
        // Keep the nearest shot per weapon class. Otherwise a distant fight can
        // consume the frame's audio budget before the camera's battle is heard.
        if matches!(cue.kind, "weapon_fire" | "weapon_impact" | "unit_death")
            && let Some(old) = self
                .audio_events
                .iter_mut()
                .find(|e| e.kind == cue.kind && e.alliance == cue.alliance && e.heavy == cue.heavy)
        {
            if cue.gain > old.gain {
                *old = cue;
            }
            return;
        }
        if self.audio_events.len() < 32 {
            self.audio_events.push(cue);
        }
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
        if gx >= 0 && gx < self.map.size() as i32 && gy >= 0 && gy < self.map.size() as i32 {
            self.map.grid[gx as usize][gy as usize] = !is_obstacle;
        }
    }

    pub fn paint_elevation(&mut self, x: f32, y: f32, radius: f32, amount: f32) {
        let grid_pos = self.world_to_grid(Vec3::new(x, y, 0.0));
        let gx = grid_pos.0;
        let gy = grid_pos.1;

        // The world spans 2 units, so a cell is `2.0 / self.map.size()`. This was
        // `radius * self.map.size()`, missing the halving -- every elevation and water
        // brush painted a circle twice the radius it was asked for, at any grid
        // size. At 20x20 that was merely wrong; at 64x64 it made a 0.16-radius
        // pool ten cells across instead of five, and because water is impassable
        // it walled off enough of the map to strand units mid-escort.
        let r_cells = (radius / (2.0 / self.map.size() as f32)).round() as i32;

        for dx in -r_cells..=r_cells {
            for dy in -r_cells..=r_cells {
                let nx = gx + dx;
                let ny = gy + dy;
                if nx >= 0 && nx < self.map.size() as i32 && ny >= 0 && ny < self.map.size() as i32
                {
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
        self.invalidate_flow_fields();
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
        // is self.map.size() / 2, not self.map.size().
        let r_cells = (radius / (2.0 / self.map.size() as f32)).round() as i32;
        let max_dist = r_cells as f32;

        for dy in -r_cells..=r_cells {
            for dx in -r_cells..=r_cells {
                let nx = gx + dx;
                let ny = gy + dy;
                if nx < 0 || ny < 0 || nx >= self.map.size() as i32 || ny >= self.map.size() as i32
                {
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
        if gx < self.map.size() && gy < self.map.size() {
            self.map.elevation[gx][gy]
        } else {
            0.0
        }
    }

    /// Serializes walkability and elevation in canonical row-major order.
    pub fn save_map(&self) -> String {
        let mut s = String::with_capacity(self.map.size() * self.map.size() * 2 + 128);
        s.push_str(MAP_FORMAT_HEADER);
        s.push('\n');
        for y in 0..self.map.size() {
            for x in 0..self.map.size() {
                s.push(if self.map.grid[x][y] { '1' } else { '0' });
            }
        }
        s.push('\n');
        let mut elevs = Vec::with_capacity(self.map.size() * self.map.size());
        for y in 0..self.map.size() {
            for x in 0..self.map.size() {
                elevs.push(format!("{:.3}", self.map.elevation[x][y]));
            }
        }
        s.push_str(&elevs.join(","));
        s.push('\n');
        // Water last, so the format grew by appending rather than by inserting.
        // Any reader that already handles v1 reads the first three lines and
        // ignores the rest, which is the property worth paying for.
        for y in 0..self.map.size() {
            for x in 0..self.map.size() {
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
        let Some(n) = layer_size(grid_part.len()) else {
            return false;
        };
        if lines[2].split(',').count() != grid_part.len()
            || !lines[2]
                .split(',')
                .all(|v| v.trim().parse::<f32>().is_ok_and(f32::is_finite))
            || !grid_part.bytes().all(|b| matches!(b, b'0' | b'1'))
            || lines.get(3).is_some_and(|w| {
                w.len() != grid_part.len() || !w.bytes().all(|b| matches!(b, b'0' | b'1'))
            })
        {
            return false;
        }
        self.resize_map(n);
        let elev_part = lines[2];
        if !grid_part.bytes().all(|c| matches!(c, b'0' | b'1'))
            || (grid_part.len() != self.map.size() * self.map.size() && grid_part.len() != 4096)
        {
            log::error!(
                "load_map: grid must be {} cells, got {}",
                self.map.size() * self.map.size(),
                grid_part.len()
            );
            return false;
        }

        let mut chars: Vec<char> = grid_part.chars().collect();
        upgrade_grid(&mut chars);
        for y in 0..self.map.size() {
            for x in 0..self.map.size() {
                self.map.grid[x][y] = chars[y * self.map.size() + x] == '1';
            }
        }

        let mut elev_vals: Vec<&str> = elev_part.split(',').collect();
        upgrade_grid(&mut elev_vals);
        if elev_vals.len() != self.map.size() * self.map.size() {
            log::error!(
                "load_map: elevation must have {} values, got {}",
                self.map.size() * self.map.size(),
                elev_vals.len()
            );
            return false;
        }
        for y in 0..self.map.size() {
            for x in 0..self.map.size() {
                let idx = y * self.map.size() + x;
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
        self.map.water = vec![vec![false; self.map.size()]; self.map.size()];
        if let Some(part) = water_part {
            if part.len() != grid_part.len() || !part.is_ascii() {
                log::error!(
                    "load_map: water must be {} cells, got {}",
                    self.map.size() * self.map.size(),
                    part.len()
                );
                return false;
            }
            let mut water_chars: Vec<char> = part.chars().collect();
            upgrade_grid(&mut water_chars);
            for y in 0..self.map.size() {
                for x in 0..self.map.size() {
                    let c = water_chars[y * self.map.size() + x];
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
        // Append the scale after the original payload so pre-scale saves still load.
        match bincode::serialize(&(snapshot, self.field_scale)) {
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

        let mut reader = std::io::Cursor::new(data);
        let mut snapshot: GameSnapshot = match bincode::deserialize_from(&mut reader) {
            Ok(s) => s,
            Err(_) => return false,
        };

        upgrade_grid(&mut snapshot.grid);
        upgrade_grid(&mut snapshot.water);
        upgrade_grid(&mut snapshot.elevation);
        let scale = if reader.position() == data.len() as u64 {
            1.0
        } else {
            match bincode::deserialize_from::<_, f32>(&mut reader) {
                Ok(value) if (1.0..=6.0).contains(&value) => value,
                _ => return false,
            }
        };
        self.clear_units();
        self.field_scale = scale;
        // Checked before applying: a short slice would leave part of the map
        // stale, and a mismatched snapshot is better refused than half-applied.
        if let Some(n) = layer_size(snapshot.grid.len()) {
            self.resize_map(n);
        }
        let cells = self.map.size() * self.map.size();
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
        for y in 0..self.map.size() {
            for x in 0..self.map.size() {
                self.map.grid[x][y] = snapshot.grid[y * self.map.size() + x];
                self.map.elevation[x][y] = snapshot.elevation[y * self.map.size() + x];
            }
        }
        // Cleared before parsing, so a map with no water cannot inherit any.
        self.map.water = vec![vec![false; self.map.size()]; self.map.size()];
        if snapshot.water.len() == cells {
            for y in 0..self.map.size() {
                for x in 0..self.map.size() {
                    self.map.water[x][y] = snapshot.water[y * self.map.size() + x];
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
                Some(1 | 2) if u.speed > 0.0 => -std::f32::consts::PI + IDLE_TURN,
                _ => -IDLE_TURN,
            };
            let entity = self.world.spawn((Unit {
                position: Vec3::new(u.position[0], u.position[1], u.position[2]),
                color: u.color,
                speed: u.speed,
                facing: default_facing,
                stride_distance: 0.0,
                moved_at: 0,
                last_step: Vec3::ZERO,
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
    fn combat_sound_follows_camera_and_respects_shroud() {
        let mut game = GameState::new();
        game.clear_units();
        game.set_camera(0.0, 0.0, 4.0);
        game.push_combat_audio("weapon_fire", 1, false, Vec3::new(-0.70, 0.0, 0.0));
        let far = game.audio_events[0].gain;
        assert!(game.audio_events[0].pan < 0.0);
        game.push_combat_audio("weapon_fire", 1, false, Vec3::new(0.12, 0.0, 0.0));
        assert_eq!(game.audio_events.len(), 1);
        assert!(game.audio_events[0].gain > far && game.audio_events[0].pan > 0.0);
        game.set_fog_of_war(true);
        game.push_combat_audio("unit_death", 2, true, Vec3::ZERO);
        assert_eq!(game.audio_events.len(), 1);
        game.push_combat_audio("unit_death", 0, true, Vec3::ZERO);
        assert_eq!(game.audio_events.len(), 2);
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

        game.field_scale = 1.65;
        let snapshot = game.save_snapshot();
        let mut legacy = GameState::new();
        assert!(legacy.restore_snapshot(&snapshot[..snapshot.len() - 4]));
        assert_eq!(legacy.field_scale, 1.0);
        game.field_scale = 1.0;

        // Mutate game state significantly
        game.spawn_unit(0.8, 0.8, 0);
        game.player_gold = 9999;
        game.tick();
        game.paint_obstacle(0.0, 0.0, true);

        assert_ne!(game.compute_state_checksum(), initial_checksum);

        // Restore snapshot
        let restored = game.restore_snapshot(&snapshot);
        assert!(restored);
        assert_eq!(game.field_scale, 1.65);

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
    fn display_sample_is_shared_without_advancing_the_simulation() {
        let mut game = GameState::new();
        game.clear_units();
        let id = game.spawn_definition("vanguard_commander", 0., 0., None);
        let mut unit = game.world.get::<&mut Unit>(id).unwrap();
        unit.position = Vec3::new(0.5, 0.25, 0.);
        unit.last_step = Vec3::new(0.25, -0.25, 0.);
        unit.moved_at = 8;
        assert_eq!(unit.display_position(8, 0.5), Vec3::new(0.375, 0.375, 0.));
        assert_eq!(unit.display_position(8, 1.), unit.position);
        assert_eq!(unit.display_position(9, 0.), unit.position);
        assert_eq!(unit.position, Vec3::new(0.5, 0.25, 0.));
    }

    #[test]
    fn flow_field_holds_a_straight_bearing_across_open_ground() {
        let mut g = GameState::new();
        g.clear_units();
        let start = Vec3::new(-0.624, -0.477, 0.);
        let end = Vec3::new(-0.45, -0.52, 0.);
        let id = g.spawn_definition("vanguard_commander", start.x, start.y, None);
        g.select_at(start.x, start.y);
        g.move_selected(end.x, end.y);
        let order = g.world.get::<&FlowTarget>(id).unwrap().0.clone();
        let heading = (end - start).normalize();
        let mut last = start;
        for _ in 0..180 {
            g.tick();
            let pos = g.world.get::<&Unit>(id).unwrap().position;
            let delta = pos - last;
            if delta.length() > 1e-6 {
                assert!(delta.normalize().dot(heading) > 0.999);
            }
            last = pos;
        }
        assert!(last.distance(end) < 0.035 / g.field_scale);
        assert!(order.field.get().is_none(), "clear movement needs no field");
    }

    #[test]
    fn squad_shares_one_detour_and_forgets_it_when_a_gap_opens() {
        let mut g = GameState::new();
        g.clear_units();
        g.resize_map(96);
        for y in 20..76 {
            g.map.grid[48][y] = false;
        }
        let a = g.spawn_definition("vanguard_infantry", -0.5, 0.1, None);
        let b = g.spawn_definition("vanguard_infantry", -0.5, -0.1, None);
        g.select_area(-0.6, -0.2, -0.4, 0.2);
        g.move_selected(0.5, 0.);
        let order = g.world.get::<&FlowTarget>(a).unwrap().0.clone();
        assert!(std::sync::Arc::ptr_eq(
            &order,
            &g.world.get::<&FlowTarget>(b).unwrap().0
        ));
        assert!(order.field.get().is_none());
        g.tick();
        assert!(order.field.get().is_some());
        g.map.grid[48].fill(true);
        g.invalidate_flow_fields();
        g.tick();
        assert!(
            g.world
                .get::<&FlowTarget>(a)
                .unwrap()
                .0
                .field
                .get()
                .is_none()
        );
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
        g.map.grid = vec![vec![true; MAP_SIZE]; MAP_SIZE];
        g.map.water = vec![vec![false; MAP_SIZE]; MAP_SIZE];
        g.map.occupied = vec![vec![false; MAP_SIZE]; MAP_SIZE];
        g.map.elevation = vec![vec![0.0; MAP_SIZE]; MAP_SIZE];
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
        g.map.grid = vec![vec![true; MAP_SIZE]; MAP_SIZE];
        g.map.water = vec![vec![false; MAP_SIZE]; MAP_SIZE];
        g.map.occupied = vec![vec![false; MAP_SIZE]; MAP_SIZE];
        g.map.elevation = vec![vec![0.0; MAP_SIZE]; MAP_SIZE];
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
            FlowTarget::from(FlowField::new((10, 10), Vec3::new(0.5, 0.5, 0.0), &g.map)),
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
