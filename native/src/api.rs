use crate::game::GameState;
use crate::renderer::Renderer;
use flutter_rust_bridge::frb;
use once_cell::sync::Lazy;
use std::sync::RwLock;

#[cfg(target_arch = "wasm32")]
unsafe impl Send for Renderer {}
#[cfg(target_arch = "wasm32")]
unsafe impl Sync for Renderer {}

static RENDERER: Lazy<RwLock<Option<Renderer>>> = Lazy::new(|| RwLock::new(None));
static GAME_STATE: Lazy<RwLock<GameState>> = Lazy::new(|| RwLock::new(GameState::new()));

#[frb(init)]
pub fn init_app() {
    flutter_rust_bridge::setup_default_user_utils();
    #[cfg(target_arch = "wasm32")]
    {
        console_error_panic_hook::set_once();
        let _ = console_log::init_with_level(log::Level::Info);
    }
}

pub fn ping_bridge() -> String {
    "Quick-RTS Rust Engine Online".to_string()
}

pub async fn create_renderer(width: u32, height: u32) -> anyhow::Result<()> {
    let renderer = Renderer::new(width, height).await?;
    let mut lock = RENDERER.write().unwrap();
    *lock = Some(renderer);
    Ok(())
}

#[frb(sync)]
pub fn resize_renderer(width: u32, height: u32) -> bool {
    // The FFI frame worker holds a read guard from submission through
    // pixel collection. A viewport change must wait for that whole operation,
    // or a resolve view from the game can be paired with Studio's depth target.
    let mut lock = RENDERER.write().unwrap();
    match lock.as_mut() {
        Some(renderer) => renderer.resize(width, height),
        None => false,
    }
}

pub fn update_game() {
    let mut game = GAME_STATE.write().unwrap();
    game.tick();
}

pub fn handle_input(input_type: String, x: f32, y: f32) {
    log::info!("Input: {} at ({}, {})", input_type, x, y);
    let mut game = GAME_STATE.write().unwrap();
    match input_type.as_str() {
        "spawn" => game.spawn_unit(x, y, 0),
        "select" => game.select_at(x, y),
        // Right-click: hostile under cursor triggers attack, resource triggers
        // collect, open ground triggers move (matches web_api.rs).
        "move" | "attack" => {
            game.order_attack_target(x, y);
        }
        "camera_move" => game.move_camera(x, y),
        _ => {}
    }
}

pub fn spawn_unit_aligned(x: f32, y: f32, alliance: u8) {
    let mut game = GAME_STATE.write().unwrap();
    match alliance {
        0 => {
            game.spawn_unit_archetype(
                crate::game::Faction::Vanguard,
                crate::game::UnitKind::Infantry,
                x,
                y,
            );
        }
        1 => {
            game.spawn_unit_archetype(
                crate::game::Faction::CrimsonSwarm,
                crate::game::UnitKind::SwarmInfantry,
                x,
                y,
            );
        }
        2 => {
            game.spawn_unit_archetype(
                crate::game::Faction::ObsidianOrder,
                crate::game::UnitKind::ObsidianSentinel,
                x,
                y,
            );
        }
        3 => {
            game.spawn_unit_archetype(
                crate::game::Faction::Neutral,
                crate::game::UnitKind::Mine,
                x,
                y,
            );
        }
        4 => {
            game.spawn_unit_archetype(
                crate::game::Faction::Neutral,
                crate::game::UnitKind::AetherRift,
                x,
                y,
            );
        }
        _ => {
            game.spawn_unit(x, y, alliance);
        }
    }
}

pub fn get_player_gold() -> u32 {
    let game = GAME_STATE.read().unwrap();
    game.player_gold
}

pub fn set_player_gold(gold: u32) {
    let mut game = GAME_STATE.write().unwrap();
    game.player_gold = gold;
}

pub fn get_player_aether() -> u32 {
    let game = GAME_STATE.read().unwrap();
    game.player_aether
}

pub fn set_player_aether(aether: u32) {
    let mut game = GAME_STATE.write().unwrap();
    game.player_aether = aether;
}

pub fn select_area(x1: f32, y1: f32, x2: f32, y2: f32) {
    let mut game = GAME_STATE.write().unwrap();
    game.select_area(x1, y1, x2, y2);
}

pub fn clear_units() {
    let mut game = GAME_STATE.write().unwrap();
    game.clear_units();
}

pub fn despawn_selected() {
    let mut game = GAME_STATE.write().unwrap();
    game.despawn_selected();
}

pub fn set_unit_properties(id_bits: u64, speed: f32, r: f32, g: f32, b: f32) {
    let mut game = GAME_STATE.write().unwrap();
    game.set_unit_properties(id_bits, speed, r, g, b);
}

