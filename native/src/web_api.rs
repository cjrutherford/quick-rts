//! wasm-bindgen facade for the browser target.
//!
//! # Why this exists instead of the FRB bridge
//!
//! `flutter_rust_bridge` 2.x unconditionally constructs a Web Worker pool on
//! wasm and `postMessage`s the Wasm `Memory` to each worker. That requires a
//! `SharedArrayBuffer`-backed memory, so the module must link with
//! `--shared-memory`, which needs atomics. Rust's prebuilt
//! `wasm32-unknown-unknown` standard library is not built with atomics, so the
//! link fails:
//!
//! ```text
//! rust-lld: error: --shared-memory is disallowed by std-...rcgu.o because it
//! was not compiled with 'atomics' or 'bulk-memory' features
//! ```
//!
//! The alternative is a nightly toolchain with `-Z build-std`, which is a poor
//! trade for a desktop-first project. This module therefore exposes the same
//! operations as `api.rs` directly through wasm-bindgen, on stable Rust, with
//! no cross-origin isolation requirement.
//!
//! The Dart side implements `RustLibApi` against these exports
//! (`app/lib/src/engine/web_engine.dart`), so `app/lib/main.dart` is identical
//! on both targets.
//!
//! **Keep this file's export list in step with `api.rs`.** `api.rs` is the
//! desktop surface; this is the browser surface. They must not drift.

use crate::game::{
    CombatStats, Faction, GameState, ResourceNode, ResourceType, Selected, Unit, UnitKind,
};
use once_cell::sync::Lazy;
use std::sync::RwLock;
use wasm_bindgen::prelude::*;

static GAME_STATE: Lazy<RwLock<GameState>> = Lazy::new(|| RwLock::new(GameState::new()));

/// Installs the browser-side panic hook. Called once from Dart at start-up.
#[wasm_bindgen(js_name = initApp)]
pub fn init_app() {
    console_error_panic_hook::set_once();
    let _ = console_log::init_with_level(log::Level::Info);
}

#[wasm_bindgen(js_name = pingBridge)]
pub fn ping_bridge() -> String {
    "Quick-RTS Rust Engine Online (wasm)".to_string()
}

// --- simulation ------------------------------------------------------------

#[wasm_bindgen(js_name = updateGame)]
pub fn update_game() {
    GAME_STATE.write().unwrap().tick();
}

#[wasm_bindgen(js_name = handleInput)]
pub fn handle_input(input_type: String, x: f32, y: f32) {
    let mut game = GAME_STATE.write().unwrap();
    match input_type.as_str() {
        "spawn" => game.spawn_unit(x, y, 0),
        "select" => game.select_at(x, y),
        // Right-click. A hostile under the cursor is an attack; anything else is
        // a move, and `move_selected` sniffs for a resource node.
        "move" => {
            game.order_attack_target(x, y);
        }
        "attack" => {
            game.order_attack_target(x, y);
        }
        "camera_move" => game.move_camera(x, y),
        _ => log::warn!("handle_input: unknown input type {:?}", input_type),
    }
}

#[wasm_bindgen(js_name = spawnUnitAligned)]
pub fn spawn_unit_aligned(x: f32, y: f32, alliance: u8) {
    let mut game = GAME_STATE.write().unwrap();
    match alliance {
        0 => {
            game.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, x, y);
        }
        1 => {
            game.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, x, y);
        }
        2 => {
            game.spawn_unit_archetype(Faction::ObsidianOrder, UnitKind::ObsidianSentinel, x, y);
        }
        3 => {
            game.spawn_unit_archetype(Faction::Neutral, UnitKind::Mine, x, y);
        }
        4 => {
            game.spawn_unit_archetype(Faction::Neutral, UnitKind::AetherRift, x, y);
        }
        _ => game.spawn_unit(x, y, alliance),
    }
}

#[wasm_bindgen(js_name = selectArea)]
pub fn select_area(x1: f32, y1: f32, x2: f32, y2: f32) {
    GAME_STATE.write().unwrap().select_area(x1, y1, x2, y2);
}

#[wasm_bindgen(js_name = clearUnits)]
pub fn clear_units() {
    GAME_STATE.write().unwrap().clear_units();
}

#[wasm_bindgen(js_name = despawnSelected)]
pub fn despawn_selected() {
    GAME_STATE.write().unwrap().despawn_selected();
}

/// Entity ids are 64-bit, which JavaScript cannot represent exactly, so the id
/// is passed as two 32-bit halves rather than losing precision in a double.
#[wasm_bindgen(js_name = setUnitProperties)]
pub fn set_unit_properties(id_lo: u32, id_hi: u32, speed: f32, r: f32, g: f32, b: f32) {
    let id_bits = ((id_hi as u64) << 32) | id_lo as u64;
    GAME_STATE
        .write()
        .unwrap()
        .set_unit_properties(id_bits, speed, r, g, b);
}

#[wasm_bindgen(js_name = getPlayerGold)]
pub fn get_player_gold() -> u32 {
    GAME_STATE.read().unwrap().player_gold
}

#[wasm_bindgen(js_name = setPlayerGold)]
pub fn set_player_gold(gold: u32) {
    GAME_STATE.write().unwrap().player_gold = gold;
}

#[wasm_bindgen(js_name = getPlayerAether)]
pub fn get_player_aether() -> u32 {
    GAME_STATE.read().unwrap().player_aether
}

#[wasm_bindgen(js_name = setPlayerAether)]
pub fn set_player_aether(aether: u32) {
    GAME_STATE.write().unwrap().player_aether = aether;
}

#[wasm_bindgen(js_name = getGameStatus)]
pub fn get_game_status() -> String {
    match GAME_STATE.read().unwrap().check_game_status() {
        GameStatus_::Playing => "PLAYING".to_string(),
        GameStatus_::Victory => "VICTORY".to_string(),
        GameStatus_::Defeat => "DEFEAT".to_string(),
    }
}

use crate::game::GameStatus as GameStatus_;

// --- map -------------------------------------------------------------------

#[wasm_bindgen(js_name = paintObstacle)]
pub fn paint_obstacle(x: f32, y: f32, is_obstacle: bool) {
    GAME_STATE
        .write()
        .unwrap()
        .paint_obstacle(x, y, is_obstacle);
}

#[wasm_bindgen(js_name = paintWater)]
pub fn paint_water(x: f32, y: f32, radius: f32, is_water: bool) {
    GAME_STATE
        .write()
        .unwrap()
        .paint_water(x, y, radius, is_water);
}

/// The water mask as 0/1 bytes.
///
/// Not `Vec<bool>`: wasm-bindgen has no `bool` vector representation, and this
/// compiles to a 400-byte array either way. The Dart side reads it into
/// `List<bool>`.
#[wasm_bindgen(js_name = getMapWater)]
pub fn get_map_water() -> Vec<u8> {
    GAME_STATE
        .read()
        .unwrap()
        .map_water_row_major()
        .into_iter()
        .map(|w| u8::from(w))
        .collect()
}

#[wasm_bindgen(js_name = paintElevation)]
pub fn paint_elevation(x: f32, y: f32, radius: f32, amount: f32) {
    GAME_STATE
        .write()
        .unwrap()
        .paint_elevation(x, y, radius, amount);
}

