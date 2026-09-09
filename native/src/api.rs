use flutter_rust_bridge::frb;
use crate::renderer::Renderer;
use crate::game::GameState;
use std::sync::RwLock;
use once_cell::sync::Lazy;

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
        "move" => game.move_selected(x, y),
        "camera_move" => game.move_camera(x, y),
        _ => {}
    }
}

pub fn spawn_unit_aligned(x: f32, y: f32, alliance: u8) {
    let mut game = GAME_STATE.write().unwrap();
    match alliance {
        0 => {
            game.spawn_unit_archetype(crate::game::Faction::Vanguard, crate::game::UnitKind::Infantry, x, y);
        }
        1 => {
            game.spawn_unit_archetype(crate::game::Faction::CrimsonSwarm, crate::game::UnitKind::SwarmInfantry, x, y);
        }
        2 => {
            game.spawn_unit_archetype(crate::game::Faction::ObsidianOrder, crate::game::UnitKind::ObsidianSentinel, x, y);
        }
        3 => {
            game.spawn_unit_archetype(crate::game::Faction::Neutral, crate::game::UnitKind::Mine, x, y);
        }
        4 => {
            game.spawn_unit_archetype(crate::game::Faction::Neutral, crate::game::UnitKind::AetherRift, x, y);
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
    let mut grid = Vec::with_capacity(crate::game::MAP_SIZE * crate::game::MAP_SIZE);
    for x in 0..crate::game::MAP_SIZE {
        for y in 0..crate::game::MAP_SIZE {
            grid.push(game.map.grid[x][y]);
        }
    }
    grid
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
        });
    }
    list
}

pub fn paint_elevation(x: f32, y: f32, radius: f32, amount: f32) {
    let mut game = GAME_STATE.write().unwrap();
    game.paint_elevation(x, y, radius, amount);
}

pub fn get_map_elevation() -> Vec<f32> {
    let game = GAME_STATE.read().unwrap();
    let mut elev = Vec::with_capacity(crate::game::MAP_SIZE * crate::game::MAP_SIZE);
    for x in 0..crate::game::MAP_SIZE {
        for y in 0..crate::game::MAP_SIZE {
            elev.push(game.map.elevation[x][y]);
        }
    }
    elev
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

pub fn load_scenario(scenario_name: String) {
    let mut game = GAME_STATE.write().unwrap();
    match scenario_name.as_str() {
        "Siege of Iron Pass" | "Mission 1: Siege of Iron Pass" => {
            game.load_campaign_mission(0);
        }
        "The Obsidian Spires" | "Mission 2: The Obsidian Spires" => {
            game.load_campaign_mission(1);
        }
        "Convergence at Crucible Vale" | "Mission 3: Convergence at Crucible Vale" => {
            game.load_campaign_mission(2);
        }
        "Skirmish" => {
            game.load_campaign_mission(0);
        }
        "Mining Camp" => {
            game.clear_units();
            game.player_gold = 200;
            game.spawn_unit(-0.5, -0.5, 0);
            game.spawn_unit(-0.5, -0.4, 0);
            game.spawn_unit(0.5, 0.5, 2);
            game.spawn_unit(0.4, 0.6, 2);
            game.spawn_unit(0.6, 0.4, 2);
        }
        _ => {
            game.load_campaign_mission(0);
        }
    }
}

#[frb(sync)]
pub fn save_scene() -> String {
    let game = GAME_STATE.read().unwrap();
    game.save_scene()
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