pub fn paint_obstacle(x: f32, y: f32, is_obstacle: bool) {
    let mut game = GAME_STATE.write().unwrap();
    game.paint_obstacle(x, y, is_obstacle);
}

pub fn save_map() -> String {
    let game = GAME_STATE.read().unwrap();
    game.save_map()
}

pub fn load_map(data: String) -> bool {
    let mut game = GAME_STATE.write().unwrap();
    game.load_map(&data)
}

pub fn get_map_grid() -> Vec<bool> {
    let game = GAME_STATE.read().unwrap();
    game.map_grid_row_major()
}

#[derive(Debug, Clone)]
pub struct UnitBridge {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub color_r: f32,
    pub color_g: f32,
    pub color_b: f32,
    pub speed: f32,
    pub is_selected: bool,
    pub hp: f32,
    pub max_hp: f32,
    pub alliance: u8,
    pub gold_remaining: u32,
    pub resource_type: u8,
    pub resource_remaining: u32,
    pub def_id: String,
}

pub fn get_unit_list() -> Vec<UnitBridge> {
    let game = GAME_STATE.read().unwrap();
    let mut list = Vec::new();
    for (id, unit) in game.world.query::<&crate::game::Unit>().iter() {
        let is_selected = game.world.get::<&crate::game::Selected>(id).is_ok();

        let mut hp = 0.0;
        let mut max_hp = 0.0;
        let mut alliance = 2; // neutral default
        if let Ok(stats) = game.world.get::<&crate::game::CombatStats>(id) {
            hp = stats.hp;
            max_hp = stats.max_hp;
            alliance = stats.alliance;
        }

        let mut gold_remaining = 0;
        let mut resource_type = 0;
        let mut resource_remaining = 0;
        if let Ok(res) = game.world.get::<&crate::game::ResourceNode>(id) {
            gold_remaining = res.amount_remaining;
            resource_remaining = res.amount_remaining;
            resource_type = match res.resource_type {
                crate::game::ResourceType::Gold => 1,
                crate::game::ResourceType::Aether => 2,
            };
            alliance = if resource_type == 2 { 4 } else { 3 };
        }

        let def_id = game
            .world
            .get::<&crate::game::DefinitionRef>(id)
            .map(|d| d.0.to_string())
            .unwrap_or_default();

        list.push(UnitBridge {
            id: id.to_bits().get(),
            x: unit.position.x,
            y: unit.position.y,
            color_r: unit.color[0],
            color_g: unit.color[1],
            color_b: unit.color[2],
            speed: unit.speed,
            is_selected,
            hp,
            max_hp,
            alliance,
            gold_remaining,
            resource_type,
            resource_remaining,
            def_id,
        });
    }
    list
}

pub fn paint_elevation(x: f32, y: f32, radius: f32, amount: f32) {
    let mut game = GAME_STATE.write().unwrap();
    game.paint_elevation(x, y, radius, amount);
}

/// Paints (or clears) surface water.
///
/// Part of the bridge contract as of `RTSMAP2`. It existed on `GameState` and in
/// the renderer from the start, but was never exposed, so the water in the five
/// mission files could be seen but not authored -- and now that the format carries
/// a water mask, an author who cannot place it is stuck.
pub fn paint_water(x: f32, y: f32, radius: f32, is_water: bool) {
    let mut game = GAME_STATE.write().unwrap();
    game.paint_water(x, y, radius, is_water);
}

/// The surface-water mask, row-major.
pub fn get_map_water() -> Vec<bool> {
    let game = GAME_STATE.read().unwrap();
    game.map_water_row_major()
}

pub fn get_map_elevation() -> Vec<f32> {
    let game = GAME_STATE.read().unwrap();
    game.map_elevation_row_major()
}

pub fn render_frame() {
    let lock = RENDERER.read().unwrap();
    let game = GAME_STATE.read().unwrap();
    if let Some(renderer) = lock.as_ref() {
        renderer.render(&game);
    }
}

#[frb(sync)]
pub fn get_texture_id() -> u32 {
    let lock = RENDERER.read().unwrap();
    if let Some(renderer) = lock.as_ref() {
        renderer.get_gl_texture_id()
    } else {
        0
    }
}

#[frb(sync)]
pub fn get_simulation_checksum() -> u64 {
    let game = GAME_STATE.read().unwrap();
    game.compute_state_checksum()
}

pub fn render_frame_to_bytes() -> Vec<u8> {
    let lock = RENDERER.read().unwrap();
    let game = GAME_STATE.read().unwrap();
    if let Some(renderer) = lock.as_ref() {
        renderer.render_to_bytes(&game)
    } else {
        vec![]
    }
}