/// Walkability as a byte per cell (0 or 1), row-major. Mirrors
/// `GameState::map_grid_row_major`.
#[wasm_bindgen(js_name = getMapGrid)]
pub fn get_map_grid() -> Vec<u8> {
    GAME_STATE
        .read()
        .unwrap()
        .map_grid_row_major()
        .into_iter()
        .map(|w| u8::from(w))
        .collect()
}

/// Elevation as one f32 per cell, row-major.
#[wasm_bindgen(js_name = getMapElevation)]
pub fn get_map_elevation() -> Vec<f32> {
    GAME_STATE.read().unwrap().map_elevation_row_major()
}

#[wasm_bindgen(js_name = saveMap)]
pub fn save_map() -> String {
    GAME_STATE.read().unwrap().save_map()
}

#[wasm_bindgen(js_name = loadMap)]
pub fn load_map(data: String) -> bool {
    GAME_STATE.write().unwrap().load_map(&data)
}

// --- content ---------------------------------------------------------------

#[wasm_bindgen(js_name = loadScenario)]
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
            log::error!("load_scenario: unknown scenario {:?}", other);
            false
        }
    }
}

#[wasm_bindgen(js_name = loadCampaignMission)]
pub fn load_campaign_mission(mission_index: u32) -> bool {
    GAME_STATE
        .write()
        .unwrap()
        .load_campaign_mission(mission_index as usize)
}

/// Per-cell terrain colours. Mirrors `api::appearance_grid_json` so the two
/// bindings stay interchangeable and the Dart minimap works on both.
#[wasm_bindgen(js_name = appearanceGridJson)]
pub fn appearance_grid_json() -> String {
    GAME_STATE.read().unwrap().appearance_grid_json()
}

/// Returns and clears the engine's structured diagnostics log as a JSON array.
/// Mirrors `api::drain_diagnostics` so the two bindings stay interchangeable.
/// Migrates a payload to the current format. Mirrors `api::migrate_payload`.
#[wasm_bindgen(js_name = migratePayload)]
pub fn migrate_payload(json_str: String, path: String) -> String {
    let result = crate::migrations::migrate_auto(&json_str, &path);
    crate::migrations::report(&result, &path);
    match result {
        Ok(data) => serde_json::json!({ "ok": true, "data": data }).to_string(),
        Err(e) => serde_json::json!({ "ok": false, "error": e.to_string() }).to_string(),
    }
}

#[wasm_bindgen(js_name = drainDiagnostics)]
pub fn drain_diagnostics() -> String {
    crate::diagnostics::drain_json()
}

#[wasm_bindgen(js_name = saveScene)]
pub fn save_scene() -> String {
    GAME_STATE.read().unwrap().save_scene()
}

#[wasm_bindgen(js_name = loadScene)]
pub fn load_scene(json_str: String) -> bool {
    GAME_STATE.write().unwrap().load_scene(&json_str)
}

#[wasm_bindgen(js_name = saveSnapshot)]
pub fn save_snapshot() -> Vec<u8> {
    GAME_STATE.read().unwrap().save_snapshot()
}

#[wasm_bindgen(js_name = restoreSnapshot)]
pub fn restore_snapshot(data: Vec<u8>) -> bool {
    GAME_STATE.write().unwrap().restore_snapshot(&data)
}

// --- queries ---------------------------------------------------------------

/// Checksum as a 16-digit hex string. JavaScript cannot hold a u64 exactly, and
/// a hex string keeps the value exact on both sides without BigInt plumbing.
#[wasm_bindgen(js_name = getSimulationChecksumHex)]
pub fn get_simulation_checksum_hex() -> String {
    format!(
        "{:016X}",
        GAME_STATE.read().unwrap().compute_state_checksum()
    )
}

/// Unit list as JSON. The volume is tiny (tens of units) and runs at 60 Hz, so
/// a single JSON document is both simpler and fast enough; grid and elevation
/// use typed arrays because they carry 400 elements each.
#[wasm_bindgen(js_name = getUnitListJson)]
pub fn get_unit_list_json() -> String {
    unit_list_at(&GAME_STATE.read().unwrap(), 1.0)
}