pub fn load_scenario(scenario_name: String) -> bool {
    let mut game = GAME_STATE.write().unwrap();
    match scenario_name.as_str() {
        "Mission 1: Siege of Iron Pass" => {
            game.load_campaign_mission(0);
            true
        }
        "Skirmish" => {
            game.load_campaign_mission(0);
            game.mission = None;
            game.skirmish_ai_enabled = true;
            true
        }
        "Mining Camp" => {
            game.clear_units();
            game.map = crate::game::Map::new();
            game.resize_map(crate::game::MAP_SIZE);
            game.visibility = vec![vec![2; crate::game::MAP_SIZE]; crate::game::MAP_SIZE];
            game.skirmish_ai_enabled = false;
            game.player_gold = 200;
            game.player_aether = 0;
            game.spawn_unit(-0.5, -0.5, 0);
            game.spawn_unit(-0.5, -0.4, 0);
            game.spawn_unit(0.5, 0.5, 2);
            game.spawn_unit(0.4, 0.6, 2);
            game.spawn_unit(0.6, 0.4, 2);
            true
        }
        other => {
            // Silently substituting a mission for an unknown name makes the
            // caller believe it loaded something it did not.
            log::error!("load_scenario: unknown scenario {:?}", other);
            false
        }
    }
}

/// Migrates a `.rtsmap` or `.rtsmission` payload to the current version.
///
/// Returns JSON `{"ok":true,"data":...}` or `{"ok":false,"error":...}`. A
/// result type rather than a bare string so an empty output cannot be confused
/// with a successful migration that produced nothing.
#[frb(sync)]
pub fn migrate_payload(json_str: String, path: String) -> String {
    let result = crate::migrations::migrate_auto(&json_str, &path);
    crate::migrations::report(&result, &path);
    migration_reply(result)
}

/// Returns and clears the engine's structured diagnostics log as a JSON array.
///
/// Drained rather than snapshotted so the same warning cannot be replayed on
/// every poll.
/// Per-cell terrain colours as a flat JSON array of RGB triplets.
///
/// The minimap used to carry its own copy of the terrain palette, in Dart, with
/// four hardcoded elevation bands. Two palettes in two languages is a thing that
/// does not stay in step, and the symptom is a minimap that quietly lies about
/// the map -- which is the one job a minimap has. This is the same numbers the
/// battlefield is drawn with.
#[frb(sync)]
pub fn appearance_grid_json() -> String {
    GAME_STATE.read().unwrap().appearance_grid_json()
}

#[frb(sync)]
pub fn drain_diagnostics() -> String {
    crate::diagnostics::drain_json()
}

#[frb(sync)]
pub fn save_scene() -> String {
    let game = GAME_STATE.read().unwrap();
    game.save_scene()
}

fn migration_reply(result: Result<String, crate::migrations::MigrationError>) -> String {
    match result {
        Ok(data) => serde_json::json!({ "ok": true, "data": data }).to_string(),
        Err(e) => serde_json::json!({ "ok": false, "error": e.to_string() }).to_string(),
    }
}

#[frb(sync)]
pub fn load_scene(json_str: String) -> bool {
    let mut game = GAME_STATE.write().unwrap();
    game.load_scene(&json_str)
}

#[frb(sync)]
pub fn load_campaign_mission(mission_index: u32) -> bool {
    let mut game = GAME_STATE.write().unwrap();
    game.load_campaign_mission(mission_index as usize);
    true
}

#[frb(sync)]
pub fn get_game_status() -> String {
    let game = GAME_STATE.read().unwrap();
    match game.check_game_status() {
        crate::game::GameStatus::Playing => "PLAYING".to_string(),
        crate::game::GameStatus::Victory => "VICTORY".to_string(),
        crate::game::GameStatus::Defeat => "DEFEAT".to_string(),
    }
}

#[frb(sync)]
pub fn save_snapshot() -> Vec<u8> {
    let game = GAME_STATE.read().unwrap();
    game.save_snapshot()
}

#[frb(sync)]
pub fn restore_snapshot(data: Vec<u8>) -> bool {
    let mut game = GAME_STATE.write().unwrap();
    game.restore_snapshot(&data)
}

// ---------------------------------------------------------------------------
// Slice 4 — economy surface.
//
// Both bridges expose the same commands in the same order. `binding_parity.rs`
// fails the build if they drift apart, which is the only reason the browser
// build can be trusted to behave like the desktop one.
// ---------------------------------------------------------------------------

/// A buildable option as the UI needs to show it.
#[frb(sync)]
pub struct ProductionOption {
    pub def_id: String,
    pub name: String,
    pub cost_gold: u32,
    pub cost_aether: u32,
    pub supply: u32,
    pub build_time: f32,
}

#[frb(sync)]
pub struct SupplyState {
    pub cap: u32,
    pub used: u32,
    pub remaining: u32,
}

#[frb(sync)]
pub struct QueueEntry {
    pub def_id: String,
    pub name: String,
    pub remaining: f32,
    pub build_time: f32,
}

#[frb(sync)]
pub struct BuildingState {
    pub entity_bits: u64,
    pub def_id: String,
    pub name: String,
    pub queued: Vec<QueueEntry>,
    pub progress: f32,
    pub rally_x: Option<f32>,
    pub rally_y: Option<f32>,
    pub hp: f32,
    pub max_hp: f32,
}

#[frb(sync)]
pub struct Placeability {
    pub allowed: bool,
    pub reason: String,
    pub cost_gold: u32,
    pub cost_aether: u32,
}

/// What a building can train right now.
#[frb(sync)]
pub fn get_production_options(building_bits: u64) -> Vec<ProductionOption> {
    let game = GAME_STATE.read().unwrap();
    let Some(entity) = hecs::Entity::from_bits(building_bits) else {
        return Vec::new();
    };
    let Some(def_id) = game
        .world
        .get::<&crate::economy::Building>(entity)
        .ok()
        .map(|b| b.def_id)
    else {
        return Vec::new();
    };

    crate::content::content()
        .produces(def_id)
        .into_iter()
        .filter(|def| !game.theater.tech.contains(&def.id.as_str()))
        .map(|d| ProductionOption {
            def_id: d.id.clone(),
            name: d.name.clone(),
            cost_gold: d.cost_gold,
            cost_aether: d.cost_aether,
            supply: d.supply,
            build_time: d.build_time,
        })
        .collect()
}

#[frb(sync)]
pub fn get_supply_state() -> SupplyState {
    let game = GAME_STATE.read().unwrap();
    SupplyState {
        cap: game.supply_cap(),
        used: game.supply_used(),
        remaining: game.supply_remaining(),
    }
}

/// Queue a unit. Returns a refusal reason string, empty on success, so the UI
/// can explain the click rather than failing silently.
#[frb(sync)]
pub fn queue_production(building_bits: u64, def_id: String) -> String {
    let mut game = GAME_STATE.write().unwrap();
    let Some(entity) = hecs::Entity::from_bits(building_bits) else {
        return "no such building".to_string();
    };
    match game.queue_production(entity, &def_id) {
        crate::economy::ProductionRequest::Accepted => String::new(),
        crate::economy::ProductionRequest::Refused(e) => e.as_str().to_string(),
    }
}

#[frb(sync)]
pub fn cancel_production(building_bits: u64) -> bool {
    let mut game = GAME_STATE.write().unwrap();
    let Some(entity) = hecs::Entity::from_bits(building_bits) else {
        return false;
    };
    game.cancel_production(entity).is_accepted()
}

#[frb(sync)]
pub fn set_rally_point(building_bits: u64, x: f32, y: f32) -> bool {
    let mut game = GAME_STATE.write().unwrap();
    let Some(entity) = hecs::Entity::from_bits(building_bits) else {
        return false;
    };
    game.set_rally_point(entity, x, y).is_accepted()
}

#[frb(sync)]
pub fn get_buildings() -> Vec<BuildingState> {
    let game = GAME_STATE.read().unwrap();
    let mut out = Vec::new();
    for (entity, building) in game.world.query::<&crate::economy::Building>().iter() {
        let Some(unit) = game.world.get::<&crate::game::Unit>(entity).ok() else {
            continue;
        };
        let Some((hp, max_hp)) = game
            .world
            .get::<&crate::game::CombatStats>(entity)
            .ok()
            .filter(|s| s.alliance == crate::game::PLAYER_ALLIANCE)
            .map(|s| (s.hp, s.max_hp))
        else {
            continue;
        };
        let table = crate::content::content();
        out.push(BuildingState {
            entity_bits: entity.to_bits().get(),
            def_id: building.def_id.to_string(),
            name: {
                let name = table
                    .get(building.def_id)
                    .map(|d| d.name.clone())
                    .unwrap_or_default();
                if let Ok(c) = game.world.get::<&crate::world::Construction>(entity) {
                    format!("{} · {:.0}s", name, c.remaining.ceil())
                } else {
                    name
                }
            },
            queued: building
                .queue
                .iter()
                .map(|q| QueueEntry {
                    def_id: q.def_id.to_string(),
                    name: table
                        .get(q.def_id)
                        .map(|d| d.name.clone())
                        .unwrap_or_else(|| q.def_id.to_string()),
                    remaining: q.remaining,
                    build_time: table.get(q.def_id).map(|d| d.build_time).unwrap_or(0.0),
                })
                .collect(),
            progress: building.build_progress,
            rally_x: building.rally.map(|p| p.x),
            rally_y: building.rally.map(|p| p.y),
            hp,
            max_hp,
        });
        let _ = unit;
    }
    out
}