fn unit_list_at(game: &crate::game::GameState, phase: f32) -> String {
    #[derive(serde::Serialize)]
    struct UnitOut {
        id: u64,
        x: f32,
        y: f32,
        color_r: f32,
        color_g: f32,
        color_b: f32,
        speed: f32,
        is_selected: bool,
        hp: f32,
        max_hp: f32,
        alliance: u32,
        gold_remaining: u32,
        resource_type: u32,
        resource_remaining: u32,
        def_id: String,
    }

    let mut out = Vec::new();
    for (id, unit) in game.world.query::<&Unit>().iter() {
        let is_selected = game.world.get::<&Selected>(id).is_ok();

        let mut hp = 0.0;
        let mut max_hp = 0.0;
        let mut alliance = 2;
        if let Ok(stats) = game.world.get::<&CombatStats>(id) {
            hp = stats.hp;
            max_hp = stats.max_hp;
            alliance = stats.alliance as u32;
        }

        let mut gold_remaining = 0u32;
        let mut resource_type = 0u32;
        let mut resource_remaining = 0u32;
        if let Ok(res) = game.world.get::<&ResourceNode>(id) {
            resource_type = match res.resource_type {
                ResourceType::Gold => 1,
                ResourceType::Aether => 2,
            };
            gold_remaining = res.amount_remaining;
            resource_remaining = res.amount_remaining;
            alliance = if resource_type == 2 { 4 } else { 3 };
        }

        let def_id = game
            .world
            .get::<&crate::game::DefinitionRef>(id)
            .map(|d| d.0.to_string())
            .unwrap_or_default();

        let pos = unit.display_position(game.tick_count, phase);
        out.push(UnitOut {
            id: id.to_bits().get(),
            x: pos.x,
            y: pos.y,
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

    serde_json::to_string(&out).unwrap_or_else(|e| {
        log::error!("get_unit_list_json: serialisation failed: {e}");
        "[]".to_string()
    })
}

// --- rendering -------------------------------------------------------------

// The game presents directly to a canvas and returns overlay coordinates.
// Studio and browsers without a usable surface use asynchronous readback.

// The browser-side renderer, once construction has finished.
//
// `None` until then. Construction is asynchronous because it awaits the
// adapter request, which in a browser only resolves on the JS event loop, so
// this cannot be a synchronous `Renderer::new`.
#[cfg(target_arch = "wasm32")]
thread_local! {
    /// Held behind an `Rc` rather than stored directly.
    ///
    /// The readback future has to outlive the `RefCell` borrow that produced it,
    /// so something cloneable has to come out. `Rc` is the right tool on
    /// single-threaded wasm: it is not `Send`, which `spawn_local` does not
    /// require, and cloning it is a refcount bump rather than a device copy.
    static BROWSER_RENDERER: std::cell::RefCell<Option<std::rc::Rc<crate::renderer::Renderer>>> =
        const { std::cell::RefCell::new(None) };

    /// The canvas renderer, kept alive for the same reason `BROWSER_RENDERER` is.
    ///
    /// Dropping a `wgpu::Surface` tears down the canvas context configuration, and
    /// the canvas goes blank. So a spike that presents frames and then returns has
    /// to *keep* its renderer, or anything that looks at the canvas afterwards --
    /// `drawImage`, a screenshot, a human -- sees an empty canvas and concludes
    /// the renderer never presented anything. It did; the pixels were just thrown
    /// away on the way out.
    static CANVAS_RENDERER: std::cell::RefCell<Option<std::rc::Rc<crate::renderer::Renderer>>> =
        const { std::cell::RefCell::new(None) };

    /// Why construction has not produced a renderer.
    ///
    /// "Never became ready" is not a diagnosis. A headless browser with no GPU
    /// and a browser with WebGPU both fail to construct, for entirely different
    /// reasons, and the caller needs to be able to tell them apart.
    static BROWSER_RENDERER_ERROR: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// Render directly into the Flutter platform view when available.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(js_name = initGameSurface)]
pub async fn init_game_surface(canvas: web_sys::HtmlCanvasElement) -> Result<(), JsValue> {
    let renderer = crate::renderer::Renderer::new_canvas(canvas.width(), canvas.height(), canvas)
        .await
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
    BROWSER_RENDERER.with(|slot| *slot.borrow_mut() = Some(std::rc::Rc::new(renderer)));
    Ok(())
}

/// Hold a single simulation snapshot for both layers. No pixel readback.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(js_name = presentGameFrame)]
pub fn present_game_frame(phase: f32) -> Result<String, JsValue> {
    let phase = phase.clamp(0.0, 1.0);
    BROWSER_RENDERER.with(|slot| {
        let renderer = slot.borrow();
        let renderer = renderer
            .as_ref()
            .ok_or_else(|| JsValue::from_str("renderer unavailable"))?;
        let game = GAME_STATE.read().unwrap();
        renderer
            .present(&game, phase)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        note_frame_drawn();
        Ok(unit_list_at(&game, phase))
    })
}

/// Kicks off renderer construction. Returns `true` if one is already present.
///
/// The boolean keeps the existing signature rather than promising readiness: a
/// caller polls [spike_is_ready] or awaits [spike_frame]. Returning `true` from
/// here would be a lie for the first N milliseconds of any page load.
#[wasm_bindgen(js_name = createRenderer)]
pub fn create_renderer(width: u32, height: u32) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        let already = BROWSER_RENDERER.with(|r| r.borrow().is_some());
        if !already {
            BROWSER_RENDERER_ERROR.with(|slot| *slot.borrow_mut() = "spawned".into());
            wasm_bindgen_futures::spawn_local(async move {
                // Set *inside* the future. Setting it before the spawn would only
                // prove `create_renderer` ran, which is not the question.
                BROWSER_RENDERER_ERROR.with(|slot| {
                    // Plainly "starting".
                    //
                    // This used to interpolate the construction stage, read
                    // *before* awaiting -- so it necessarily said "not started"
                    // for a future that had provably started. That sent the Dart
                    // readiness poll hunting a bug that did not exist. Stage detail
                    // goes to the browser console instead, where it reads as a
                    // progress trace rather than a verdict.
                    *slot.borrow_mut() = "starting".to_string();
                });
                match crate::renderer::Renderer::new(width, height).await {
                    Ok(renderer) => BROWSER_RENDERER
                        .with(|slot| *slot.borrow_mut() = Some(std::rc::Rc::new(renderer))),
                    Err(e) => {
                        let reason = format!("browser renderer could not be created: {e:?}");
                        crate::diagnostics::error("render", reason.clone());
                        BROWSER_RENDERER_ERROR.with(|slot| *slot.borrow_mut() = reason);
                    }
                }
            });
        }
        already
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (width, height);
        false
    }
}

#[wasm_bindgen(js_name = resizeRenderer)]
pub fn resize_renderer(width: u32, height: u32) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        BROWSER_RENDERER.with(|r| {
            r.borrow()
                .as_ref()
                .map(|renderer| renderer.resize(width, height))
                .unwrap_or(false)
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (width, height);
        false
    }
}

/// Why the browser renderer is or is not available.
///
/// One string so a caller can distinguish "still starting up" from "the adapter
/// request failed", which are very different findings for the migration.
/// Measures the warm web frame budget, split into draw cost and readback cost.
///
/// The point is to answer one question with numbers: **how much does readback
/// cost, and therefore how much does zero-copy have to win?** So it measures two
/// things over identical scenes and lets the caller subtract:
///
///* `draw` -- render and block on the GPU. The floor: what a zero-copy path
///   would still pay to put a frame on screen.
///* `readback` -- render, copy to a staging buffer, map it, copy the pixels out.
///   What the app would actually pay today.
///
/// Shaders are compiled during a warmup that is excluded from the numbers. A
/// cold first frame measures pipeline creation (~70 ms), not steady state, and
/// reporting that as "the frame budget" would be a lie.
///
/// Returns JSON so the JS side need not know the shape.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(js_name = spikeBench)]
pub async fn spike_bench(frames: u32, width: u32, height: u32, mode: u32) -> String {
    // mode 0 = submit only, 1 = amortised GPU draw, 2 = draw + readback
    let readback = mode == 2;
    let amortised = mode == 1;
    use crate::renderer::{Renderer, now_seconds};

    let renderer = match Renderer::new(width, height).await {
        Ok(r) => r,
        Err(e) => {
            return format!(
                "{{\"error\":\"construction failed: {}\"}}",
                e.to_string().replace('"', "'")
            );
        }
    };

    let mut game = crate::game::GameState::new();
    game.load_campaign_mission(0);

    // Keep warmup and prior probes out of the timing. A software adapter
    // can otherwise have dozens of submissions queued before a single map.
    for _ in 0..5 {
        renderer.render_and_wait(&game);
    }
    if !renderer.drain_benchmark().await {
        return r#"{"error":"warmup did not finish"}"#.into();
    }

    let mut timings: Vec<f64> = Vec::with_capacity(frames as usize);
    const BATCH: u32 = 5;
    for first in (0..frames).step_by(BATCH as usize) {
        let count = (frames - first).min(BATCH);
        let batch_start = now_seconds();
        for _ in 0..count {
            let started = now_seconds();
            if readback {
                if renderer.capture_async(&game).await.is_empty() {
                    return r#"{"error":"a frame read back no pixels"}"#.into();
                }
            } else {
                renderer.render_and_wait(&game);
            }
            if !amortised {
                timings.push((now_seconds() - started) * 1000.0);
            }
        }
        if !readback && !renderer.drain_benchmark().await {
            return r#"{"error":"draw batch did not finish"}"#.into();
        }
        if amortised {
            timings.push((now_seconds() - batch_start) * 1000.0 / count as f64);
        }
    }
    drop(renderer);

    if timings.is_empty() {
        return "{\"error\":\"no frames measured\"}".to_string();
    }

    let mut sorted = timings.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let pick = |q: f64| -> f64 {
        let i = ((sorted.len() as f64 - 1.0) * q).round() as usize;
        sorted[i.min(sorted.len() - 1)]
    };
    let total: f64 = timings.iter().sum();
    let frame_bytes = (width as f64) * (height as f64) * 4.0;
    let p50 = pick(0.50);

    // Hand-rolled JSON. The alternatives are a serde derive on a bench-only
    // struct or a JsValue object; both are more machinery than these numbers
    // justify.
    format!(
        "{{\"mode\":\"{}\",\"width\":{},\"height\":{},\"frames\":{},\"meanMs\":{:.3},\"p50Ms\":{:.3},\"p95Ms\":{:.3},\"minMs\":{:.3},\"maxMs\":{:.3},\"frameBytes\":{:.0},\"readbackMBps\":{:.1},\"fpsP50\":{:.1}}}",
        match mode {
            2 => "readback",
            1 => "draw-amortised",
            _ => "draw-submit",
        },
        width,
        height,
        frames,
        total / timings.len() as f64,
        p50,
        pick(0.95),
        sorted[0],
        sorted[sorted.len() - 1],
        frame_bytes,
        if readback {
            frame_bytes / (p50 / 1000.0) / 1_000_000.0
        } else {
            0.0
        },
        1000.0 / p50,
    )
}

/// Creates a surface renderer for a canvas, presents one frame, and reports.
///
/// The zero-copy counterpart to `spikeFrame`. Where that one copies a frame back
/// to the CPU, this one hands it to the compositor -- so the two are directly
/// comparable on time, and the difference is what the copy was costing.
///
/// `frames` present in a row and reports the warm median, so this measures the
/// same thing `spikeBench` does for readback: steady state, not pipeline
/// compilation.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(js_name = spikeSurface)]
pub async fn spike_surface(canvas_id: &str, frames: u32) -> String {
    use crate::renderer::{Renderer, now_seconds};

    let document = match web_sys::window().and_then(|w| w.document()) {
        Some(d) => d,
        None => return "{\"error\":\"no document\"}".to_string(),
    };
    let canvas: web_sys::HtmlCanvasElement = match document
        .get_element_by_id(canvas_id)
        .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
    {
        Some(c) => c,
        None => return format!("{{\"error\":\"no canvas element with id {canvas_id}\"}}"),
    };

    let (width, height) = (canvas.width(), canvas.height());
    if width == 0 || height == 0 {
        return format!("{{\"error\":\"canvas is {width}x{height}; it needs a real size\"}}");
    }

    let renderer = match Renderer::new_canvas(width, height, canvas).await {
        Ok(r) => r,
        Err(e) => return format!("{{\"error\":\"{}\"}}", e.to_string().replace('"', "'")),
    };

    let mut game = crate::game::GameState::new();
    game.load_campaign_mission(0);

    // Warmup, excluded: pipeline compilation, not frame cost.
    for _ in 0..5 {
        if let Err(e) = renderer.present(&game, 1.0) {
            return format!(
                "{{\"error\":\"present failed: {}\"}}",
                e.to_string().replace('"', "'")
            );
        }
    }

    let mut timings: Vec<f64> = Vec::with_capacity(frames as usize);
    for _ in 0..frames {
        let started = now_seconds();
        if let Err(e) = renderer.present(&game, 1.0) {
            return format!(
                "{{\"error\":\"present failed: {}\"}}",
                e.to_string().replace('"', "'")
            );
        }
        timings.push((now_seconds() - started) * 1000.0);
    }
    // `Debug` on `TextureFormat` already renders as `"Rgba8Unorm"`, quotes
    // included, and `Display` is not implemented. So trim them instead of
    // wrapping the value in another pair.
    let format = format!("{:?}", renderer.format())
        .trim_matches('"')
        .to_string();
    // Kept, not dropped -- see `CANVAS_RENDERER`. The canvas must still hold the
    // last presented frame after this returns, or it cannot be inspected.
    CANVAS_RENDERER.with(|r| *r.borrow_mut() = Some(std::rc::Rc::new(renderer)));

    let mut sorted = timings.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let pick = |q: f64| -> f64 {
        let i = ((sorted.len() as f64 - 1.0) * q).round() as usize;
        sorted[i.min(sorted.len() - 1)]
    };
    let p50 = pick(0.50);
    format!(
        "{{\"mode\":\"zero-copy\",\"width\":{},\"height\":{},\"frames\":{},\
\"format\":\"{}\",\"p50Ms\":{:.3},\"p95Ms\":{:.3},\"minMs\":{:.3},\"maxMs\":{:.3},\
\"fpsP50\":{:.1}}}",
        width,
        height,
        timings.len(),
        format,
        p50,
        pick(0.95),
        sorted[0],
        sorted[sorted.len() - 1],
        1000.0 / p50,
    )
}

#[wasm_bindgen(js_name = spikeStatus)]
pub fn spike_status() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        return BROWSER_RENDERER.with(|r| {
            if r.borrow().is_some() {
                "ready".to_string()
            } else {
                let err = BROWSER_RENDERER_ERROR.with(|e| e.borrow().clone());
                if err.is_empty() {
                    "pending".to_string()
                } else {
                    err
                }
            }
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    String::new()
}

/// Whether the browser renderer finished constructing.
#[wasm_bindgen(js_name = spikeIsReady)]
pub fn spike_is_ready() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        return BROWSER_RENDERER.with(|r| r.borrow().is_some());
    }
    #[cfg(not(target_arch = "wasm32"))]
    false
}

/// Spike: renders one frame in the browser and returns its pixels.
///
/// Throwaway by design. It exists to answer one question with a number --
/// does the Rust renderer produce a correct frame in a browser, and how long
/// does it take -- before any of it is wired into the app. Nothing else depends
/// on this function, and deleting it later costs nothing.
///
/// Returns an empty vector when no renderer is ready, which is the signal to
/// wait rather than an error: construction is genuinely in flight.
#[wasm_bindgen(js_name = spikeFrame)]
pub async fn spike_frame() -> Result<Vec<u8>, JsValue> {
    #[cfg(target_arch = "wasm32")]
    {
        // Borrowed rather than cloned: `Renderer` owns a wgpu device and is not
        // `Clone`.
        //
        // The scene is built locally rather than taken from `GAME_STATE`. A lock
        // guard held across an `.await` is a deadlock waiting for the wrong
        // interleaving, and nothing here needs the live simulation -- the spike
        // only has to prove the renderer draws.
        let scene = {
            let mut game = crate::game::GameState::new();
            game.load_campaign_mission(0);
            game
        };

        // The `Ref` is taken inside the closure and held across the await, which
        // is sound here: this is single-threaded wasm and nothing else touches
        // the slot while the readback is in flight. Returning it from the closure
        // would not borrow-check, because the borrow is tied to the `RefCell`.
        // The `Rc` clone escapes the borrow, so no `Ref` is held across the await.
        let renderer = BROWSER_RENDERER.with(|r| r.borrow().clone());
        let Some(renderer) = renderer else {
            return Ok(Vec::new());
        };
        Ok(renderer.capture_async(&scene).await)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Err(JsValue::from_str("spikeFrame is web-only"))
    }
}

#[wasm_bindgen(js_name = renderFrame)]
pub fn render_frame() {}

#[wasm_bindgen(js_name = getTextureId)]
pub fn get_texture_id() -> u32 {
    0
}

#[wasm_bindgen(js_name = renderFrameToBytes)]
pub fn render_frame_to_bytes() -> Vec<u8> {
    // Synchronous readback is impossible in a browser: it would have to block on
    // the GPU, and `Maintain::Wait` panics on wasm because wgpu reaches for
    // `parking_lot`'s thread parker, which has no implementation there. Dart
    // awaits [Self::render_frame_to_bytes_async] instead.
    Vec::new()
}

/// Reads back the next frame from the browser renderer.
///
/// This is what the web app renders from. Measured warm cost is ~24.7 ms p50 at
/// 768x576 on an RX 6600 XT -- 40 fps -- so it clears 30 fps and misses 60 by
/// about 8 ms. See `docs/plans/one-renderer-plan.md`.
///
/// Renders the live [GAME_STATE], not a fresh scene: `spike_frame` builds its own
/// because the spike only had to prove the renderer draws, whereas this is the
/// app's actual frame.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(js_name = renderFrameToBytesAsync)]
pub async fn render_frame_to_bytes_async(
    phase: Option<f32>,
    margin: Option<u32>,
) -> Result<Vec<u8>, JsValue> {
    let Some(renderer) = BROWSER_RENDERER.with(|r| r.borrow().clone()) else {
        return Err(JsValue::from_str(
            "the browser renderer is not ready yet; await rendererStatus first",
        ));
    };

    // Submitted under the lock, waited for without it. The guard must not survive
    // the await: on single-threaded wasm a thread suspended in an await while
    // holding a read guard cannot be the thread that later takes the write lock.
    let wanted = {
        let game = GAME_STATE.read().map_err(|_| {
            JsValue::from_str("the simulation state lock was poisoned by an earlier panic")
        })?;
        renderer.begin_capture(
            &game,
            phase.unwrap_or(1.0).clamp(0.0, 1.0),
            margin.unwrap_or(0),
        )
    };

    let deadline = crate::renderer::now_seconds() + 10.0;
    loop {
        if let Some(pixels) = renderer.poll_capture(wanted) {
            return Ok(pixels);
        }
        if crate::renderer::now_seconds() >= deadline {
            crate::diagnostics::error(
                "render",
                format!("browser readback gave up after 10s waiting for generation {wanted}"),
            );
            return Ok(Vec::new());
        }
        crate::renderer::yield_to_event_loop().await;
    }
}

/// How many frames the app has pulled off the renderer.
///
/// The missing link in the chain "engine can render" -> "app draws". Every other
/// check proved the engine produces a correct frame when asked; nothing proved the
/// app ever asked. Counting here, from the app's own call, closes that gap -- and
/// gives the screenshot tool something to wait for instead of a fixed sleep,
/// which is what made it capture a blank battlefield while the renderer was still
/// coming up.
#[cfg(target_arch = "wasm32")]
static FRAMES_DRAWN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(js_name = frameDrawnCount)]
pub fn frame_drawn_count() -> u32 {
    FRAMES_DRAWN.load(std::sync::atomic::Ordering::Relaxed)
}