/// Can this structure be placed here, and why not?
#[frb(sync)]
pub fn check_structure_placement(def_id: String, x: f32, y: f32) -> Placeability {
    let game = GAME_STATE.read().unwrap();
    let table = crate::content::content();
    let Some(def) = table.get(&def_id) else {
        return Placeability {
            allowed: false,
            reason: "unknown structure".to_string(),
            cost_gold: 0,
            cost_aether: 0,
        };
    };
    let (allowed, reason) = if !def.is_structure() {
        (false, "not a structure".to_string())
    } else if game.player_gold < def.cost_gold {
        (
            false,
            crate::economy::ProductionError::InsufficientGold
                .as_str()
                .to_string(),
        )
    } else if game.player_aether < def.cost_aether {
        (
            false,
            crate::economy::ProductionError::InsufficientAether
                .as_str()
                .to_string(),
        )
    } else if !game.can_place_at(def, x, y) {
        (
            false,
            crate::economy::ProductionError::BlockedTerrain
                .as_str()
                .to_string(),
        )
    } else {
        (true, game.placement_hint(&def_id, x, y).to_string())
    };
    Placeability {
        allowed,
        reason,
        cost_gold: def.cost_gold,
        cost_aether: def.cost_aether,
    }
}

#[frb(sync)]
pub fn place_structure(def_id: String, x: f32, y: f32) -> String {
    let mut game = GAME_STATE.write().unwrap();
    match game.place_structure(&def_id, x, y) {
        crate::economy::ProductionRequest::Accepted => String::new(),
        crate::economy::ProductionRequest::Refused(e) => e.as_str().to_string(),
    }
}

#[frb(sync)]
pub fn demolish_building(building_bits: u64) -> bool {
    let mut game = GAME_STATE.write().unwrap();
    let Some(entity) = hecs::Entity::from_bits(building_bits) else {
        return false;
    };
    game.demolish_building(entity)
}

/// Structures the player can currently afford to build.
#[frb(sync)]
pub fn get_buildable_structures() -> Vec<ProductionOption> {
    let _game = GAME_STATE.read().unwrap();
    crate::content::content()
        .all()
        .iter()
        .filter(|d| d.is_structure() && d.faction == crate::content::FactionId::Vanguard)
        .filter(|d| d.cost_gold > 0)
        .map(|d| ProductionOption {
            def_id: d.id.clone(),
            name: d.name.clone(),
            cost_gold: d.cost_gold,
            cost_aether: d.cost_aether,
            supply: d.supply_provided,
            build_time: d.build_time,
        })
        .collect()
}

#[frb(sync)]
pub fn assign_worker_to_node(worker_bits: u64, node_bits: u64) -> bool {
    let mut game = GAME_STATE.write().unwrap();
    let (Some(worker), Some(node)) = (
        hecs::Entity::from_bits(worker_bits),
        hecs::Entity::from_bits(node_bits),
    ) else {
        return false;
    };
    game.assign_worker_to_node(worker, node)
}
// ---------------------------------------------------------------------------
// Slice 5 — camera, orders, selection.
//
// The camera lives in Rust; Dart mirrors the value the engine returns, so the
// two cannot drift. Orders and selection modifiers return how many units they
// touched, which is what the status bar reports back to the player.
// ---------------------------------------------------------------------------

#[frb(sync)]
pub struct CameraState {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
    /// Half the visible world extent. Everything else derives from this.
    pub half_extent: f32,
}

fn camera_out(c: crate::game::Camera) -> CameraState {
    CameraState {
        x: c.pos.x,
        y: c.pos.y,
        zoom: c.zoom,
        half_extent: c.half_extent(),
    }
}

#[frb(sync)]
pub fn get_camera() -> CameraState {
    camera_out(GAME_STATE.read().unwrap().camera_view())
}

/// The single mutator. The engine clamps, and the caller adopts the result.
#[frb(sync)]
pub fn set_camera(x: f32, y: f32, zoom: f32) -> CameraState {
    camera_out(GAME_STATE.write().unwrap().set_camera(x, y, zoom))
}

#[frb(sync)]
pub fn pan_camera(dx: f32, dy: f32) -> CameraState {
    camera_out(GAME_STATE.write().unwrap().pan_camera(dx, dy))
}

/// Zoom toward a world point (the cursor), so the point under the pointer
/// stays put.
#[frb(sync)]
pub fn zoom_camera(factor: f32, focus_x: f32, focus_y: f32) -> CameraState {
    camera_out(
        GAME_STATE
            .write()
            .unwrap()
            .zoom_camera(factor, glam::Vec3::new(focus_x, focus_y, 0.0)),
    )
}

/// Frame a world point at a zoom level. Used by minimap clicks and by
/// "jump to my base".
#[frb(sync)]
pub fn focus_camera(x: f32, y: f32, zoom: f32) -> CameraState {
    camera_out(GAME_STATE.write().unwrap().set_camera(x, y, zoom))
}

#[frb(sync)]
pub fn order_stop() -> usize {
    GAME_STATE.write().unwrap().order_stop()
}

#[frb(sync)]
pub fn order_hold() -> usize {
    GAME_STATE.write().unwrap().order_hold()
}

#[frb(sync)]
pub fn order_attack_move(x: f32, y: f32) -> usize {
    GAME_STATE.write().unwrap().order_attack_move(x, y)
}

#[frb(sync)]
pub fn select_add_at(x: f32, y: f32) {
    GAME_STATE.write().unwrap().select_add_at(x, y);
}

#[frb(sync)]
pub fn select_remove_at(x: f32, y: f32) {
    GAME_STATE.write().unwrap().select_remove_at(x, y);
}

#[frb(sync)]
pub fn select_add_area(x1: f32, y1: f32, x2: f32, y2: f32) {
    GAME_STATE.write().unwrap().select_add_area(x1, y1, x2, y2);
}

#[frb(sync)]
pub fn select_same_type_at(x: f32, y: f32) {
    GAME_STATE.write().unwrap().select_same_type_at(x, y);
}

#[frb(sync)]
pub fn clear_selection() {
    GAME_STATE.write().unwrap().clear_selection();
}

/// Stance of each selected unit, for the command card.
#[frb(sync)]
pub fn selected_stances_json() -> String {
    let game = GAME_STATE.read().unwrap();
    let out: Vec<serde_json::Value> = game
        .world
        .query::<(&crate::game::Selected, &crate::game::UnitStance)>()
        .iter()
        .map(|(id, (_sel, stance))| {
            serde_json::json!({
                "id": id.to_bits().get(),
                "stance": stance.0.as_str(),
            })
        })
        .collect();
    serde_json::to_string(&out).unwrap_or_else(|_| "[]".to_string())
}
// ---------------------------------------------------------------------------
// Slice 6 — missions.
//
// The catalogue is data; this is a read surface over it plus the commands the
// briefing screen needs. `getMissionListJson` is the only call the campaign
// screen makes before anything is loaded.
// ---------------------------------------------------------------------------

#[frb(sync)]
pub struct ObjectiveState {
    pub label: String,
    pub complete: bool,
    /// 0..1 where meaningful; 0 for objectives with no duration.
    pub fraction: f32,
    pub detail: String,
}

#[frb(sync)]
pub fn get_mission_list_json() -> String {
    let catalogue = crate::missions::catalogue();
    let out: Vec<serde_json::Value> = catalogue
        .all()
        .iter()
        .enumerate()
        .map(|(index, m)| {
            serde_json::json!({
                "index": index,
                "id": m.id,
                "name": m.name,
                "summary": m.summary,
                "briefing": m.briefing,
                "debriefing": m.debriefing,
                "recon": m.world.recon,
                "objectives": m.objectives.iter()
                    .map(crate::missions::objective_label)
                    .collect::<Vec<String>>(),
                "seconds": crate::missions::objective_seconds(m),
                "requires": m.requires.clone(),
                "theme": m.terrain.theme.as_str(),
                "region": m.terrain.theme.display_name(),
                "fieldScale": m.field_scale,
                "operations": m.objectives.iter().filter_map(|o| o.operation().map(|op| (crate::missions::objective_label(o),op))).collect::<std::collections::BTreeMap<_,_>>(),
            })
        })
        .collect();
    serde_json::to_string(&out).unwrap_or_else(|_| "[]".to_string())
}

/// Load a mission by index and report what it wants the player to do.
#[frb(sync)]
pub fn load_mission(index: u32) -> String {
    let mut game = GAME_STATE.write().unwrap();
    if !game.load_campaign_mission(index as usize) {
        return json_err("could not load mission");
    }
    serde_json::json!({
        "id": game.mission.as_ref().map(|m| m.mission_id.clone()).unwrap_or_default(),
        "objectives": objectives_json(&game),
    })
    .to_string()
}