/// Reports whether the browser renderer finished constructing, and why not.
///
/// Construction is asynchronous because it awaits the adapter request, which in a
/// browser only resolves on the JS event loop. `create_renderer` therefore returns
/// long before there is anything to draw with, so the Dart side has to be able to
/// ask.
/// Bumps the frame counter. See [Self::frame_drawn_count].
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(js_name = noteFrameDrawn)]
pub fn note_frame_drawn() {
    FRAMES_DRAWN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// What this browser will and will not give us, as a JSON status.
///
/// The probe exists because "WebGPU is missing" has more than one cause and the
/// remedy differs. It cannot report whether a *flag* is set -- Chrome does not
/// expose launch flags to the page, and `chrome://flags` exists precisely so
/// that the web cannot inspect or change it. So it reports the thing that
/// actually decides whether the game runs: whether `requestAdapter()` resolves.
///
/// That distinction matters, because `navigator.gpu` is not a usable signal. On a
/// Linux Chrome with no WebGPU flag it is still an object -- the API is exposed
/// and the adapter is gated -- so a check written against it would report "WebGPU
/// is supported" and then fail anyway. Measured on an unflagged browser here:
/// `navigator.gpu` was an object while every `requestAdapter()` variant,
/// including `forceFallbackAdapter`, returned null.
///
/// The states:
/// - `exposed: false` -- no `navigator.gpu` at all. WebGPU is off in this
///   browser, or the page is not a secure context.
/// - `exposed: true, adapter: false` -- the API is there and nothing answers.
///   This is what an unflagged Linux Chrome looks like, and the flag is the fix.
/// - `adapter: true, fallback: true` -- we are on a software adapter. It will
///   run, slowly, and the player should be told rather than left to guess why.
/// - `adapter: true, fallback: false` -- hardware. Everything is fine.
/// Hand-rolled JSON, matching the rest of this file's style.
#[cfg(target_arch = "wasm32")]
fn webgpu_support_json_for(exposed: bool, adapter: bool, fallback: bool, vendor: &str) -> String {
    format!(
        "{{\"probed\":true,\"exposed\":{exposed},\"adapter\":{adapter},\"fallback\":{fallback},\"vendor\":\"{vendor}\"}}"
    )
}

/// The shape returned before a probe has answered.
///
/// `probed: false` is the whole reason this exists. Without it the UI cannot
/// distinguish "the browser said no" from "we have not asked yet", and the
/// second would send a perfectly capable player to the walkthrough on load.
#[cfg(target_arch = "wasm32")]
fn webgpu_support_pending_json() -> String {
    "{\"probed\":false,\"exposed\":false,\"adapter\":false,\"fallback\":false,\"vendor\":\"\"}"
        .to_string()
}

/// Ask the browser for an adapter and record what it answers.
///
/// Ask the browser for an adapter and record what it answers.
///
/// Awaited in Rust rather than round-tripped through Dart: `requestAdapter()`
/// returns a promise, the interesting answer is what it resolves to, and a
/// synchronous call cannot know it. Keeping the await here means the Dart side
/// makes one fire-and-forget call and then reads a plain string.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(js_name = probeWebgpu)]
pub fn probe_webgpu() -> js_sys::Promise {
    // A thin wrapper over a plain async fn, so the probe body can use `return`
    // freely. Inlined into the promise, every early exit has to return the
    // promise's Ok type rather than nothing -- noise repeated five times in a
    // function whose whole job is to ask one question.
    let promise = wasm_bindgen_futures::future_to_promise(async {
        run_webgpu_probe().await;
        Ok(JsValue::UNDEFINED)
    });
    // Drop the JsFuture wrapper: the caller only needs the promise, and holding
    // the wrapper alive here would keep a second handle to the same JS promise.
    drop(wasm_bindgen_futures::JsFuture::from(promise.clone()));
    promise
}

/// Ask for an adapter (WebGPU first, then WebGL2 fallback) and record what came back.
#[cfg(target_arch = "wasm32")]
async fn run_webgpu_probe() {
    let webgl2 = has_webgl2_context();

    let Some(gpu) = navigator_gpu() else {
        if webgl2 {
            store_probe(false, true, true, "webgl2");
        } else {
            store_probe(false, false, false, "");
        }
        return;
    };
    let Ok(call) = js_sys::Reflect::get(&gpu, &JsValue::from_str("requestAdapter")) else {
        if webgl2 {
            store_probe(true, true, true, "webgl2");
        } else {
            store_probe(true, false, false, "");
        }
        return;
    };
    let Ok(call) = call.dyn_into::<js_sys::Function>() else {
        if webgl2 {
            store_probe(true, true, true, "webgl2");
        } else {
            store_probe(true, false, false, "");
        }
        return;
    };
    let Ok(request) = call.call0(&gpu) else {
        if webgl2 {
            store_probe(true, true, true, "webgl2");
        } else {
            store_probe(true, false, false, "");
        }
        return;
    };

    // `forceFallbackAdapter` is deliberately not passed. Measured on an unflagged
    // browser it returns null exactly as the default call does; when WebGPU
    // yields no adapter we fall back cleanly to WebGL2 instead.
    let adapter = wasm_bindgen_futures::JsFuture::from(js_sys::Promise::resolve(&request))
        .await
        .ok()
        .filter(|v| v.is_object());

    let Some(adapter) = adapter else {
        if webgl2 {
            store_probe(true, true, true, "webgl2");
        } else {
            store_probe(true, false, false, "");
        }
        return;
    };

    // New browsers expose this on GPUAdapterInfo; older ones used the adapter.
    let fallback = js_sys::Reflect::get(&adapter, &JsValue::from_str("info"))
        .ok()
        .and_then(|info| js_sys::Reflect::get(&info, &JsValue::from_str("isFallbackAdapter")).ok())
        .and_then(|v| v.as_bool())
        .or_else(|| {
            js_sys::Reflect::get(&adapter, &JsValue::from_str("isFallbackAdapter"))
                .ok()
                .and_then(|v| v.as_bool())
        })
        .unwrap_or(false);
    let vendor = js_sys::Reflect::get(&adapter, &JsValue::from_str("info"))
        .ok()
        .and_then(|info| js_sys::Reflect::get(&info, &JsValue::from_str("vendor")).ok())
        .and_then(|v| v.as_string())
        .unwrap_or_default();
    store_probe(true, true, fallback, &vendor);
}

/// Returns `true` when the browser can create a WebGL2 rendering context on a
/// detached `<canvas>`, proving the WebGL2 fallback renderer can start.
#[cfg(target_arch = "wasm32")]
fn has_webgl2_context() -> bool {
    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return false;
    };
    let Ok(canvas) = document.create_element("canvas").and_then(|el| {
        el.dyn_into::<web_sys::HtmlCanvasElement>()
            .map_err(Into::into)
    }) else {
        return false;
    };
    canvas.get_context("webgl2").ok().flatten().is_some()
}