fn objectives_json(game: &GameState) -> Vec<serde_json::Value> {
    game.mission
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
                        "stakes": rt.active_file.as_ref().and_then(|m|m.world.stakes.get(&p.label)),
                        "reaction": rt.active_file.as_ref().and_then(|m|m.world.reactions.get(&p.label)),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Live objective state for the HUD.
#[frb(sync)]
pub fn get_objectives_json() -> String {
    let game = GAME_STATE.read().unwrap();
    serde_json::to_string(&objectives_json(&game)).unwrap_or_else(|_| "[]".to_string())
}

/// A `message` trigger's text, consumed once by the HUD.
#[frb(sync)]
pub fn take_mission_message() -> String {
    let mut game = GAME_STATE.write().unwrap();
    let Some(rt) = game.mission.as_mut() else {
        return String::new();
    };
    rt.last_message.take().unwrap_or_default()
}

fn json_err(msg: &str) -> String {
    serde_json::json!({ "error": msg }).to_string()
}

// ---------------------------------------------------------------------------
// Authoring & Publishing Platform API — custom units, missions, campaigns.
// ---------------------------------------------------------------------------

/// Spawn any built-in or user-authored unit/structure/resource by definition ID.
/// Returns empty string on success, or an error message.
#[frb(sync)]
pub fn spawn_unit_by_def_id(def_id: String, x: f32, y: f32) -> String {
    let mut game = GAME_STATE.write().unwrap();
    match game.spawn_by_def_id(&def_id, x, y) {
        Ok(_) => String::new(),
        Err(e) => e,
    }
}

/// Editor-mode click selection: selects any entity regardless of faction.
#[frb(sync)]
pub fn select_any_at(x: f32, y: f32) {
    GAME_STATE.write().unwrap().select_any_at(x, y);
}

/// Editor-mode box selection: selects all entities in the rectangle.
#[frb(sync)]
pub fn select_any_area(x1: f32, y1: f32, x2: f32, y2: f32) {
    GAME_STATE.write().unwrap().select_any_area(x1, y1, x2, y2);
}

/// Returns the full active unit definitions and production rules as JSON.
#[frb(sync)]
pub fn get_content_json() -> String {
    crate::content::content_json()
}

/// Create or update a unit definition in the live registry. Returns `""` on ok.
#[frb(sync)]
pub fn upsert_unit_definition_json(unit_json: String) -> String {
    match crate::content::upsert_unit_json(&unit_json) {
        Ok(()) => String::new(),
        Err(e) => e,
    }
}

/// Delete a custom unit definition. Returns `""` on ok.
#[frb(sync)]
pub fn delete_unit_definition(def_id: String) -> String {
    match crate::content::delete_unit_by_id(&def_id) {
        Ok(()) => String::new(),
        Err(e) => e,
    }
}

/// Replace the production rule table. Returns `""` on ok.
#[frb(sync)]
pub fn set_production_rules_json(rules_json: String) -> String {
    match crate::content::set_production_rules_json(&rules_json) {
        Ok(()) => String::new(),
        Err(e) => e,
    }
}

/// Restore built-in unit definitions and production rules.
#[frb(sync)]
pub fn reset_content_defaults() {
    crate::content::reset_content_defaults();
}

/// Capture the current battlefield and merge it with authored mission metadata
/// into a validated `RTSMISSION1` JSON document.
#[frb(sync)]
pub fn export_current_mission_json(meta_json: String) -> String {
    let meta: crate::missions::MissionExportMeta = match serde_json::from_str(&meta_json) {
        Ok(m) => m,
        Err(e) => {
            return serde_json::json!({ "ok": false, "error": format!("invalid mission metadata: {e}") })
                .to_string();
        }
    };
    let mission = GAME_STATE.read().unwrap().export_current_mission(meta);
    if let Err(e) = crate::missions::validate(&mission) {
        return serde_json::json!({ "ok": false, "error": e.to_string() }).to_string();
    }
    match serde_json::to_string_pretty(&mission) {
        Ok(data) => serde_json::json!({ "ok": true, "data": data }).to_string(),
        Err(e) => serde_json::json!({ "ok": false, "error": e.to_string() }).to_string(),
    }
}

/// Validate and immediately load a `RTSMISSION1` document for live playtest.
#[frb(sync)]
pub fn playtest_mission_json(mission_json: String) -> String {
    let mission = match crate::missions::validate_mission_str(&mission_json) {
        Ok(m) => m,
        Err(e) => {
            return serde_json::json!({ "ok": false, "error": e.to_string() }).to_string();
        }
    };
    let mut game = GAME_STATE.write().unwrap();
    if let Err(e) = game.load_mission_file(&mission) {
        return serde_json::json!({ "ok": false, "error": e }).to_string();
    }
    serde_json::json!({
        "ok": true,
        "id": mission.id,
        "name": mission.name,
        "objectives": objectives_json(&game),
    })
    .to_string()
}

/// Validate and install a self-contained `.rtscampaign` (`RTSCAMP1`) bundle.
/// Returns `""` on success, or an actionable validation error.
#[frb(sync)]
pub fn install_campaign_json(campaign_json: String) -> String {
    let pkg: crate::missions::CampaignPackage = match serde_json::from_str(&campaign_json) {
        Ok(p) => p,
        Err(e) => return format!("invalid campaign bundle JSON: {e}"),
    };
    match crate::missions::catalogue().install_campaign_package(pkg) {
        Ok(()) => String::new(),
        Err(e) => e.to_string(),
    }
}

/// Unload any custom campaign and return to the built-in showcase campaign.
#[frb(sync)]
pub fn reset_campaign_to_default() {
    crate::missions::catalogue().clear_custom_campaign();
}

/// Metadata for the active campaign (built-in or custom).
#[frb(sync)]
pub fn get_active_campaign_meta_json() -> String {
    crate::missions::catalogue().active_campaign_meta_json()
}

/// Battlefield objective markers (hold zones, reach/escort beacons) as JSON.
#[frb(sync)]
pub fn get_mission_markers_json() -> String {
    GAME_STATE.read().unwrap().active_mission_markers_json()
}

/// Returns the full `RTSMISSION1` JSON for mission at `index`, or empty string.
#[frb(sync)]
pub fn get_mission_document_json(index: u32) -> String {
    let all = crate::missions::catalogue().all();
    match all.get(index as usize) {
        Some(m) => serde_json::to_string_pretty(m).unwrap_or_default(),
        None => String::new(),
    }
}

/// Drains queued simulation audio cues (`weapon_fire`, `unit_death`, orders,
/// construction, radio messages) as a JSON array for the Flutter audio layer.
#[frb(sync)]
pub fn drain_audio_events_json() -> String {
    GAME_STATE.write().unwrap().drain_audio_events_json()
}

/// Enable or disable Fog of War vision masking (Game Mode vs Studio Editor).
#[frb(sync)]
pub fn set_fog_of_war(enabled: bool) {
    GAME_STATE.write().unwrap().set_fog_of_war(enabled);
}

/// Every livery the game ships with and what each side is wearing now:
/// `{"book": [...], "worn": [player, swarm, obsidian]}`.
#[frb(sync)]
pub fn get_liveries_json() -> String {
    GAME_STATE.read().unwrap().liveries_json()
}

/// Dress a side in a livery, built in or made up. Returns an empty string, or
/// what was wrong with it, in which case the side keeps what it had on.
#[frb(sync)]
pub fn set_livery(side: u8, livery_json: String) -> String {
    match GAME_STATE.write().unwrap().set_livery(side, &livery_json) {
        Ok(()) => String::new(),
        Err(e) => e,
    }
}

/// Row-major 96x96 player vision grid (`0` unexplored, `1` explored, `2` active).
#[frb(sync)]
pub fn get_visibility_grid() -> Vec<u8> {
    GAME_STATE.read().unwrap().visibility_grid_bytes()
}

/// Enable or disable the autonomous Skirmish AI wave director.
#[frb(sync)]
pub fn set_skirmish_ai(enabled: bool) {
    GAME_STATE.write().unwrap().skirmish_ai_enabled = enabled;
}

/// Most recent battlefield alert position (`{"x":..,"y":..}`) or empty string.
#[frb(sync)]
pub fn get_last_alert_json() -> String {
    GAME_STATE.read().unwrap().last_alert_json()
}

/// Select live player-owned entities matching a JSON array of decimal u64 IDs.
/// Used by RTS Control Groups (`1..9`).
#[frb(sync)]
pub fn select_entity_ids_json(ids_json: String) -> u32 {
    let raw: Vec<String> = serde_json::from_str(&ids_json).unwrap_or_default();
    let ids: Vec<u64> = raw
        .iter()
        .filter_map(|s| {
            if let Some(hex) = s.strip_prefix("0x") {
                u64::from_str_radix(hex, 16).ok()
            } else {
                s.parse::<u64>().ok()
            }
        })
        .collect();
    GAME_STATE.write().unwrap().select_entity_ids(&ids) as u32
}