/// `navigator.gpu`, or `None` when WebGPU is not exposed at all.
#[cfg(target_arch = "wasm32")]
fn navigator_gpu() -> Option<js_sys::Object> {
    let global = js_sys::global().dyn_into::<js_sys::Object>().ok()?;
    let navigator = js_sys::Reflect::get(&global, &JsValue::from_str("navigator"))
        .ok()?
        .dyn_into::<js_sys::Object>()
        .ok()?;
    let gpu = js_sys::Reflect::get(&navigator, &JsValue::from_str("gpu"))
        .ok()?
        .dyn_into::<js_sys::Object>()
        .ok()?;
    // A `gpu` object without a callable requestAdapter is not WebGPU.
    let has_call = js_sys::Reflect::get(&gpu, &JsValue::from_str("requestAdapter"))
        .map(|f| f.is_function())
        .unwrap_or(false);
    has_call.then_some(gpu)
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    /// The settled probe result.
    ///
    /// Thread-local because wasm is single-threaded and this is only ever touched
    /// from the JS thread; it avoids threading a `static mut` through the facade.
    static WEBGPU_PROBE: std::cell::RefCell<Option<WebgpuProbe>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(target_arch = "wasm32")]
#[derive(Clone)]
struct WebgpuProbe {
    exposed: bool,
    adapter: bool,
    fallback: bool,
    vendor: String,
}

/// Read the settled probe result.
///
/// Separate from `rendererStatus` because the two answer different questions and
/// the UI needs both: "why is there no renderer" and "what did the browser say".
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(js_name = webgpuSupportResultJson)]
pub fn webgpu_support_result_json() -> String {
    WEBGPU_PROBE.with(|p| match p.borrow().clone() {
        Some(probe) => {
            webgpu_support_json_for(probe.exposed, probe.adapter, probe.fallback, &probe.vendor)
        }
        // Not probed yet. Explicitly distinct from a "no" so the walkthrough
        // cannot appear before the browser has actually answered.
        None => webgpu_support_pending_json(),
    })
}

#[cfg(target_arch = "wasm32")]
fn store_probe(exposed: bool, adapter: bool, fallback: bool, vendor: &str) {
    WEBGPU_PROBE.with(|p| {
        *p.borrow_mut() = Some(WebgpuProbe {
            exposed,
            adapter,
            fallback,
            vendor: vendor.to_string(),
        })
    });
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(js_name = rendererStatus)]
pub fn renderer_status() -> String {
    let (ready, backend, compact) = BROWSER_RENDERER.with(|r| {
        let guard = r.borrow();
        match guard.as_ref() {
            Some(renderer) => (
                true,
                renderer.backend_name(),
                renderer.uses_compact_detail(),
            ),
            None => (false, "", false),
        }
    });
    let detail = BROWSER_RENDERER_ERROR.with(|e| e.borrow().clone());
    // Hand-rolled JSON, as elsewhere in this file.
    format!(
        "{{\"ready\":{},\"backend\":\"{}\",\"compact\":{},\"detail\":\"{}\"}}",
        ready,
        backend,
        compact,
        detail.replace('\\', "/").replace('"', "'")
    )
}
// ---------------------------------------------------------------------------
// Slice 4 — economy surface.
//
// Mirrors the FRB exports in `api.rs`. The browser bridge hands Dart plain
// strings and JSON rather than typed records, because that is what the
// hand-written facade already does for the unit list; keeping one shape means
// the Dart wrapper has a single decoding path.
// ---------------------------------------------------------------------------

fn json_err(msg: &str) -> String {
    format!("{{\"error\":\"{msg}\"}}")
}

/// Entity handles cross the facade as hex strings.
///
/// A `u64` does not survive a JS `double`, so passing bits as numbers would
/// silently corrupt high entity handles. The simulation checksum already
/// crosses this way for the same reason; handles follow the same rule rather
/// than being the one exception nobody checked.
fn hex_bits(bits: u64) -> String {
    format!("{bits:x}")
}

fn parse_bits(hex: &str) -> Option<hecs::Entity> {
    u64::from_str_radix(hex.trim_start_matches("0x"), 16)
        .ok()
        .and_then(hecs::Entity::from_bits)
}

#[wasm_bindgen(js_name = getSupplyStateJson)]
pub fn get_supply_state_json() -> String {
    let game = GAME_STATE.read().unwrap();
    serde_json::json!({
        "cap": game.supply_cap(),
        "used": game.supply_used(),
        "remaining": game.supply_remaining(),
    })
    .to_string()
}

#[wasm_bindgen(js_name = getProductionOptionsJson)]
pub fn get_production_options_json(building_bits: String) -> String {
    let game = GAME_STATE.read().unwrap();
    let Some(entity) = parse_bits(&building_bits) else {
        return "[]".to_string();
    };
    let Some(def_id) = game
        .world
        .get::<&crate::economy::Building>(entity)
        .ok()
        .map(|b| b.def_id)
    else {
        return "[]".to_string();
    };
    let options: Vec<_> = crate::content::content()
        .produces(def_id)
        .into_iter()
        .filter(|def| !game.theater.tech.contains(&def.id.as_str()))
        .map(|d| {
            serde_json::json!({
                "defId": d.id,
                "name": d.name,
                "costGold": d.cost_gold,
                "costAether": d.cost_aether,
                "supply": d.supply,
                "buildTime": d.build_time,
            })
        })
        .collect();
    serde_json::to_string(&options).unwrap_or_else(|_| "[]".to_string())
}

/// Empty string on success, otherwise the refusal reason.
#[wasm_bindgen(js_name = queueProduction)]
pub fn queue_production(building_bits: String, def_id: String) -> String {
    let mut game = GAME_STATE.write().unwrap();
    let Some(entity) = parse_bits(&building_bits) else {
        return "no such building".to_string();
    };
    match game.queue_production(entity, &def_id) {
        crate::economy::ProductionRequest::Accepted => String::new(),
        crate::economy::ProductionRequest::Refused(e) => e.as_str().to_string(),
    }
}

#[wasm_bindgen(js_name = cancelProduction)]
pub fn cancel_production(building_bits: String) -> bool {
    let mut game = GAME_STATE.write().unwrap();
    let Some(entity) = parse_bits(&building_bits) else {
        return false;
    };
    game.cancel_production(entity).is_accepted()
}

#[wasm_bindgen(js_name = setRallyPoint)]
pub fn set_rally_point(building_bits: String, x: f32, y: f32) -> bool {
    let mut game = GAME_STATE.write().unwrap();
    let Some(entity) = parse_bits(&building_bits) else {
        return false;
    };
    game.set_rally_point(entity, x, y).is_accepted()
}

#[wasm_bindgen(js_name = getBuildingsJson)]
pub fn get_buildings_json() -> String {
    let game = GAME_STATE.read().unwrap();
    let table = crate::content::content();
    let mut out = Vec::new();
    for (entity, building) in game.world.query::<&crate::economy::Building>().iter() {
        let Some((hp, max_hp)) = game
            .world
            .get::<&crate::game::CombatStats>(entity)
            .ok()
            .filter(|s| s.alliance == crate::game::PLAYER_ALLIANCE)
            .map(|s| (s.hp, s.max_hp))
        else {
            continue;
        };
        out.push(serde_json::json!({
            "entityBits": hex_bits(entity.to_bits().get()),
            "defId": building.def_id,
            "name": table.get(building.def_id).map(|d| d.name.clone()).unwrap_or_default(),
            "hp": hp,
            "maxHp": max_hp,
            "progress": building.build_progress,
            "rallyX": building.rally.map(|p| p.x),
            "rallyY": building.rally.map(|p| p.y),
            "queued": building.queue.iter().map(|q| serde_json::json!({
                "defId": q.def_id,
                "name": table.get(q.def_id).map(|d| d.name.clone()).unwrap_or_default(),
                "remaining": q.remaining,
                "buildTime": table.get(q.def_id).map(|d| d.build_time).unwrap_or(0.0),
            })).collect::<Vec<_>>(),
        }));
    }
    serde_json::to_string(&out).unwrap_or_else(|_| "[]".to_string())
}

#[wasm_bindgen(js_name = checkStructurePlacementJson)]
pub fn check_structure_placement_json(def_id: String, x: f32, y: f32) -> String {
    let game = GAME_STATE.read().unwrap();
    let table = crate::content::content();
    let Some(def) = table.get(&def_id) else {
        return json_err("unknown structure");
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
    serde_json::json!({
        "allowed": allowed,
        "reason": reason,
        "costGold": def.cost_gold,
        "costAether": def.cost_aether,
    })
    .to_string()
}

#[wasm_bindgen(js_name = placeStructure)]
pub fn place_structure(def_id: String, x: f32, y: f32) -> String {
    let mut game = GAME_STATE.write().unwrap();
    match game.place_structure(&def_id, x, y) {
        crate::economy::ProductionRequest::Accepted => String::new(),
        crate::economy::ProductionRequest::Refused(e) => e.as_str().to_string(),
    }
}

#[wasm_bindgen(js_name = demolishBuilding)]
pub fn demolish_building(building_bits: String) -> bool {
    let mut game = GAME_STATE.write().unwrap();
    let Some(entity) = parse_bits(&building_bits) else {
        return false;
    };
    game.demolish_building(entity)
}

#[wasm_bindgen(js_name = getBuildableStructuresJson)]
pub fn get_buildable_structures_json() -> String {
    let table = crate::content::content();
    let options: Vec<_> = table
        .all()
        .iter()
        .filter(|d| d.is_structure() && d.faction == crate::content::FactionId::Vanguard)
        .filter(|d| d.cost_gold > 0)
        .map(|d| {
            serde_json::json!({
                "defId": d.id,
                "name": d.name,
                "costGold": d.cost_gold,
                "costAether": d.cost_aether,
                "supply": d.supply_provided,
                "buildTime": d.build_time,
            })
        })
        .collect();
    serde_json::to_string(&options).unwrap_or_else(|_| "[]".to_string())
}

#[wasm_bindgen(js_name = assignWorkerToNode)]
pub fn assign_worker_to_node(worker_bits: String, node_bits: String) -> bool {
    let mut game = GAME_STATE.write().unwrap();
    let (Some(worker), Some(node)) = (parse_bits(&worker_bits), parse_bits(&node_bits)) else {
        return false;
    };
    game.assign_worker_to_node(worker, node)
}

// ---------------------------------------------------------------------------
// Slice 5 — camera, orders, selection. Mirrors `api.rs`.
// ---------------------------------------------------------------------------

#[wasm_bindgen(js_name = getCameraJson)]
pub fn get_camera_json() -> String {
    let game = GAME_STATE.read().unwrap();
    let c = game.camera_view();
    serde_json::json!({
        "x": c.pos.x,
        "y": c.pos.y,
        "zoom": c.zoom,
        "halfExtent": c.half_extent(),
    })
    .to_string()
}

#[wasm_bindgen(js_name = setCamera)]
pub fn set_camera(x: f32, y: f32, zoom: f32) -> String {
    let mut game = GAME_STATE.write().unwrap();
    let c = game.set_camera(x, y, zoom);
    serde_json::json!({
        "x": c.pos.x, "y": c.pos.y, "zoom": c.zoom, "halfExtent": c.half_extent(),
    })
    .to_string()
}

#[wasm_bindgen(js_name = panCamera)]
pub fn pan_camera(dx: f32, dy: f32) -> String {
    let mut game = GAME_STATE.write().unwrap();
    let c = game.pan_camera(dx, dy);
    serde_json::json!({
        "x": c.pos.x, "y": c.pos.y, "zoom": c.zoom, "halfExtent": c.half_extent(),
    })
    .to_string()
}

#[wasm_bindgen(js_name = zoomCamera)]
pub fn zoom_camera(factor: f32, focus_x: f32, focus_y: f32) -> String {
    let mut game = GAME_STATE.write().unwrap();
    let c = game.zoom_camera(factor, glam::Vec3::new(focus_x, focus_y, 0.0));
    serde_json::json!({
        "x": c.pos.x, "y": c.pos.y, "zoom": c.zoom, "halfExtent": c.half_extent(),
    })
    .to_string()
}

#[wasm_bindgen(js_name = focusCamera)]
pub fn focus_camera(x: f32, y: f32, zoom: f32) -> String {
    let mut game = GAME_STATE.write().unwrap();
    let c = game.set_camera(x, y, zoom);
    serde_json::json!({
        "x": c.pos.x, "y": c.pos.y, "zoom": c.zoom, "halfExtent": c.half_extent(),
    })
    .to_string()
}

#[wasm_bindgen(js_name = orderStop)]
pub fn order_stop() -> u32 {
    GAME_STATE.write().unwrap().order_stop() as u32
}

#[wasm_bindgen(js_name = orderHold)]
pub fn order_hold() -> u32 {
    GAME_STATE.write().unwrap().order_hold() as u32
}

#[wasm_bindgen(js_name = orderAttackMove)]
pub fn order_attack_move(x: f32, y: f32) -> u32 {
    GAME_STATE.write().unwrap().order_attack_move(x, y) as u32
}

#[wasm_bindgen(js_name = selectAddAt)]
pub fn select_add_at(x: f32, y: f32) {
    GAME_STATE.write().unwrap().select_add_at(x, y);
}

#[wasm_bindgen(js_name = selectRemoveAt)]
pub fn select_remove_at(x: f32, y: f32) {
    GAME_STATE.write().unwrap().select_remove_at(x, y);
}

#[wasm_bindgen(js_name = selectAddArea)]
pub fn select_add_area(x1: f32, y1: f32, x2: f32, y2: f32) {
    GAME_STATE.write().unwrap().select_add_area(x1, y1, x2, y2);
}

#[wasm_bindgen(js_name = selectSameTypeAt)]
pub fn select_same_type_at(x: f32, y: f32) {
    GAME_STATE.write().unwrap().select_same_type_at(x, y);
}

#[wasm_bindgen(js_name = clearSelection)]
pub fn clear_selection() {
    GAME_STATE.write().unwrap().clear_selection();
}

#[wasm_bindgen(js_name = selectedStancesJson)]
pub fn selected_stances_json() -> String {
    let game = GAME_STATE.read().unwrap();
    let out: Vec<serde_json::Value> = game
        .world
        .query::<(&crate::game::Selected, &crate::game::UnitStance)>()
        .iter()
        .map(|(id, (_sel, stance))| {
            serde_json::json!({
                "id": hex_bits(id.to_bits().get()),
                "stance": stance.0.as_str(),
            })
        })
        .collect();
    serde_json::to_string(&out).unwrap_or_else(|_| "[]".to_string())
}

// ---------------------------------------------------------------------------
// Slice 6 — missions. Mirrors `api.rs`.
// ---------------------------------------------------------------------------

#[wasm_bindgen(js_name = getMissionListJson)]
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
                "requires": m.requires.clone(),
                "theme": m.terrain.theme.as_str(),
                "region": m.terrain.theme.display_name(),
                "fieldScale": m.field_scale,
                "operations": m.objectives.iter().filter_map(|o| o.operation().map(|op| (crate::missions::objective_label(o),op))).collect::<std::collections::BTreeMap<_,_>>(),
                "seconds": crate::missions::objective_seconds(m),
            })
        })
        .collect();
    serde_json::to_string(&out).unwrap_or_else(|_| "[]".to_string())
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

#[wasm_bindgen(js_name = loadMission)]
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

#[wasm_bindgen(js_name = getObjectivesJson)]
pub fn get_objectives_json() -> String {
    let game = GAME_STATE.read().unwrap();
    serde_json::to_string(&objectives_json(&game)).unwrap_or_else(|_| "[]".to_string())
}

#[wasm_bindgen(js_name = takeMissionMessage)]
pub fn take_mission_message() -> String {
    let mut game = GAME_STATE.write().unwrap();
    let Some(rt) = game.mission.as_mut() else {
        return String::new();
    };
    rt.last_message.take().unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Authoring & Publishing Platform API — mirrors `api.rs`.
// ---------------------------------------------------------------------------

#[wasm_bindgen(js_name = spawnUnitByDefId)]
pub fn spawn_unit_by_def_id(def_id: String, x: f32, y: f32) -> String {
    let mut game = GAME_STATE.write().unwrap();
    match game.spawn_by_def_id(&def_id, x, y) {
        Ok(_) => String::new(),
        Err(e) => e,
    }
}

#[wasm_bindgen(js_name = selectAnyAt)]
pub fn select_any_at(x: f32, y: f32) {
    GAME_STATE.write().unwrap().select_any_at(x, y);
}

#[wasm_bindgen(js_name = selectAnyArea)]
pub fn select_any_area(x1: f32, y1: f32, x2: f32, y2: f32) {
    GAME_STATE.write().unwrap().select_any_area(x1, y1, x2, y2);
}

#[wasm_bindgen(js_name = getContentJson)]
pub fn get_content_json() -> String {
    crate::content::content_json()
}

#[wasm_bindgen(js_name = upsertUnitDefinitionJson)]
pub fn upsert_unit_definition_json(unit_json: String) -> String {
    match crate::content::upsert_unit_json(&unit_json) {
        Ok(()) => String::new(),
        Err(e) => e,
    }
}

#[wasm_bindgen(js_name = deleteUnitDefinition)]
pub fn delete_unit_definition(def_id: String) -> String {
    match crate::content::delete_unit_by_id(&def_id) {
        Ok(()) => String::new(),
        Err(e) => e,
    }
}

#[wasm_bindgen(js_name = setProductionRulesJson)]
pub fn set_production_rules_json(rules_json: String) -> String {
    match crate::content::set_production_rules_json(&rules_json) {
        Ok(()) => String::new(),
        Err(e) => e,
    }
}

#[wasm_bindgen(js_name = resetContentDefaults)]
pub fn reset_content_defaults() {
    crate::content::reset_content_defaults();
}

#[wasm_bindgen(js_name = exportCurrentMissionJson)]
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

#[wasm_bindgen(js_name = playtestMissionJson)]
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

#[wasm_bindgen(js_name = installCampaignJson)]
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

#[wasm_bindgen(js_name = resetCampaignToDefault)]
pub fn reset_campaign_to_default() {
    crate::missions::catalogue().clear_custom_campaign();
}

#[wasm_bindgen(js_name = getActiveCampaignMetaJson)]
pub fn get_active_campaign_meta_json() -> String {
    crate::missions::catalogue().active_campaign_meta_json()
}

#[wasm_bindgen(js_name = getMissionMarkersJson)]
pub fn get_mission_markers_json() -> String {
    GAME_STATE.read().unwrap().active_mission_markers_json()
}

#[wasm_bindgen(js_name = getMissionDocumentJson)]
pub fn get_mission_document_json(index: u32) -> String {
    let all = crate::missions::catalogue().all();
    match all.get(index as usize) {
        Some(m) => serde_json::to_string_pretty(m).unwrap_or_default(),
        None => String::new(),
    }
}

#[wasm_bindgen(js_name = drainAudioEventsJson)]
pub fn drain_audio_events_json() -> String {
    GAME_STATE.write().unwrap().drain_audio_events_json()
}

#[wasm_bindgen(js_name = setFogOfWar)]
pub fn set_fog_of_war(enabled: bool) {
    GAME_STATE.write().unwrap().set_fog_of_war(enabled);
}

#[wasm_bindgen(js_name = getLiveriesJson)]
pub fn get_liveries_json() -> String {
    GAME_STATE.read().unwrap().liveries_json()
}

#[wasm_bindgen(js_name = setLivery)]
pub fn set_livery(side: u8, livery_json: String) -> String {
    match GAME_STATE.write().unwrap().set_livery(side, &livery_json) {
        Ok(()) => String::new(),
        Err(e) => e,
    }
}

#[wasm_bindgen(js_name = getVisibilityGrid)]
pub fn get_visibility_grid() -> Vec<u8> {
    GAME_STATE.read().unwrap().visibility_grid_bytes()
}

#[wasm_bindgen(js_name = setSkirmishAi)]
pub fn set_skirmish_ai(enabled: bool) {
    GAME_STATE.write().unwrap().skirmish_ai_enabled = enabled;
}

#[wasm_bindgen(js_name = getLastAlertJson)]
pub fn get_last_alert_json() -> String {
    GAME_STATE.read().unwrap().last_alert_json()
}

#[wasm_bindgen(js_name = selectEntityIdsJson)]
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
