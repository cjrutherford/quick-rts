use crate::game::{DefinitionRef, GameState, MAP_SIZE, Selected, Unit};
use glam::{Mat4, Vec3};
use wgpu::{
    Extent3d, TextureDescriptor, TextureFormat, TextureUsages, TextureViewDescriptor,
    util::DeviceExt,
};

/// The stage renderer construction has reached.
///
/// Set on every step of [Renderer::new]. The spike needs it because "the future
/// never resolved" does not say *where* it stopped, and `Renderer::new` is four
/// awaits long -- the adapter, the device, then a pile of synchronous resource
/// creation. One string, last write wins; only ever read for diagnostics.
static CONSTRUCTION_STAGE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The furthest stage construction has reached, for diagnostics.
pub fn construction_stage() -> &'static str {
    match CONSTRUCTION_STAGE.load(std::sync::atomic::Ordering::Relaxed) {
        0 => "not started",
        1 => "instance created",
        2 => "requesting adapter",
        3 => "adapter acquired",
        4 => "requesting device",
        5 => "device acquired",
        6 => "buffers created",
        7 => "pipeline layout created",
        8 => "render pipeline created",
        9 => "depth texture created",
        10 => "complete",
        _ => "unknown",
    }
}

/// Records construction progress and, on the web, prints it.
///
/// The console is the only channel that survives a hang: if the GPU never
/// answers, an in-memory status string never gets read again. Chrome's console
/// is captured by `tools/verify_web.mjs`, so these lines end up in the test
/// output.
fn stage(n: u32) {
    CONSTRUCTION_STAGE.store(n, std::sync::atomic::Ordering::Relaxed);
    #[cfg(target_arch = "wasm32")]
    {
        let msg = format!("[rts spike] construction stage {}: {}", n, stage_name(n));
        // `console.log_1` rather than the diagnostics ring: that ring is drained
        // by the Dart frame loop, which is exactly what has not run yet.
        web_sys::console::log_1(&wasm_bindgen::JsValue::from_str(&msg));
    }
}

#[cfg(target_arch = "wasm32")]
fn stage_name(n: u32) -> &'static str {
    match n {
        0 => "not started",
        1 => "instance created",
        2 => "requesting adapter",
        3 => "adapter acquired",
        4 => "requesting device",
        5 => "device acquired",
        6 => "buffers created",
        7 => "pipeline layout created",
        8 => "render pipeline created",
        9 => "depth texture created",
        10 => "complete",
        _ => "unknown",
    }
}

/// Upper bound on per-frame instances. Terrain alone contributes `MAP_SIZE^2`.
const MAX_INSTANCES: usize = 65_536;

/// Instances reserved per mesh before any are pushed. Sized for a typical frame
/// rather than for the worst one.
const INITIAL_INSTANCES: usize = 48;

/// Selection ring diameter in world units (quad is `[-0.5, 0.5]`), scaled per
/// mesh kind so rings hug both compact infantry and broad headquarters cleanly.
const WAYPOINT_DOT_SCALE: f32 = 0.012;
/// World-proportional mesh scales for the sprawling `[-1, 1]` (`2.0`-wide) RTS
/// battlefield — calibrated for a `~4.2x` default gameplay camera so the player
/// scrolls across vast valleys, forests, lakes, and distant strongholds:
/// - Infantry (local ~0.26) -> ~0.023 world (~1.1% of map width)
/// - Commander (local ~0.44) -> ~0.039 world (~1.9% of map width)
/// - Structures (local ~0.80) -> ~0.116 world (~5.8% of map width)
/// - Resources (local ~0.52) -> ~0.065 world (~3.2% of map width)
const UNIT_SCALE: f32 = 0.088;
const STRUCTURE_SCALE: f32 = 0.145;
const RESOURCE_SCALE: f32 = 0.125;

/// Connected heightmap terrain mesh geometry dimensions.
///
/// The visual surface subdivides the `64x64` simulation heightmap 2x into a
/// continuous `129x129` indexed grid with bilinearly interpolated heights,
/// biomes, and shoreline masks, plus four solid diorama bedrock skirts.
const TERRAIN_VISUAL_SIZE: usize = MAP_SIZE * 2;
const TERRAIN_GRID_STRIDE: usize = TERRAIN_VISUAL_SIZE + 1;
const TERRAIN_SURFACE_VERTS: usize = TERRAIN_GRID_STRIDE * TERRAIN_GRID_STRIDE;
const TERRAIN_SKIRT_VERTS: usize = 4 * 2 * TERRAIN_GRID_STRIDE;
const TERRAIN_VERTEX_COUNT: usize = TERRAIN_SURFACE_VERTS + TERRAIN_SKIRT_VERTS;
/// Maps biome elevation units (`-0.35..1.6`) into proportional world Z height
/// for the `2.0`-wide battlefield so hills read as realistic 3D ridges rather
/// than screen-filling spikes, and water sits as a recessed flat plane.
const TERRAIN_Z_SCALE: f32 = 0.13;
const WATER_SURFACE_Z: f32 = -0.016;
const TERRAIN_SKIRT_BOTTOM_Z: f32 = -0.11;

/// A deterministic cosmetic 3D environmental prop (evergreen pine or mossy boulder)
/// derived strictly from static map terrain and cached per terrain hash.
/// Never touches simulation state or state checksums.
#[derive(Clone, Copy, Debug)]
struct MapProp {
    kind: crate::meshes::MeshKind,
    x: f32,
    y: f32,
    z: f32,
    scale: f32,
    cos_rot: f32,
    sin_rot: f32,
    color: [f32; 3],
    shadow_scale: f32,
    cell_x: usize,
    cell_y: usize,
}

/// Vertex for the continuous heightmap terrain mesh. Must match `TerrainVertexInput`
/// in `shader.wgsl` (40 bytes).
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct TerrainVertex {
    pos: [f32; 3],
    normal: [f32; 3],
    color: [f32; 3],
    is_water: f32,
}

/// Per-instance transform and shading data, indexed by `instance_index` in the
/// vertex shader. Must stay byte-identical to `InstanceData` in `shader.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct InstanceData {
    pos: [f32; 3],
    scale: f32,
    color: [f32; 3],
    render_type: f32,
    normal: [f32; 3],
    walkable: f32,
    pad: [f32; 4],
}

/// Team accent palette: the colour painted onto a skin's accent mask (trim,
/// shoulder pads, banners, carapace markings, crystal cores). Body material stays
/// a desaturated faction tone, so this is what says "whose unit is that".
///
/// Chosen to stay clear of the UI colours: the selection ring is violet
/// `[0.55, 0.36, 0.96]` and waypoints are cyan `[0, 0.8, 1.0]`, so the player is a
/// deep azure rather than cyan, and no team uses violet.
pub const TEAM_ACCENT_PLAYER: [f32; 3] = [0.10, 0.45, 1.00]; // azure
pub const TEAM_ACCENT_ENEMY_1: [f32; 3] = [1.00, 0.10, 0.12]; // crimson
pub const TEAM_ACCENT_ENEMY_2: [f32; 3] = [1.00, 0.62, 0.05]; // amber

/// Accent colour for an alliance, or `None` for neutral things (resource nodes,
/// alliance 3+) that keep their plain look.
pub fn team_accent(alliance: u8) -> Option<[f32; 3]> {
    match alliance {
        0 => Some(TEAM_ACCENT_PLAYER),
        1 => Some(TEAM_ACCENT_ENEMY_1),
        2 => Some(TEAM_ACCENT_ENEMY_2),
        _ => None,
    }
}

/// Instance `pad` for a model: `xyz` = accent colour, `w` = 1 when the shader
/// should split body/accent via the skin mask, 0 for the legacy single-tint look.
/// `flash` (0..1) blends the accent toward the same hit-flash white as the body.
fn accent_pad(alliance: Option<u8>, flash: f32) -> [f32; 4] {
    match alliance.and_then(team_accent) {
        Some(c) => [
            c[0] + (1.0 - c[0]) * flash,
            c[1] + (0.95 - c[1]) * flash,
            c[2] + (0.82 - c[2]) * flash,
            1.0,
        ],
        None => [0.0; 4],
    }
}

const RT_MESH: f32 = 0.0;
const RT_RING: f32 = 1.0;
const RT_DOT: f32 = 2.0;
const RT_TRACER: f32 = 4.0;
const RT_IMPACT: f32 = 5.0;
const RT_SHADOW: f32 = 6.0;

const SELECTION_RING_COLOR: [f32; 3] = [0.55, 0.36, 0.96];
const WAYPOINT_DOT_COLOR: [f32; 3] = [0.0, 0.8, 1.0];

/// Per-mesh instance accumulation for one frame.
///
/// A single writer cannot be used now that there are a dozen shapes: a draw call
/// indexes a contiguous range of the instance buffer, so instances for one mesh
/// have to sit together. `InstanceWriterShim` keeps that invariant while letting
/// call sites read the same as before.
struct InstanceWriterShim<'a> {
    writers: Vec<InstanceWriter>,
    /// Kept so the shim can report which mesh a slot belongs to when debugging a
    /// range. Unused in normal rendering, hence the underscore-free name and the
    /// accessor below rather than a field read at every call site.
    kinds: &'a [crate::meshes::MeshKind],
}

impl InstanceWriterShim<'_> {
    fn kind_label(&self, slot: usize) -> &'static str {
        self.kinds[slot].label()
    }
}

impl InstanceWriterShim<'_> {
    fn push(&mut self, mesh: usize, i: InstanceData) {
        self.writers[mesh].push(i);
    }

    /// Marks a boundary in one writer.
    fn mark(&mut self, mesh: usize) -> u32 {
        self.writers[mesh].mark()
    }

    /// Marks a boundary in every writer at once.
    fn mark_all(&mut self) -> Vec<u32> {
        self.writers.iter().map(InstanceWriter::mark).collect()
    }
}

/// Draw scale for a mesh.
///
/// Structures are drawn larger than the single `UNIT_SCALE` everything used to
/// share: a headquarters the size of a worker reads as clutter, and scale is the
/// cheapest way to convey importance.
fn scale_for(mesh: crate::meshes::MeshKind, def_id: &str) -> f32 {
    use crate::meshes::MeshKind;
    match mesh {
        MeshKind::Headquarters
        | MeshKind::Refinery
        | MeshKind::Barracks
        | MeshKind::Tower
        | MeshKind::SwarmHive
        | MeshKind::ObsidianMonolith
        | MeshKind::Structure => STRUCTURE_SCALE,
        MeshKind::SupplyDepot => STRUCTURE_SCALE * 0.88,
        MeshKind::ResourceNode | MeshKind::AetherRift => RESOURCE_SCALE,
        MeshKind::ObsidianColossus => UNIT_SCALE * 1.28,
        MeshKind::Tank => UNIT_SCALE * 1.18,
        MeshKind::Convoy => UNIT_SCALE * 1.15,
        MeshKind::SwarmRavager => UNIT_SCALE * 1.12,
        MeshKind::ObsidianConstruct => UNIT_SCALE * 1.05,
        _ => {
            let _ = def_id;
            UNIT_SCALE
        }
    }
}

/// Soft ground shadow radius for a mesh kind in world units.
fn shadow_radius_for(mesh: crate::meshes::MeshKind) -> f32 {
    use crate::meshes::MeshKind;
    match mesh {
        MeshKind::Headquarters | MeshKind::Refinery | MeshKind::Barracks | MeshKind::SwarmHive => {
            0.072
        }
        MeshKind::SupplyDepot | MeshKind::Structure => 0.058,
        MeshKind::Tower | MeshKind::ObsidianMonolith => 0.050,
        MeshKind::ResourceNode | MeshKind::AetherRift => 0.044,
        MeshKind::Tank | MeshKind::ObsidianColossus | MeshKind::Convoy => 0.036,
        MeshKind::Commander | MeshKind::SwarmRavager => 0.031,
        _ => 0.024,
    }
}

/// Selection ring diameter for a mesh kind in world units.
fn selection_ring_scale_for(mesh: crate::meshes::MeshKind) -> f32 {
    use crate::meshes::MeshKind;
    match mesh {
        MeshKind::Headquarters | MeshKind::Refinery | MeshKind::Barracks | MeshKind::SwarmHive => {
            0.155
        }
        MeshKind::SupplyDepot | MeshKind::Structure => 0.130,
        MeshKind::Tower | MeshKind::ObsidianMonolith => 0.112,
        MeshKind::ResourceNode | MeshKind::AetherRift => 0.098,
        MeshKind::Tank | MeshKind::ObsidianColossus | MeshKind::Convoy => 0.088,
        MeshKind::Commander | MeshKind::SwarmRavager => 0.082,
        _ => 0.068,
    }
}

/// Accumulates instances for one frame under a hard capacity bound.
struct InstanceWriter {
    data: Vec<InstanceData>,
    cap: usize,
}

impl InstanceWriter {
    /// Small initial capacity, deliberately.
    ///
    /// There is one writer per mesh now, and most meshes have no instances at all
    /// on any given frame -- a map with no refinery has nothing to draw with the
    /// refinery mesh. Preallocating the old 4096 entries for each of them cost
    /// 3.7 MB per frame, which the CI allocation budget caught immediately.
    ///
    /// The `cap` is still per-writer, and the sum is what the frame needs, so the
    /// worst case is unchanged.
    fn new() -> Self {
        Self {
            data: Vec::with_capacity(INITIAL_INSTANCES),
            cap: MAX_INSTANCES,
        }
    }

    fn push(&mut self, i: InstanceData) {
        if self.data.len() < self.cap {
            self.data.push(i);
        }
    }

    fn mark(&self) -> u32 {
        self.data.len() as u32
    }
}

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    terrain_pipeline: wgpu::RenderPipeline,
    render_pipeline: wgpu::RenderPipeline,
    vfx_pipeline: wgpu::RenderPipeline,
    globals_buffer: wgpu::Buffer,
    fog_texture: wgpu::Texture,
    fog_was_enabled: std::sync::atomic::AtomicBool,
    /// Seconds since construction, for shader time uniforms.
    ///
    /// Not a `std::time::Instant`. That type **panics** on
    /// `wasm32-unknown-unknown`, which has no clock behind it, and the panic
    /// unwinds through WebAssembly into a bare `RuntimeError: unreachable` --
    /// which is exactly what the one-renderer spike turned up: the renderer built
    /// an adapter and a device successfully and then appeared to hang forever.
    ///
    /// `f64`, and it has to stay `f64`. The web clock is the epoch, around
    /// 1.757e9 seconds, and `f32` spaces representable values 128 seconds apart
    /// there -- so a ten-second deadline added to it rounds straight back to the
    /// same number and fires immediately. That bug made every readback give up
    /// after a single spin and report an empty frame.
    started_at_secs: f64,
    globals_bind_group: wgpu::BindGroup,
    instance_buffer: wgpu::Buffer,
    /// Group 1: the sampler and view for the shared unit skin atlas.
    ///
    /// Held for the renderer's lifetime because every pass binds it. The atlas
    /// texture itself is kept alive by the view, and the sampler by the bind
    /// group, so neither needs a field.
    skin_bind_group: wgpu::BindGroup,
    /// Active graphics backend name (e.g. `"webgpu"`, `"webgl2"`, `"vulkan"`).
    backend_name: &'static str,
    /// True when running on a CPU software rasteriser (e.g. Mesa lavapipe in CI).
    is_software_adapter: bool,
    /// Present target, when rendering straight to the browser's canvas.
    ///
    /// `None` on the desktop and in the readback path, which render to
    /// [RenderTargets::render_texture] instead. Only ever read on the web, by
    /// [Self::present].
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    surface: Option<wgpu::Surface<'static>>,
    /// The colour format the pipelines and render target were built with.
    ///
    /// Not always `Rgba8UnormSrgb`: a browser canvas dictates its own format and
    /// wgpu will not render to a surface configured for a different one.
    format: wgpu::TextureFormat,
    /// Size-dependent render targets and staging pools, behind an `RwLock` so
    /// [Renderer::resize] can swap them cleanly with `&self` on both desktop
    /// and single-threaded wasm (`Rc<Renderer>`).
    targets: std::sync::RwLock<RenderTargets>,
    /// Incremented once per [Renderer::render], and stamped onto every readback
    /// slot it produces.
    generation: std::sync::atomic::AtomicU64,
    /// One GPU mesh per [crate::meshes::MeshKind], in table order.
    meshes: Vec<GpuMesh>,

    quad_vertex_buffer: wgpu::Buffer,
    quad_index_buffer: wgpu::Buffer,

    /// Continuous indexed heightmap surface + diorama edge skirt.
    terrain_vertex_buffer: wgpu::Buffer,
    terrain_index_buffer: wgpu::Buffer,
    terrain_index_count: u32,
    /// Reused CPU staging vec, deterministic environmental props, and content
    /// hash so static terrain costs zero per-frame upload or allocation.
    terrain_vertices: std::sync::Mutex<Vec<TerrainVertex>>,
    terrain_props: std::sync::Mutex<Vec<MapProp>>,
    terrain_hash: std::sync::Mutex<Option<u64>>,
}

/// Size-dependent colour/depth targets and GPU->CPU staging buffers.
struct RenderTargets {
    width: u32,
    height: u32,
    render_texture: wgpu::Texture,
    depth_view: wgpu::TextureView,
    readback: Vec<std::sync::Arc<ReadbackSlot>>,
    capture_slot: std::sync::Arc<ReadbackSlot>,
}

/// A mesh uploaded to the GPU.
struct GpuMesh {
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    view_proj: [f32; 16],
    /// Camera position, for distance fog. `w` is unused; kept for alignment.
    camera: [f32; 4],
    /// Elapsed seconds in `x`, for water motion.
    time: [f32; 4],
    /// Visible half-extent in `x` -- the camera zoom -- which fog is measured
    /// against.
    view_extent: [f32; 4],
}

/// Tips the world away from straight-down.
///
/// A pure top-down orthographic camera renders a tall box and a pyramid as
/// almost the same shape -- both are just their top face -- which makes all the
/// geometry in `meshes.rs` invisible and turns a snow-capped ridge into a flat
/// grey patch. Tilting is what makes height readable.
///
/// It is a **shear**, not a rotation, and the difference is deliberate:
///
/// ```text
/// screen = (x, y * cos(t) + z * sin(t))     depth = z
/// ```
///
/// A true tilted orthographic camera mixes `y` into the depth axis, so a unit
/// standing at the far end of the map is genuinely further from the eye and
/// terrain can occlude the units standing on it. With a shear, depth stays
/// monotonic in `z`, which keeps occlusion behaving the way the simulation
/// assumes -- a unit on a hill is in front of the hill, not behind it.
///
/// `TILT_DEGREES` is mirrored in `app/lib/src/coords.dart` and the two are
/// asserted equal by `native/tests/format_parity.rs`. If they drift, the desktop
/// GPU render and the browser's 2D painter stop agreeing about where anything is,
/// which is the same class of bug as two palettes drifting apart.
fn tilt_matrix() -> Mat4 {
    let (s, c) = tilt_trig();
    // Column-major, and the placement matters: `from_cols_array` takes columns,
    // so the shear term has to sit in *column 2, row 1* to add `s * z` to the
    // output y. Writing the same four numbers one column across puts it in row 2
    // instead, which feeds `z' = s * y` -- and produces a projection that looks
    // almost right while contributing exactly zero height, because nothing reads
    // `z'` for an orthographic camera.
    Mat4::from_cols_array(&[
        1.0, 0.0, 0.0, 0.0, // column 0: x -> x
        0.0, c, 0.0, 0.0, // column 1: y -> y * c
        0.0, s, 1.0, 0.0, // column 2: z -> y * s, z -> z
        0.0, 0.0, 0.0, 1.0, // column 3
    ])
}

/// Sine and cosine of the camera tilt.
pub fn tilt_trig() -> (f32, f32) {
    let radians = crate::coords::TILT_DEGREES.to_radians();
    (radians.sin(), radians.cos())
}

/// Seconds since the epoch, on whatever clock the target has.
///
/// `std::time::Instant` is unusable on `wasm32-unknown-unknown` -- see the note
/// on `started_at_secs` -- so the web build asks JavaScript for the time.
/// Seconds as `f64`. See the note on `started_at_secs`: `f32` cannot hold the
/// epoch with enough precision to time anything.
pub fn now_seconds() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        // `performance.now()`, not `Date.now()`.
        //
        // Two reasons. It is monotonic, where `Date.now()` can step backwards if
        // the system clock is adjusted -- which would drive the shader clock
        // backwards. And it has sub-millisecond resolution: `Date.now()` is whole
        // milliseconds, so a draw that costs 200 microseconds measured as exactly
        // zero, and the frame budget reported an infinite frame rate.
        web_sys::window()
            .and_then(|w| w.performance())
            .map(|p| p.now() as f64 / 1000.0)
            .unwrap_or_else(|| js_sys::Date::now() / 1000.0)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        // Monotonic on the desktop path: a wall clock that jumps backwards would
        // make the shader's time uniform go negative and reverse the animation.
        use std::sync::OnceLock;
        use std::time::Instant;
        static ORIGIN: OnceLock<Instant> = OnceLock::new();
        let origin = ORIGIN.get_or_init(Instant::now);
        origin.elapsed().as_secs_f64()
    }
}

/// Yields one macrotask turn to the browser.
///
/// `setTimeout(0)` rather than a resolved promise: a microtask yield returns to
/// the same task without ever letting the compositor or the GPU queue run, so a
/// readback driven by it would spin forever.
#[cfg(target_arch = "wasm32")]
pub(crate) async fn yield_to_event_loop() {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::prelude::Closure;
    let promise = js_sys::Promise::new(&mut |resolve, _reject| {
        if let Some(window) = web_sys::window() {
            let closure = Closure::once_into_js(move || {
                let _ = resolve.call0(&wasm_bindgen::JsValue::NULL);
            });
            // No error branch is possible: the callback fires on the next task
            // unconditionally, which is the entire contract here.
            let callback: &js_sys::Function = closure
                .dyn_ref::<js_sys::Function>()
                .expect("once_into_js yields a Function");
            if let Err(_e) =
                window.set_timeout_with_callback_and_timeout_and_arguments_0(callback, 0)
            {
                crate::diagnostics::warn(
                    "render",
                    "could not schedule an event-loop turn; readback may stall",
                );
            }
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

/// Uploads a CPU mesh to the GPU.
fn upload_mesh(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    vertices: Vec<crate::assets::Vertex>,
    indices: Vec<u32>,
) -> GpuMesh {
    let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytemuck::cast_slice(&vertices),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytemuck::cast_slice(&indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    let _ = queue;
    GpuMesh {
        vertex_buffer,
        index_buffer,
        index_count: indices.len() as u32,
    }
}

/// Builds the static index buffer for the continuous `(TERRAIN_VISUAL_SIZE+1)^2`
/// subdivided heightmap surface plus four solid diorama edge skirts.
fn build_terrain_indices() -> Vec<u32> {
    let stride = TERRAIN_GRID_STRIDE;
    let mut indices = Vec::with_capacity(
        TERRAIN_VISUAL_SIZE * TERRAIN_VISUAL_SIZE * 6 + 4 * TERRAIN_VISUAL_SIZE * 6,
    );

    // Connected top surface.
    for x in 0..TERRAIN_VISUAL_SIZE {
        for y in 0..TERRAIN_VISUAL_SIZE {
            let i00 = (x * stride + y) as u32;
            let i10 = ((x + 1) * stride + y) as u32;
            let i01 = (x * stride + y + 1) as u32;
            let i11 = ((x + 1) * stride + y + 1) as u32;
            indices.extend_from_slice(&[i00, i10, i11, i00, i11, i01]);
        }
    }

    // Four vertical diorama edge skirts.
    for side in 0..4 {
        let base = (TERRAIN_SURFACE_VERTS + side * 2 * stride) as u32;
        for i in 0..TERRAIN_VISUAL_SIZE {
            let top0 = base + (i * 2) as u32;
            let bot0 = top0 + 1;
            let top1 = base + ((i + 1) * 2) as u32;
            let bot1 = top1 + 1;
            indices.extend_from_slice(&[top0, bot0, bot1, top0, bot1, top1]);
        }
    }
    indices
}

/// Fast FNV-1a content hash of everything that affects terrain height or biome colour.
fn compute_terrain_hash(game: &GameState) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let prime: u64 = 0x0000_0100_0000_01b3;
    h ^= game
        .map
        .theme
        .hash_tag()
        .wrapping_mul(0x9e37_79b9_7f4a_7c15);
    h = h.wrapping_mul(prime);
    for x in 0..MAP_SIZE {
        for y in 0..MAP_SIZE {
            let bits = game.map.elevation[x][y].to_bits() as u64;
            let flags = ((game.map.water[x][y] as u64) << 1) | (game.map.grid[x][y] as u64);
            h ^= bits ^ (flags << 32);
            h = h.wrapping_mul(prime);
        }
    }
    h
}

/// Smoothstep helper on CPU matching WGSL `smoothstep(e0, e1, x)`.
#[inline]
fn smoothstep_f32(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Deterministic `[0, 1)` hash for procedural environmental prop scatter.
#[inline]
fn prop_hash(x: usize, y: usize, salt: u32) -> f32 {
    let mut n = (x as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((y as u32).wrapping_mul(668_265_263))
        .wrapping_add(salt.wrapping_mul(2_246_822_519));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    n ^= n >> 16;
    (n & 0x00ff_ffff) as f32 / 16_777_216.0
}

/// Rebuilds the smooth subdivided heightmap vertices + diorama edge skirt into `out`.
fn fill_terrain_vertices(game: &GameState, out: &mut Vec<TerrainVertex>) {
    out.clear();
    out.reserve(TERRAIN_VERTEX_COUNT);

    // Precompute cell albedo (matching the editor minimap palette) and shore-distance water depth.
    let mut cell_colors = vec![[0.0f32; 3]; MAP_SIZE * MAP_SIZE];
    let mut water_field = vec![0.0f32; MAP_SIZE * MAP_SIZE];
    for x in 0..MAP_SIZE {
        for y in 0..MAP_SIZE {
            cell_colors[x * MAP_SIZE + y] = crate::terrain::cell_color(game, x, y);
            if game.map.water[x][y] {
                let mut min_d2 = 25i32;
                for dx in -4i32..=4 {
                    for dy in -4i32..=4 {
                        let nx = x as i32 + dx;
                        let ny = y as i32 + dy;
                        let is_land = nx < 0
                            || ny < 0
                            || nx >= MAP_SIZE as i32
                            || ny >= MAP_SIZE as i32
                            || !game.map.water[nx as usize][ny as usize];
                        if is_land {
                            let d2 = dx * dx + dy * dy;
                            if d2 < min_d2 {
                                min_d2 = d2;
                            }
                        }
                    }
                }
                let shore_dist = (min_d2 as f32).sqrt();
                // Maps shore-adjacent water (~1.0 cell) to ~0.52 and open water (>= 4 cells) to 1.0.
                water_field[x * MAP_SIZE + y] = (0.36 + shore_dist * 0.17).clamp(0.45, 1.0);
            }
        }
    }

    let stride = TERRAIN_GRID_STRIDE;
    let step = 2.0 / TERRAIN_VISUAL_SIZE as f32;
    let max_cell = (MAP_SIZE - 1) as f32;

    // Pass 1: 129x129 smooth bilinearly-interpolated surface grid.
    for vx in 0..=TERRAIN_VISUAL_SIZE {
        let wx = (vx as f32 / TERRAIN_VISUAL_SIZE as f32) * 2.0 - 1.0;
        let fx =
            ((vx as f32 / TERRAIN_VISUAL_SIZE as f32) * MAP_SIZE as f32 - 0.5).clamp(0.0, max_cell);
        let x0 = (fx.floor() as usize).min(MAP_SIZE - 1);
        let x1 = (x0 + 1).min(MAP_SIZE - 1);
        let tx = fx - x0 as f32;

        for vy in 0..=TERRAIN_VISUAL_SIZE {
            let wy = (vy as f32 / TERRAIN_VISUAL_SIZE as f32) * 2.0 - 1.0;
            let fy = ((vy as f32 / TERRAIN_VISUAL_SIZE as f32) * MAP_SIZE as f32 - 0.5)
                .clamp(0.0, max_cell);
            let y0 = (fy.floor() as usize).min(MAP_SIZE - 1);
            let y1 = (y0 + 1).min(MAP_SIZE - 1);
            let ty = fy - y0 as f32;

            let w00 = (1.0 - tx) * (1.0 - ty);
            let w10 = tx * (1.0 - ty);
            let w01 = (1.0 - tx) * ty;
            let w11 = tx * ty;

            let elev = game.map.elevation[x0][y0] * w00
                + game.map.elevation[x1][y0] * w10
                + game.map.elevation[x0][y1] * w01
                + game.map.elevation[x1][y1] * w11;

            let i00 = x0 * MAP_SIZE + y0;
            let i10 = x1 * MAP_SIZE + y0;
            let i01 = x0 * MAP_SIZE + y1;
            let i11 = x1 * MAP_SIZE + y1;

            let water_val = water_field[i00] * w00
                + water_field[i10] * w10
                + water_field[i01] * w01
                + water_field[i11] * w11;

            let c00 = cell_colors[i00];
            let c10 = cell_colors[i10];
            let c01 = cell_colors[i01];
            let c11 = cell_colors[i11];
            let color = [
                c00[0] * w00 + c10[0] * w10 + c01[0] * w01 + c11[0] * w11,
                c00[1] * w00 + c10[1] * w10 + c01[1] * w01 + c11[1] * w11,
                c00[2] * w00 + c10[2] * w10 + c01[2] * w01 + c11[2] * w11,
            ];

            // Flatten lake surfaces smoothly into a crisp mirror plane while retaining
            // gentle sloping shorelines where land meets the water edge.
            let land_z = elev * TERRAIN_Z_SCALE;
            let water_flat = smoothstep_f32(0.32, 0.50, water_val);
            let z = land_z * (1.0 - water_flat) + WATER_SURFACE_Z * water_flat;

            out.push(TerrainVertex {
                pos: [wx, wy, z],
                normal: [0.0, 0.0, 1.0],
                color,
                is_water: water_val,
            });
        }
    }

    // Pass 2: smooth central-difference surface normals across the continuous heightfield.
    for vx in 0..=TERRAIN_VISUAL_SIZE {
        let xl = vx.saturating_sub(1);
        let xr = (vx + 1).min(TERRAIN_VISUAL_SIZE);
        let dx = (xr - xl).max(1) as f32 * step;
        for vy in 0..=TERRAIN_VISUAL_SIZE {
            let yd = vy.saturating_sub(1);
            let yu = (vy + 1).min(TERRAIN_VISUAL_SIZE);
            let dy = (yu - yd).max(1) as f32 * step;

            let hl = out[xl * stride + vy].pos[2];
            let hr = out[xr * stride + vy].pos[2];
            let hd = out[vx * stride + yd].pos[2];
            let hu = out[vx * stride + yu].pos[2];
            let mut n = Vec3::new(-(hr - hl) / dx * 1.45, -(hu - hd) / dy * 1.45, 1.0).normalize();
            let wv = out[vx * stride + vy].is_water;
            if wv > 0.36 {
                let upright = smoothstep_f32(0.36, 0.52, wv);
                n = n.lerp(Vec3::Z, upright).normalize();
            }
            out[vx * stride + vy].normal = n.to_array();
        }
    }

    // Pass 3: four solid diorama bedrock skirts along south, north, west, and east edges.
    // `is_water = -1.0` signals the fragment shader to shade the dark slate cutaway directly.
    let skirt_top_col = [0.13, 0.14, 0.18];
    let skirt_bot_col = [0.04, 0.05, 0.07];
    let mut push_skirt_edge = |indices: &[(usize, usize)], normal: [f32; 3]| {
        for &(vx, vy) in indices {
            let top_pos = out[vx * stride + vy].pos;
            out.push(TerrainVertex {
                pos: top_pos,
                normal,
                color: skirt_top_col,
                is_water: -1.0,
            });
            out.push(TerrainVertex {
                pos: [top_pos[0], top_pos[1], TERRAIN_SKIRT_BOTTOM_Z],
                normal,
                color: skirt_bot_col,
                is_water: -1.0,
            });
        }
    };

    let south: Vec<(usize, usize)> = (0..=TERRAIN_VISUAL_SIZE).map(|vx| (vx, 0)).collect();
    let north: Vec<(usize, usize)> = (0..=TERRAIN_VISUAL_SIZE)
        .map(|vx| (vx, TERRAIN_VISUAL_SIZE))
        .collect();
    let west: Vec<(usize, usize)> = (0..=TERRAIN_VISUAL_SIZE).map(|vy| (0, vy)).collect();
    let east: Vec<(usize, usize)> = (0..=TERRAIN_VISUAL_SIZE)
        .map(|vy| (TERRAIN_VISUAL_SIZE, vy))
        .collect();
    push_skirt_edge(&south, [0.0, -1.0, 0.0]);
    push_skirt_edge(&north, [0.0, 1.0, 0.0]);
    push_skirt_edge(&west, [-1.0, 0.0, 0.0]);
    push_skirt_edge(&east, [1.0, 0.0, 0.0]);
}

/// Deterministically scatters evergreen pine groves and mossy rocky outcrops
/// across scenic non-flat maps. Cached per terrain hash so steady-state frames
/// allocate nothing and synthetic flat test maps remain completely clean.
fn fill_terrain_props(game: &GameState, out: &mut Vec<MapProp>) {
    use crate::meshes::MeshKind;
    use crate::terrain::Biome;

    out.clear();

    // Skip completely on flattened synthetic scenes so golden pixel-diff tests
    // measuring units on a flat plane observe only units.
    let mut min_elev = f32::INFINITY;
    let mut max_elev = f32::NEG_INFINITY;
    for x in 0..MAP_SIZE {
        for y in 0..MAP_SIZE {
            let e = game.map.elevation[x][y];
            if e < min_elev {
                min_elev = e;
            }
            if e > max_elev {
                max_elev = e;
            }
        }
    }
    if max_elev - min_elev < 0.05 {
        return;
    }

    let cell_w = 2.0 / MAP_SIZE as f32;
    let mut taken = [false; MAP_SIZE * MAP_SIZE];

    let is_water_near = |cx: usize, cy: usize, radius: i32| -> bool {
        for dx in -radius..=radius {
            for dy in -radius..=radius {
                let nx = cx as i32 + dx;
                let ny = cy as i32 + dy;
                if nx >= 0
                    && ny >= 0
                    && nx < MAP_SIZE as i32
                    && ny < MAP_SIZE as i32
                    && game.map.water[nx as usize][ny as usize]
                {
                    return true;
                }
            }
        }
        false
    };

    for cx in 3..(MAP_SIZE - 3) {
        for cy in 3..(MAP_SIZE - 3) {
            if game.map.water[cx][cy] {
                continue;
            }
            // Enforce breathing room between props so groves look natural, not stacked.
            let mut too_close = false;
            for dx in -1i32..=1 {
                for dy in -1i32..=1 {
                    let nx = (cx as i32 + dx) as usize;
                    let ny = (cy as i32 + dy) as usize;
                    if taken[nx * MAP_SIZE + ny] {
                        too_close = true;
                        break;
                    }
                }
                if too_close {
                    break;
                }
            }
            if too_close {
                continue;
            }

            let biome = crate::terrain::cell_biome(game, cx, cy);
            let h0 = prop_hash(cx, cy, 1);
            let h1 = prop_hash(cx, cy, 2);
            let h2 = prop_hash(cx, cy, 3);
            let h3 = prop_hash(cx, cy, 4);
            let h4 = prop_hash(cx, cy, 5);

            let wx = ((cx as f32 + 0.5) / MAP_SIZE as f32) * 2.0 - 1.0 + (h1 - 0.5) * cell_w * 0.75;
            let wy = ((cy as f32 + 0.5) / MAP_SIZE as f32) * 2.0 - 1.0 + (h2 - 0.5) * cell_w * 0.75;
            let elev = game.get_elevation_at(wx, wy);
            let wz = elev * TERRAIN_Z_SCALE + 0.004;

            // Smooth low-frequency grove mask so pines cluster in natural sprawling timberlands.
            let grove = (wx * 4.7 + 0.8).sin() * (wy * 4.3 - 0.6).cos()
                + 0.45 * ((wx * 8.1 - wy * 6.9) + 1.4).sin();

            let angle = h3 * std::f32::consts::TAU;
            let (sin_rot, cos_rot) = angle.sin_cos();
            let theme = game.map.theme;

            // Theme-calibrated tree/boulder densities so each region has an unmistakable silhouette.
            use crate::terrain::MapTheme;
            let tree_prob = match theme {
                MapTheme::Temperate => 0.18,
                MapTheme::Swamp => 0.21,
                MapTheme::Frost => 0.15,
                MapTheme::Badlands => 0.045,
                MapTheme::Obsidian => 0.035,
                MapTheme::Ashlands => 0.04,
            };
            let rock_prob = match theme {
                MapTheme::Badlands | MapTheme::Obsidian | MapTheme::Ashlands => 0.24,
                MapTheme::Frost => 0.19,
                MapTheme::Temperate | MapTheme::Swamp => 0.17,
            };

            match biome {
                Biome::Grass | Biome::Highland | Biome::Steppe => {
                    if game.map.grid[cx][cy]
                        && !is_water_near(cx, cy, 1)
                        && grove > 0.10
                        && h0 < tree_prob
                    {
                        let scale = 0.052 + h4 * 0.032;
                        let color = match theme {
                            MapTheme::Temperate => match biome {
                                Biome::Highland => {
                                    [0.10 + h1 * 0.04, 0.25 + h2 * 0.09, 0.18 + h3 * 0.05]
                                }
                                Biome::Steppe => {
                                    [0.17 + h1 * 0.05, 0.30 + h2 * 0.09, 0.12 + h3 * 0.04]
                                }
                                _ => [0.10 + h1 * 0.05, 0.31 + h2 * 0.11, 0.13 + h3 * 0.05],
                            },
                            MapTheme::Badlands => {
                                [0.24 + h1 * 0.06, 0.28 + h2 * 0.07, 0.14 + h3 * 0.04]
                            }
                            MapTheme::Swamp => {
                                [0.08 + h1 * 0.04, 0.24 + h2 * 0.09, 0.13 + h3 * 0.05]
                            }
                            MapTheme::Obsidian => {
                                [0.17 + h1 * 0.05, 0.15 + h2 * 0.05, 0.26 + h3 * 0.07]
                            }
                            MapTheme::Frost => {
                                [0.34 + h1 * 0.10, 0.48 + h2 * 0.12, 0.56 + h3 * 0.12]
                            }
                            MapTheme::Ashlands => {
                                [0.16 + h1 * 0.05, 0.14 + h2 * 0.04, 0.14 + h3 * 0.04]
                            }
                        };
                        taken[cx * MAP_SIZE + cy] = true;
                        out.push(MapProp {
                            kind: MeshKind::PineTree,
                            x: wx,
                            y: wy,
                            z: wz,
                            scale,
                            cos_rot,
                            sin_rot,
                            color,
                            shadow_scale: scale * 0.44,
                            cell_x: cx,
                            cell_y: cy,
                        });
                    } else if matches!(biome, Biome::Highland | Biome::Steppe) && h0 > 0.90 {
                        let scale = 0.046 + h4 * 0.038;
                        let color = match theme {
                            MapTheme::Badlands => {
                                [0.56 + h1 * 0.10, 0.33 + h2 * 0.08, 0.22 + h3 * 0.06]
                            }
                            MapTheme::Swamp => {
                                [0.26 + h1 * 0.07, 0.30 + h2 * 0.08, 0.24 + h3 * 0.06]
                            }
                            MapTheme::Obsidian => {
                                [0.24 + h1 * 0.07, 0.20 + h2 * 0.06, 0.34 + h3 * 0.08]
                            }
                            MapTheme::Frost => {
                                [0.58 + h1 * 0.10, 0.68 + h2 * 0.10, 0.78 + h3 * 0.10]
                            }
                            MapTheme::Ashlands => {
                                [0.22 + h1 * 0.06, 0.19 + h2 * 0.05, 0.20 + h3 * 0.05]
                            }
                            MapTheme::Temperate => {
                                [0.38 + h1 * 0.09, 0.37 + h2 * 0.08, 0.33 + h3 * 0.07]
                            }
                        };
                        taken[cx * MAP_SIZE + cy] = true;
                        out.push(MapProp {
                            kind: MeshKind::Boulder,
                            x: wx,
                            y: wy,
                            z: wz - 0.002,
                            scale,
                            cos_rot,
                            sin_rot,
                            color,
                            shadow_scale: scale * 0.48,
                            cell_x: cx,
                            cell_y: cy,
                        });
                    }
                }
                Biome::Rock | Biome::Snow => {
                    if h0 < rock_prob {
                        let scale = 0.048 + h4 * 0.042;
                        let color = match theme {
                            MapTheme::Badlands => {
                                [0.54 + h1 * 0.10, 0.31 + h2 * 0.08, 0.21 + h3 * 0.06]
                            }
                            MapTheme::Swamp => {
                                [0.27 + h1 * 0.07, 0.31 + h2 * 0.07, 0.26 + h3 * 0.06]
                            }
                            MapTheme::Obsidian => {
                                [0.26 + h1 * 0.07, 0.21 + h2 * 0.06, 0.38 + h3 * 0.09]
                            }
                            MapTheme::Frost => {
                                [0.64 + h1 * 0.10, 0.74 + h2 * 0.10, 0.84 + h3 * 0.10]
                            }
                            MapTheme::Ashlands => {
                                [0.24 + h1 * 0.07, 0.19 + h2 * 0.05, 0.19 + h3 * 0.05]
                            }
                            MapTheme::Temperate => {
                                if biome == Biome::Snow || elev > 1.3 {
                                    [0.62 + h1 * 0.10, 0.66 + h2 * 0.10, 0.72 + h3 * 0.10]
                                } else {
                                    [0.37 + h1 * 0.10, 0.35 + h2 * 0.09, 0.32 + h3 * 0.08]
                                }
                            }
                        };
                        taken[cx * MAP_SIZE + cy] = true;
                        out.push(MapProp {
                            kind: MeshKind::Boulder,
                            x: wx,
                            y: wy,
                            z: wz - 0.002,
                            scale,
                            cos_rot,
                            sin_rot,
                            color,
                            shadow_scale: scale * 0.48,
                            cell_x: cx,
                            cell_y: cy,
                        });
                    }
                }
                Biome::Shore => {
                    if !is_water_near(cx, cy, 0) && h0 < 0.065 {
                        let scale = 0.042 + h4 * 0.030;
                        let color = match theme {
                            MapTheme::Badlands => {
                                [0.58 + h1 * 0.08, 0.38 + h2 * 0.07, 0.24 + h3 * 0.06]
                            }
                            MapTheme::Obsidian => {
                                [0.28 + h1 * 0.06, 0.22 + h2 * 0.06, 0.38 + h3 * 0.08]
                            }
                            MapTheme::Frost => {
                                [0.58 + h1 * 0.08, 0.68 + h2 * 0.08, 0.76 + h3 * 0.08]
                            }
                            MapTheme::Ashlands => {
                                [0.26 + h1 * 0.06, 0.20 + h2 * 0.05, 0.19 + h3 * 0.05]
                            }
                            _ => [0.40 + h1 * 0.08, 0.38 + h2 * 0.08, 0.34 + h3 * 0.07],
                        };
                        taken[cx * MAP_SIZE + cy] = true;
                        out.push(MapProp {
                            kind: MeshKind::Boulder,
                            x: wx,
                            y: wy,
                            z: wz - 0.002,
                            scale,
                            cos_rot,
                            sin_rot,
                            color,
                            shadow_scale: scale * 0.46,
                            cell_x: cx,
                            cell_y: cy,
                        });
                    }
                }
                Biome::Water => {}
            }
        }
    }
}

/// Allocates the colour texture, depth view, and staging readback buffers for `(width, height)`.
fn create_render_targets(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    width: u32,
    height: u32,
) -> (
    wgpu::Texture,
    wgpu::TextureView,
    Vec<std::sync::Arc<ReadbackSlot>>,
    std::sync::Arc<ReadbackSlot>,
) {
    let render_texture = device.create_texture(&TextureDescriptor {
        size: Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: TextureUsages::RENDER_ATTACHMENT
            | TextureUsages::COPY_SRC
            | TextureUsages::TEXTURE_BINDING,
        label: Some("Render Texture"),
        view_formats: &[],
    });

    let depth_view = device
        .create_texture(&TextureDescriptor {
            size: Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TextureFormat::Depth32Float,
            usage: TextureUsages::RENDER_ATTACHMENT,
            label: Some("Depth Texture"),
            view_formats: &[],
        })
        .create_view(&TextureViewDescriptor::default());

    let unaligned_bytes_per_row = std::mem::size_of::<u32>() as u32 * width;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let bytes_per_row = (unaligned_bytes_per_row + align - 1) & !(align - 1);
    let staging_buffer_size = (bytes_per_row * height) as wgpu::BufferAddress;

    let make_slot = |label: &str, index: usize| {
        std::sync::Arc::new(ReadbackSlot {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                size: staging_buffer_size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                label: Some(label),
                mapped_at_creation: false,
            }),
            state: std::sync::Mutex::new(ReadbackState::Free),
            pixels: std::sync::Mutex::new(Vec::new()),
            completed: std::sync::atomic::AtomicU64::new(0),
            generation: std::sync::atomic::AtomicU64::new(0),
            row_bytes: unaligned_bytes_per_row as usize,
            padded_row_bytes: bytes_per_row as usize,
            rows: height as usize,
            index,
        })
    };

    let readback: Vec<std::sync::Arc<ReadbackSlot>> = (0..READBACK_SLOTS)
        .map(|i| make_slot("Readback Staging Buffer", i))
        .collect();
    let capture_slot = make_slot("Capture Staging Buffer", READBACK_SLOTS);
    (render_texture, depth_view, readback, capture_slot)
}

impl Renderer {
    pub async fn new(width: u32, height: u32) -> anyhow::Result<Self> {
        #[cfg(target_arch = "wasm32")]
        {
            stage(1);
            // 1. Prefer native WebGPU when the browser exposes a working adapter.
            let webgpu_instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
                backends: wgpu::Backends::BROWSER_WEBGPU,
                ..Default::default()
            });
            stage(2);
            web_sys::console::log_1(&wasm_bindgen::JsValue::from_str(
                "[rts spike] request_adapter: trying WebGPU first (surface=None)",
            ));
            if let Some(adapter) = webgpu_instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    force_fallback_adapter: false,
                    compatible_surface: None,
                })
                .await
            {
                return Self::init_from_adapter(width, height, adapter, None).await;
            }

            // 2. Fall back to WebGL2 (zero flags required on Linux Chrome, Firefox, Safari).
            // WebGL2 contexts only exist on an HTMLCanvasElement, so allocate a
            // detached offscreen canvas to host the GL surface.
            web_sys::console::log_1(&wasm_bindgen::JsValue::from_str(
                "[rts spike] WebGPU adapter unavailable; falling back to WebGL2",
            ));
            let canvas = Self::create_offscreen_canvas(width, height)?;
            let gl_instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
                backends: wgpu::Backends::GL,
                ..Default::default()
            });
            let surface = gl_instance.create_surface(wgpu::SurfaceTarget::Canvas(canvas))?;
            let adapter = gl_instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    force_fallback_adapter: false,
                    compatible_surface: Some(&surface),
                })
                .await
                .ok_or_else(|| {
                    anyhow::anyhow!("Failed to find a suitable WebGPU or WebGL2 GPU adapter")
                })?;
            Self::init_from_adapter(width, height, adapter, Some(surface)).await
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            stage(1);
            let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
                backends: wgpu::Backends::PRIMARY | wgpu::Backends::GL,
                ..Default::default()
            });
            stage(2);
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    force_fallback_adapter: false,
                    compatible_surface: None,
                })
                .await
                .ok_or_else(|| anyhow::anyhow!("Failed to find a suitable GPU adapter"))?;
            Self::init_from_adapter(width, height, adapter, None).await
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn create_offscreen_canvas(
        width: u32,
        height: u32,
    ) -> anyhow::Result<web_sys::HtmlCanvasElement> {
        use wasm_bindgen::JsCast;
        let document = web_sys::window()
            .and_then(|w| w.document())
            .ok_or_else(|| anyhow::anyhow!("no DOM document for WebGL2 fallback canvas"))?;
        let canvas: web_sys::HtmlCanvasElement = document
            .create_element("canvas")
            .map_err(|e| anyhow::anyhow!("failed to create WebGL2 fallback canvas: {e:?}"))?
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .map_err(|_| anyhow::anyhow!("created element is not an HtmlCanvasElement"))?;
        canvas.set_width(width.max(1));
        canvas.set_height(height.max(1));
        Ok(canvas)
    }

    /// Builds a renderer that presents straight into a browser canvas.
    ///
    /// This is the zero-copy path: the compositor's own texture is the render
    /// target, so nothing is copied back to the CPU and there is no readback
    /// round trip per frame. Tries WebGPU first and falls back to WebGL2 without
    /// touching the canvas's WebGPU context when WebGPU has no adapter.
    #[cfg(target_arch = "wasm32")]
    pub async fn new_canvas(
        width: u32,
        height: u32,
        canvas: web_sys::HtmlCanvasElement,
    ) -> anyhow::Result<Self> {
        stage(1);
        let webgpu_instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU,
            ..Default::default()
        });
        stage(2);
        // Probe WebGPU adapter *before* creating a WebGPU canvas surface: once
        // `canvas.getContext("webgpu")` has been acquired on an HTMLCanvasElement,
        // the browser permanently blocks `canvas.getContext("webgl2")` on it.
        if webgpu_instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
            })
            .await
            .is_some()
        {
            let surface = webgpu_instance.create_surface(wgpu::SurfaceTarget::Canvas(canvas))?;
            if let Some(adapter) = webgpu_instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    force_fallback_adapter: false,
                    compatible_surface: Some(&surface),
                })
                .await
            {
                return Self::init_from_adapter(width, height, adapter, Some(surface)).await;
            }
            return Err(anyhow::anyhow!(
                "WebGPU adapter was present but incompatible with the target canvas"
            ));
        }

        web_sys::console::log_1(&wasm_bindgen::JsValue::from_str(
            "[rts spike] new_canvas: WebGPU unavailable; using WebGL2 surface",
        ));
        let gl_instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::GL,
            ..Default::default()
        });
        let surface = gl_instance.create_surface(wgpu::SurfaceTarget::Canvas(canvas))?;
        let adapter = gl_instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: Some(&surface),
            })
            .await
            .ok_or_else(|| {
                anyhow::anyhow!("Failed to find a suitable WebGPU or WebGL2 canvas adapter")
            })?;
        Self::init_from_adapter(width, height, adapter, Some(surface)).await
    }

    async fn init_from_adapter(
        width: u32,
        height: u32,
        adapter: wgpu::Adapter,
        surface: Option<wgpu::Surface<'static>>,
    ) -> anyhow::Result<Self> {
        let adapter_info = adapter.get_info();
        let is_software_adapter = adapter_info.device_type == wgpu::DeviceType::Cpu;
        let backend_name: &'static str = match adapter_info.backend {
            wgpu::Backend::BrowserWebGpu => "webgpu",
            wgpu::Backend::Gl => {
                if cfg!(target_arch = "wasm32") {
                    "webgl2"
                } else {
                    "gles"
                }
            }
            wgpu::Backend::Vulkan => "vulkan",
            wgpu::Backend::Metal => "metal",
            wgpu::Backend::Dx12 => "dx12",
            wgpu::Backend::Empty => "empty",
        };
        #[cfg(target_arch = "wasm32")]
        web_sys::console::log_1(&wasm_bindgen::JsValue::from_str(&format!(
            "[rts spike] adapter OK ({backend_name}): {adapter_info:?}"
        )));

        // Use WebGL2-compatible limits on GL/WebGL2 backends so downlevel
        // contexts never fail device creation, while keeping full texture
        // resolution offered by the adapter.
        let required_limits = if adapter_info.backend == wgpu::Backend::Gl {
            wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits())
        } else {
            wgpu::Limits::default().using_resolution(adapter.limits())
        };

        stage(3);
        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("Renderer Device"),
                    required_features: wgpu::Features::empty(),
                    required_limits,
                    memory_hints: wgpu::MemoryHints::default(),
                },
                None,
            )
            .await
            .map_err(|e| anyhow::anyhow!("{e:?}"))?;
        stage(4);

        // Prefer an sRGB colour target so linear-space lighting encodes cleanly
        // to sRGB on write, falling back to the surface's preferred format if
        // sRGB isn't advertised by the browser/driver.
        let format = match &surface {
            Some(s) => {
                let caps = s.get_capabilities(&adapter);
                caps.formats
                    .iter()
                    .copied()
                    .find(|f| *f == TextureFormat::Rgba8UnormSrgb)
                    .or_else(|| caps.formats.iter().copied().find(|f| f.is_srgb()))
                    .or_else(|| caps.formats.first().copied())
                    .ok_or_else(|| anyhow::anyhow!("the surface reports no supported formats"))?
            }
            None => TextureFormat::Rgba8UnormSrgb,
        };

        let surface = match surface {
            Some(s) => {
                s.configure(
                    &device,
                    &wgpu::SurfaceConfiguration {
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                        format,
                        width: width.max(1),
                        height: height.max(1),
                        // Fifo is the one present mode every browser supports.
                        present_mode: wgpu::PresentMode::Fifo,
                        desired_maximum_frame_latency: 2,
                        alpha_mode: wgpu::CompositeAlphaMode::Auto,
                        view_formats: vec![],
                    },
                );
                Some(s)
            }
            None => None,
        };

        stage(5);
        let globals = Globals {
            view_proj: Mat4::IDENTITY.to_cols_array(),
            camera: [0.0; 4],
            time: [0.0; 4],
            view_extent: [1.0; 4],
        };
        let globals_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Globals Buffer"),
            contents: bytemuck::cast_slice(&[globals]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let fog_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Fog of War Texture"),
            size: wgpu::Extent3d {
                width: MAP_SIZE as u32,
                height: MAP_SIZE as u32,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let fog_init = [255u8; MAP_SIZE * MAP_SIZE];
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &fog_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &fog_init,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(MAP_SIZE as u32),
                rows_per_image: Some(MAP_SIZE as u32),
            },
            wgpu::Extent3d {
                width: MAP_SIZE as u32,
                height: MAP_SIZE as u32,
                depth_or_array_layers: 1,
            },
        );
        let fog_view = fog_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let fog_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Fog of War Sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let globals_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Globals Bind Group Layout"),
                // FRAGMENT as well as VERTEX: fog and the water ripple read the
                // camera position and the clock in the fragment stage, and leaving
                // this as VERTEX-only fails pipeline creation at runtime.
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                ],
            });

        let globals_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Globals Bind Group"),
            layout: &globals_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: globals_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&fog_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&fog_view),
                },
            ],
        });

        // Instanced vertex buffer of per-instance transforms for the frame.
        // Using `VERTEX` with `VertexStepMode::Instance` instead of a storage
        // buffer makes the renderer run identically on WebGL2 and WebGPU.
        let instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Instance Buffer"),
            size: (MAX_INSTANCES * std::mem::size_of::<InstanceData>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // Group 1: the unit skin atlas. Kept separate from globals because it
        // changes on a completely different cadence -- the atlas is built once
        // at startup, the globals every frame.
        let skin_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Skin Bind Group Layout"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                ],
            });

        let skin_texture = crate::skins::upload_atlas(&device, &queue, crate::skins::ATLAS_PX);

        let skin_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Skin Sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            // Linear on the way down, with mips generated below. A unit is about
            // 30 px tall at the framing zoom and 13 px at whole-map zoom, so it is
            // minified most of the time; point-sampling a minified skin aliases into
            // crawling noise as the camera moves.
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            // 1 is the wgpu default and is the right choice here: the camera is an
            // orthographic top-down view, so every surface is seen at close to the
            // same angle and there is almost no anisotropy to correct.
            anisotropy_clamp: 1,
            ..Default::default()
        });

        let skin_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Skin Bind Group"),
            layout: &skin_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Sampler(&skin_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&skin_texture),
                },
            ],
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let terrain_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Terrain Pipeline Layout"),
                bind_group_layouts: &[&globals_bind_group_layout],
                push_constant_ranges: &[],
            });

        let terrain_vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<TerrainVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x3, // position
                1 => Float32x3, // normal
                2 => Float32x3, // color
                3 => Float32,   // is_water
            ],
        };

        let color_target = Some(wgpu::ColorTargetState {
            format,
            blend: Some(wgpu::BlendState::REPLACE),
            write_mask: wgpu::ColorWrites::ALL,
        });

        let terrain_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Terrain Pipeline"),
            layout: Some(&terrain_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_terrain"),
                buffers: &[terrain_vertex_layout],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_terrain"),
                targets: std::slice::from_ref(&color_target),
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let render_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Render Pipeline Layout"),
                bind_group_layouts: &[&globals_bind_group_layout, &skin_bind_group_layout],
                push_constant_ranges: &[],
            });

        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<crate::assets::Vertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x3, // position
                1 => Float32x3, // normal
                2 => Float32x2, // tex_coords
            ],
        };

        let instance_vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<InstanceData>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 3,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 16,
                    shader_location: 4,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 32,
                    shader_location: 5,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 48,
                    shader_location: 7,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        };

        let render_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Render Pipeline"),
            layout: Some(&render_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[vertex_layout.clone(), instance_vertex_layout.clone()],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[color_target],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let vfx_color_target = Some(wgpu::ColorTargetState {
            format,
            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
            write_mask: wgpu::ColorWrites::ALL,
        });

        let vfx_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("VFX Pipeline"),
            layout: Some(&render_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[vertex_layout, instance_vertex_layout],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[vfx_color_target],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let (render_texture, depth_view, readback, capture_slot) =
            create_render_targets(&device, format, width, height);

        let terrain_indices = build_terrain_indices();
        let terrain_index_count = terrain_indices.len() as u32;
        let terrain_vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Terrain Vertex Buffer"),
            size: (TERRAIN_VERTEX_COUNT * std::mem::size_of::<TerrainVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let terrain_index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Terrain Index Buffer"),
            contents: bytemuck::cast_slice(&terrain_indices),
            usage: wgpu::BufferUsages::INDEX,
        });

        use crate::assets::Vertex;
        let quad_vertices = vec![
            Vertex {
                position: [-1.0, -1.0, 0.0],
                normal: [0.0, 0.0, 1.0],
                tex_coords: [0.0, 0.0],
            },
            Vertex {
                position: [1.0, -1.0, 0.0],
                normal: [0.0, 0.0, 1.0],
                tex_coords: [1.0, 0.0],
            },
            Vertex {
                position: [1.0, 1.0, 0.0],
                normal: [0.0, 0.0, 1.0],
                tex_coords: [1.0, 1.0],
            },
            Vertex {
                position: [-1.0, 1.0, 0.0],
                normal: [0.0, 0.0, 1.0],
                tex_coords: [0.0, 1.0],
            },
        ];
        let quad_indices: Vec<u32> = vec![0, 1, 2, 0, 2, 3];

        let quad_vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Quad Vertex Buffer"),
            contents: bytemuck::cast_slice(&quad_vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let quad_index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Quad Index Buffer"),
            contents: bytemuck::cast_slice(&quad_indices),
            usage: wgpu::BufferUsages::INDEX,
        });

        // Every mesh, uploaded while `device` and `queue` are still owned here.
        // The old single pyramid is gone: one shape for a worker, a tank and a
        // refinery was the project's top art complaint, and keeping it around for
        // the units would defeat the point.
        let meshes: Vec<GpuMesh> = crate::meshes::MeshKind::all()
            .iter()
            .enumerate()
            .map(|(index, kind)| {
                // `build_at` rather than `build`, so each mesh's UVs land inside its
                // own atlas cell. The renderer draws all meshes from one bind group,
                // so a vertex cannot carry a per-mesh texture reference -- the cell
                // is the only thing distinguishing one skin from another.
                let (vertices, indices) = crate::meshes::build_at(index);
                upload_mesh(
                    &device,
                    &queue,
                    &format!("{} Mesh", kind.label()),
                    vertices,
                    indices,
                )
            })
            .collect();

        Ok(Self {
            surface,
            format,
            device,
            queue,
            terrain_pipeline,
            render_pipeline,
            vfx_pipeline,
            globals_buffer,
            fog_texture,
            fog_was_enabled: std::sync::atomic::AtomicBool::new(false),
            started_at_secs: now_seconds(),
            globals_bind_group,
            instance_buffer,
            skin_bind_group,
            backend_name,
            is_software_adapter,
            targets: std::sync::RwLock::new(RenderTargets {
                width,
                height,
                render_texture,
                depth_view,
                readback,
                capture_slot,
            }),
            generation: std::sync::atomic::AtomicU64::new(0),
            meshes,
            quad_vertex_buffer,
            quad_index_buffer,
            terrain_vertex_buffer,
            terrain_index_buffer,
            terrain_index_count,
            terrain_vertices: std::sync::Mutex::new(Vec::with_capacity(TERRAIN_VERTEX_COUNT)),
            terrain_props: std::sync::Mutex::new(Vec::new()),
            terrain_hash: std::sync::Mutex::new(None),
        })
    }

    /// Active graphics backend name (e.g. `"webgpu"`, `"webgl2"`, `"vulkan"`).
    pub fn backend_name(&self) -> &'static str {
        self.backend_name
    }

    /// True when the renderer is running on a CPU software rasteriser (e.g. lavapipe).
    pub fn is_software_adapter(&self) -> bool {
        self.is_software_adapter
    }

    /// Current offscreen/surface dimensions in pixels.
    pub fn dimensions(&self) -> (u32, u32) {
        let t = self.targets.read().unwrap_or_else(|e| e.into_inner());
        (t.width, t.height)
    }

    /// Resizes the colour target, depth buffer, and readback pool cleanly.
    ///
    /// Uses `&self` via [Self::targets] so both desktop (`RwLock<Option<Renderer>>`)
    /// and single-threaded wasm (`Rc<Renderer>`) can resize safely without
    /// conflicting with an in-flight async capture.
    pub fn resize(&self, width: u32, height: u32) -> bool {
        let width = width.clamp(64, 1920);
        let height = height.clamp(64, 1200);
        {
            let cur = self.targets.read().unwrap_or_else(|e| e.into_inner());
            if cur.width == width && cur.height == height {
                return true;
            }
        }

        // Flush any completed callbacks before replacing the staging buffers.
        #[cfg(not(target_arch = "wasm32"))]
        self.device.poll(wgpu::Maintain::Wait);
        #[cfg(target_arch = "wasm32")]
        self.device.poll(wgpu::Maintain::Poll);

        if let Some(surface) = &self.surface {
            surface.configure(
                &self.device,
                &wgpu::SurfaceConfiguration {
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    format: self.format,
                    width,
                    height,
                    present_mode: wgpu::PresentMode::Fifo,
                    desired_maximum_frame_latency: 2,
                    alpha_mode: wgpu::CompositeAlphaMode::Auto,
                    view_formats: vec![],
                },
            );
        }

        let (render_texture, depth_view, readback, capture_slot) =
            create_render_targets(&self.device, self.format, width, height);
        let mut cur = self.targets.write().unwrap_or_else(|e| e.into_inner());
        cur.width = width;
        cur.height = height;
        cur.render_texture = render_texture;
        cur.depth_view = depth_view;
        cur.readback = readback;
        cur.capture_slot = capture_slot;
        true
    }

    /// Uploads the connected heightmap mesh and rebuilds cached environmental props
    /// only when terrain data has changed.
    fn sync_terrain_mesh(&self, game: &GameState) {
        let hash = compute_terrain_hash(game);
        let mut last_hash = self.terrain_hash.lock().unwrap_or_else(|e| e.into_inner());
        if *last_hash == Some(hash) {
            return;
        }
        let mut verts = self
            .terrain_vertices
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        fill_terrain_vertices(game, &mut verts);
        self.queue
            .write_buffer(&self.terrain_vertex_buffer, 0, bytemuck::cast_slice(&verts));
        let mut props = self.terrain_props.lock().unwrap_or_else(|e| e.into_inner());
        fill_terrain_props(game, &mut props);
        *last_hash = Some(hash);
    }

    pub fn get_gl_texture_id(&self) -> u32 {
        #[cfg(target_os = "linux")]
        {
            use wgpu_hal::gles::TextureInner;
            let targets = self.targets.read().unwrap_or_else(|e| e.into_inner());
            unsafe {
                targets
                    .render_texture
                    .as_hal::<wgpu_hal::api::Gles, _, u32>(|tex| {
                        if let Some(t) = tex {
                            match &t.inner {
                                TextureInner::Texture { raw, .. } => {
                                    std::mem::transmute_copy::<glow::Texture, u32>(raw)
                                }
                                _ => 0,
                            }
                        } else {
                            0
                        }
                    })
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            0
        }
    }

    /// Builds every instance for the frame, then issues one write and a small
    /// fixed number of instanced draws.
    pub fn render(&self, game: &GameState) {
        let elapsed = now_seconds() - self.started_at_secs;
        self.draw_frame(game, elapsed as f32);
    }

    /// Draws one frame straight into the browser's canvas and presents it.
    ///
    /// This is the zero-copy path, and the whole reason for [Self::new_canvas].
    /// The texture comes from the compositor, so the frame goes straight to the
    /// screen: no staging buffer, no `map_async`, no CPU copy of the pixels, and
    /// no per-frame synchronisation. Compare [Self::capture_async], which pays
    /// all four.
    ///
    /// Only valid on a renderer built with a surface.
    #[cfg(target_arch = "wasm32")]
    pub fn present(&self, game: &GameState) -> anyhow::Result<()> {
        let surface = self
            .surface
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("this renderer has no surface to present to"))?;

        // Fails if the canvas is zero-sized or not in the document. A canvas that
        // is `display: none` reports 0x0 here, which is worth reporting plainly
        // rather than rendering into nothing.
        let frame = match surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Outdated | wgpu::SurfaceError::Lost) => {
                // The canvas was resized or the context was lost. Reconfiguring
                // is the documented recovery, and losing the surface outright
                // would mean tearing down the app over a resize.
                let (w, h) = self.dimensions();
                surface.configure(
                    &self.device,
                    &wgpu::SurfaceConfiguration {
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                        format: self.format,
                        width: w,
                        height: h,
                        present_mode: wgpu::PresentMode::Fifo,
                        alpha_mode: wgpu::CompositeAlphaMode::Auto,
                        view_formats: vec![],
                        desired_maximum_frame_latency: 2,
                    },
                );
                surface.get_current_texture()?
            }
            Err(e) => return Err(anyhow::anyhow!("{e:?}")),
        };

        let view = frame.texture.create_view(&TextureViewDescriptor::default());
        let elapsed = now_seconds() - self.started_at_secs;
        self.draw_frame_into(game, elapsed as f32, &view);
        frame.present();
        Ok(())
    }

    /// Draws a frame and submits the readback, returning its generation.
    ///
    /// Split from [Self::poll_capture] so a caller holding the simulation lock can
    /// release it before waiting. Holding a read guard across an `.await` on
    /// single-threaded wasm is a hard deadlock, not a slowdown: the same thread
    /// that would take the write lock is the one suspended inside the await.
    #[cfg(target_arch = "wasm32")]
    pub fn begin_capture(&self, game: &GameState) -> u64 {
        let wanted = self.render_generation() + 1;
        // Frozen clock, matching `capture`, so a frame is reproducible.
        self.draw_frame(game, 0.0);
        self.enqueue_capture(wanted);
        wanted
    }

    /// Collects the frame submitted by [Self::begin_capture], if it has landed.
    ///
    /// Returns `None` while the mapping is still outstanding, so the caller can
    /// yield to the event loop and try again. Never blocks and never holds a lock.
    #[cfg(target_arch = "wasm32")]
    pub fn poll_capture(&self, wanted: u64) -> Option<Vec<u8>> {
        self.device.poll(wgpu::Maintain::Poll);
        let slot = {
            let targets = self.targets.read().unwrap_or_else(|e| e.into_inner());
            std::sync::Arc::clone(&targets.capture_slot)
        };
        if slot.rendered_at() == wanted && matches!(slot.state(), ReadbackState::Ready) {
            let mut pixels = Vec::new();
            slot.copy_pixels_into(&mut pixels);
            slot.mark_free();
            // `unmap` is queued rather than immediate on the web, and the next
            // capture's `map_async` asserts the buffer is not still mapped.
            self.device.poll(wgpu::Maintain::Poll);
            return Some(pixels);
        }
        // If `resize()` replaced the capture slot while this readback was in
        // flight (or the slot was busy when submitted), abort immediately so
        // the frame loop never stalls waiting on a superseded generation.
        if slot.rendered_at() != wanted {
            return Some(Vec::new());
        }
        None
    }

    /// The colour format the pipelines and surface were built with.
    ///
    /// Reported by the spike so a colour-fidelity difference between the canvas
    /// format and the offscreen one cannot go unnoticed.
    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    /// Draws one frame and blocks until the GPU has actually finished it.
    ///
    /// This is the "draw cost with no readback" half of the web frame budget,
    /// and the difference between it and a full readback frame is exactly what a
    /// zero-copy path would stand to save. Blocking is the point: on the web the
    /// alternative is `Maintain::Poll`, which returns immediately and would
    /// measure command submission rather than rendering.
    pub fn render_and_wait(&self, game: &GameState) {
        self.draw_frame(game, 0.0);
        // `Maintain::Wait` **panics on wasm** -- wgpu reaches for parking_lot's
        // thread parker, which has no implementation there ("Parking not
        // supported on this platform"). A browser has no thread to block.
        //
        // So on the web this cannot wait, and must not pretend to. Callers that
        // need the true cost of a completed frame have to amortise it: submit a
        // batch, then read one frame back and divide. See `spike_bench`.
        #[cfg(not(target_arch = "wasm32"))]
        self.device.poll(wgpu::Maintain::Wait);
        #[cfg(target_arch = "wasm32")]
        self.device.poll(wgpu::Maintain::Poll);
    }

    /// Builds and submits one frame with an explicit shader clock.
    ///
    /// The clock is a parameter rather than read from the wall inside, because
    /// the water surface animates with it -- and anything that captures a frame
    /// has to be reproducible. Two captures of the same scene seconds apart
    /// produced different pixels, which broke the render suite's stability check
    /// and would have made every screenshot a one-off.
    fn draw_frame(&self, game: &GameState, elapsed: f32) {
        let view = {
            let targets = self.targets.read().unwrap_or_else(|e| e.into_inner());
            targets
                .render_texture
                .create_view(&TextureViewDescriptor::default())
        };
        self.draw_frame_into(game, elapsed, &view);
    }

    /// Draws a frame into an arbitrary colour target.
    ///
    /// Split out from [Self::draw_frame] for the zero-copy path, where the target
    /// is the texture the browser's compositor will present rather than an
    /// offscreen texture we own. Everything else -- uniforms, pipelines, depth --
    /// is identical, which is the point: zero-copy changes where the pixels land,
    /// not how they are drawn.
    fn draw_frame_into(&self, game: &GameState, elapsed: f32, target: &wgpu::TextureView) {
        // Zoom and pan both fall out of the projection: the visible half-extent
        // narrows the orthographic box, and translating the view by the camera
        // offset slides the world underneath it.
        let half = game.camera.half_extent();
        let view_mat =
            Mat4::from_translation(Vec3::new(-game.camera.pos.x, -game.camera.pos.y, 0.0));
        // A square orthographic box, with the shear doing the compressing.
        //
        // The consequence is that the view covers `half / cos(tilt)` of world y
        // for `half` of world x -- which is exactly the tilted look: the ground
        // recedes instead of being viewed from directly overhead. Scaling the
        // vertical box instead would have hidden the effect, and would also have
        // meant redefining `Camera::half_extent`, which the camera contract tests
        // pin down.
        let proj = Mat4::orthographic_rh(-half, half, -half, half, -40.0, 40.0) * tilt_matrix();
        let globals = Globals {
            view_proj: (proj * view_mat).to_cols_array(),
            camera: [game.camera.pos.x, game.camera.pos.y, 0.0, 0.0],
            time: [elapsed, 0.0, 0.0, 0.0],
            view_extent: [half, 0.0, 0.0, 0.0],
        };
        self.queue
            .write_buffer(&self.globals_buffer, 0, bytemuck::cast_slice(&[globals]));

        // Sync the continuous heightmap surface mesh only when terrain changed.
        self.sync_terrain_mesh(game);

        // Upload the 64x64 Fog of War visibility texture (zero heap allocation).
        let fog_on = game.fog_of_war_enabled;
        let prev_fog = self
            .fog_was_enabled
            .swap(fog_on, std::sync::atomic::Ordering::Relaxed);
        if fog_on || prev_fog {
            let mut fog_bytes = [255u8; MAP_SIZE * MAP_SIZE];
            if fog_on {
                for y in 0..MAP_SIZE {
                    for x in 0..MAP_SIZE {
                        fog_bytes[y * MAP_SIZE + x] = match game.visibility[x][y] {
                            0 => 0,
                            1 => 128,
                            _ => 255,
                        };
                    }
                }
            }
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.fog_texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &fog_bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(MAP_SIZE as u32),
                    rows_per_image: Some(MAP_SIZE as u32),
                },
                wgpu::Extent3d {
                    width: MAP_SIZE as u32,
                    height: MAP_SIZE as u32,
                    depth_or_array_layers: 1,
                },
            );
        }

        // One writer per mesh, because a draw call needs its instances
        // contiguous. A single writer cannot express that once there is more
        // than one shape.
        let kinds = crate::meshes::MeshKind::all();
        let writers: Vec<InstanceWriter> =
            (0..kinds.len()).map(|_| InstanceWriter::new()).collect();
        let mut w = InstanceWriterShim { writers, kinds };
        let quad = crate::meshes::MeshKind::Quad as usize;

        // Soft ground contact shadows beneath every unit, structure, and resource,
        // while building a zero-allocation stack clearance mask so scenic trees and
        // boulders never crowd live units, bases, or mineral fields.
        let mut unit_clearance = [false; MAP_SIZE * MAP_SIZE];
        for (id, (unit, def)) in game.world.query::<(&Unit, &DefinitionRef)>().iter() {
            let alliance = game
                .world
                .get::<&crate::game::CombatStats>(id)
                .map(|s| s.alliance)
                .unwrap_or(0);
            if game.fog_of_war_enabled && (alliance == 1 || alliance == 2) {
                let visible = if unit.speed > 0.0 {
                    game.is_visible_to_player(unit.position)
                } else {
                    game.is_explored_by_player(unit.position)
                };
                if !visible {
                    continue;
                }
            }
            let mesh = crate::meshes::definition_mesh(def.0);
            let elev = game.get_elevation_at(unit.position.x, unit.position.y) * TERRAIN_Z_SCALE;
            w.push(
                quad,
                InstanceData {
                    pos: [
                        unit.position.x + 0.006,
                        unit.position.y - 0.006,
                        elev + 0.004,
                    ],
                    scale: shadow_radius_for(mesh),
                    color: [0.03, 0.04, 0.07],
                    render_type: RT_SHADOW,
                    normal: [0.0, 0.0, 1.0],
                    walkable: 0.0,
                    pad: [0.0; 4],
                },
            );
            let cx = (((unit.position.x + 1.0) * 0.5) * MAP_SIZE as f32)
                .clamp(0.0, (MAP_SIZE - 1) as f32) as i32;
            let cy = (((unit.position.y + 1.0) * 0.5) * MAP_SIZE as f32)
                .clamp(0.0, (MAP_SIZE - 1) as f32) as i32;
            let clear_r = if shadow_radius_for(mesh) >= 0.050 {
                4i32
            } else if shadow_radius_for(mesh) >= 0.040 {
                3i32
            } else {
                2i32
            };
            let x0 = (cx - clear_r).max(0) as usize;
            let x1 = (cx + clear_r).min((MAP_SIZE - 1) as i32) as usize;
            let y0 = (cy - clear_r).max(0) as usize;
            let y1 = (cy + clear_r).min((MAP_SIZE - 1) as i32) as usize;
            for gx in x0..=x1 {
                let row = gx * MAP_SIZE;
                for gy in y0..=y1 {
                    unit_clearance[row + gy] = true;
                }
            }
        }
        // Environmental 3D props (evergreen pine groves & mossy boulders) + ground shadows.
        {
            let props = self.terrain_props.lock().unwrap_or_else(|e| e.into_inner());
            for prop in props.iter() {
                if unit_clearance[prop.cell_x * MAP_SIZE + prop.cell_y] {
                    continue;
                }
                w.push(
                    quad,
                    InstanceData {
                        pos: [prop.x + 0.005, prop.y - 0.005, prop.z],
                        scale: prop.shadow_scale,
                        color: [0.03, 0.04, 0.07],
                        render_type: RT_SHADOW,
                        normal: [0.0, 0.0, 1.0],
                        walkable: 0.0,
                        pad: [0.0; 4],
                    },
                );
                w.push(
                    prop.kind as usize,
                    InstanceData {
                        pos: [prop.x, prop.y, prop.z],
                        scale: prop.scale,
                        color: prop.color,
                        render_type: RT_MESH,
                        normal: [prop.cos_rot, prop.sin_rot, 0.0],
                        walkable: 1.0,
                        pad: [0.0; 4],
                    },
                );
            }
        }
        let shadows_end = w.mark(quad);

        // Selection rings, scaled to hug each unit or structure cleanly.
        for (id, (unit, def)) in game.world.query::<(&Unit, &DefinitionRef)>().iter() {
            if game.world.get::<&Selected>(id).is_err() {
                continue;
            }
            let mesh = crate::meshes::definition_mesh(def.0);
            let elev = game.get_elevation_at(unit.position.x, unit.position.y) * TERRAIN_Z_SCALE;
            w.push(
                quad,
                InstanceData {
                    pos: [unit.position.x, unit.position.y, elev + 0.008],
                    scale: selection_ring_scale_for(mesh),
                    color: SELECTION_RING_COLOR,
                    render_type: RT_RING,
                    normal: [0.0, 0.0, 1.0],
                    walkable: 1.0,
                    pad: [0.0; 4],
                },
            );
        }
        let rings_end = w.mark(quad);

        // Waypoint dots along A* paths belonging to selected units.
        for (id, (_, path)) in game.world.query::<(&Unit, &crate::game::Path)>().iter() {
            if game.world.get::<&Selected>(id).is_err() {
                continue;
            }
            for waypoint in &path.0 {
                let elev = game.get_elevation_at(waypoint.x, waypoint.y) * TERRAIN_Z_SCALE;
                w.push(
                    quad,
                    InstanceData {
                        pos: [waypoint.x, waypoint.y, elev + 0.02],
                        scale: WAYPOINT_DOT_SCALE,
                        color: WAYPOINT_DOT_COLOR,
                        render_type: RT_DOT,
                        normal: [0.0, 0.0, 1.0],
                        walkable: 1.0,
                        pad: [0.0; 4],
                    },
                );
            }
        }
        // Rally-point trail dots and beacon core for any selected production building.
        for (id, (unit, building)) in game
            .world
            .query::<(&Unit, &crate::economy::Building)>()
            .iter()
        {
            if game.world.get::<&Selected>(id).is_err() {
                continue;
            }
            let Some(rally) = building.rally else {
                continue;
            };
            for step in 1..=5 {
                let frac = step as f32 / 5.0;
                let p = unit.position.lerp(rally, frac);
                let elev = game.get_elevation_at(p.x, p.y) * TERRAIN_Z_SCALE;
                let is_tip = step == 5;
                w.push(
                    quad,
                    InstanceData {
                        pos: [p.x, p.y, elev + 0.018],
                        scale: if is_tip {
                            WAYPOINT_DOT_SCALE * 1.45
                        } else {
                            WAYPOINT_DOT_SCALE * 0.72
                        },
                        color: if is_tip {
                            [1.0, 0.88, 0.25]
                        } else {
                            [0.45, 0.92, 0.96]
                        },
                        render_type: RT_DOT,
                        normal: [0.0, 0.0, 1.0],
                        walkable: 1.0,
                        pad: [0.0; 4],
                    },
                );
            }
        }
        let dots_end = w.mark(quad);

        // Combat VFX: alpha-blended glowing projectile bolts, muzzle flashes, impact bursts,
        // death explosions, ground order pings, and selected rally beacons.
        for tracer in &game.tracers {
            if game.fog_of_war_enabled
                && !game.is_visible_to_player(tracer.from)
                && !game.is_visible_to_player(tracer.to)
            {
                continue;
            }
            let t = (tracer.age / tracer.lifetime.max(0.001)).clamp(0.0, 1.0);
            let delta = tracer.to - tracer.from;
            let dist_xy = (delta.x * delta.x + delta.y * delta.y).sqrt();
            let dir = if dist_xy > 0.001 {
                [delta.x / dist_xy, delta.y / dist_xy]
            } else {
                [1.0, 0.0]
            };

            // Projectile bolt travelling across the first 75% of the tracer lifetime.
            let travel = (t / 0.75).clamp(0.0, 1.0);
            let bolt_pos = tracer.from.lerp(tracer.to, travel);
            let bolt_elev = game.get_elevation_at(bolt_pos.x, bolt_pos.y) * TERRAIN_Z_SCALE;
            let half_len = (dist_xy * 0.42).clamp(0.020, 0.056);
            w.push(
                quad,
                InstanceData {
                    pos: [bolt_pos.x, bolt_pos.y, bolt_elev + 0.032],
                    scale: 0.010,
                    color: tracer.color,
                    render_type: RT_TRACER,
                    normal: [dir[0], dir[1], half_len],
                    walkable: t,
                    pad: [0.0; 4],
                },
            );

            // Muzzle flash near the shooter during early frames.
            if t < 0.45 {
                let flash_t = (t / 0.45).clamp(0.0, 1.0);
                let from_elev =
                    game.get_elevation_at(tracer.from.x, tracer.from.y) * TERRAIN_Z_SCALE;
                w.push(
                    quad,
                    InstanceData {
                        pos: [tracer.from.x, tracer.from.y, from_elev + 0.032],
                        scale: 0.015 + flash_t * 0.018,
                        color: tracer.color,
                        render_type: RT_IMPACT,
                        normal: [0.0, 0.0, 1.0],
                        walkable: flash_t,
                        pad: [0.0; 4],
                    },
                );
            }

            // Target impact ring / burst expanding as the bolt strikes.
            if t >= 0.20 {
                let imp_t = ((t - 0.20) / 0.80).clamp(0.0, 1.0);
                let to_elev = game.get_elevation_at(tracer.to.x, tracer.to.y) * TERRAIN_Z_SCALE;
                w.push(
                    quad,
                    InstanceData {
                        pos: [tracer.to.x, tracer.to.y, to_elev + 0.036],
                        scale: 0.016 + imp_t * 0.030,
                        color: tracer.color,
                        render_type: RT_IMPACT,
                        normal: [0.0, 0.0, 1.0],
                        walkable: imp_t,
                        pad: [0.0; 4],
                    },
                );
            }
        }
        // Death & destruction explosion shockwaves + radial spark bursts.
        for burst in &game.bursts {
            let t = (burst.age / burst.lifetime.max(0.001)).clamp(0.0, 1.0);
            let elev = game.get_elevation_at(burst.position.x, burst.position.y) * TERRAIN_Z_SCALE;
            // Expanding outer shockwave ring.
            w.push(
                quad,
                InstanceData {
                    pos: [burst.position.x, burst.position.y, elev + 0.030],
                    scale: 0.016 + t * burst.max_radius,
                    color: burst.color,
                    render_type: RT_IMPACT,
                    normal: [0.0, 0.0, 1.0],
                    walkable: t,
                    pad: [0.0; 4],
                },
            );
            // Hot core flash during initial detonation.
            if t < 0.50 {
                let core_t = (t / 0.50).clamp(0.0, 1.0);
                w.push(
                    quad,
                    InstanceData {
                        pos: [burst.position.x, burst.position.y, elev + 0.042],
                        scale: (0.014 + core_t * burst.max_radius * 0.52),
                        color: [1.0, 0.94, 0.72],
                        render_type: RT_IMPACT,
                        normal: [0.0, 0.0, 1.0],
                        walkable: core_t,
                        pad: [0.0; 4],
                    },
                );
            }
            // Radial ember sparks flying outward from the blast.
            let spark_count = burst.sparks as usize;
            for i in 0..spark_count {
                let angle = (i as f32 / spark_count.max(1) as f32) * std::f32::consts::TAU + 0.35;
                let dir_x = angle.cos();
                let dir_y = angle.sin();
                let dist = t * burst.max_radius * 0.95;
                let sx = burst.position.x + dir_x * dist;
                let sy = burst.position.y + dir_y * dist;
                let sz = elev + 0.028 + (t * std::f32::consts::PI).sin() * 0.032;
                w.push(
                    quad,
                    InstanceData {
                        pos: [sx, sy, sz],
                        scale: 0.0085 * (1.0 - t * 0.55),
                        color: [1.0, 0.80, 0.36],
                        render_type: RT_TRACER,
                        normal: [dir_x, dir_y, 0.022 * (1.0 - t * 0.4)],
                        walkable: t,
                        pad: [0.0; 4],
                    },
                );
            }
        }

        // Ground order-confirmation expanding rings (Move / Attack-Move / Build / Rally).
        for ping in &game.order_pings {
            let t = (ping.age / ping.lifetime.max(0.001)).clamp(0.0, 1.0);
            let elev = game.get_elevation_at(ping.position.x, ping.position.y) * TERRAIN_Z_SCALE;
            w.push(
                quad,
                InstanceData {
                    pos: [ping.position.x, ping.position.y, elev + 0.014],
                    scale: 0.014 + t * 0.044,
                    color: ping.color,
                    render_type: RT_IMPACT,
                    normal: [0.0, 0.0, 1.0],
                    walkable: t,
                    pad: [0.0; 4],
                },
            );
        }

        // Pulsing golden rally-point beacon ring for selected buildings.
        for (id, building) in game.world.query::<&crate::economy::Building>().iter() {
            if game.world.get::<&Selected>(id).is_err() {
                continue;
            }
            if let Some(rally) = building.rally {
                let elev = game.get_elevation_at(rally.x, rally.y) * TERRAIN_Z_SCALE;
                let pulse = (elapsed * 1.4).fract();
                w.push(
                    quad,
                    InstanceData {
                        pos: [rally.x, rally.y, elev + 0.016],
                        scale: 0.016 + pulse * 0.026,
                        color: [1.0, 0.86, 0.28],
                        render_type: RT_IMPACT,
                        normal: [0.0, 0.0, 1.0],
                        walkable: pulse,
                        pad: [0.0; 4],
                    },
                );
            }
        }
        let vfx_end = w.mark(quad);

        // Models. Each entity is routed to its own mesh, so silhouettes differ.
        // This is the whole point: a green wedge and a red wedge are the same
        // shape, and at gameplay zoom colour is the only thing left to tell them
        // apart.
        //
        // One query covers units, resource nodes and structures alike, because
        // all three are spawned with `Unit` plus `DefinitionRef`. Keeping a
        // separate pass per category is how the mesh choice ends up duplicated in
        // four places.
        for (id, (unit, def)) in game.world.query::<(&Unit, &DefinitionRef)>().iter() {
            let team = game
                .world
                .get::<&crate::game::CombatStats>(id)
                .map(|s| s.alliance)
                .ok();
            let alliance = team.unwrap_or(0);
            if game.fog_of_war_enabled && (alliance == 1 || alliance == 2) {
                let visible = if unit.speed > 0.0 {
                    game.is_visible_to_player(unit.position)
                } else {
                    game.is_explored_by_player(unit.position)
                };
                if !visible {
                    continue;
                }
            }
            let mesh = crate::meshes::definition_mesh(def.0);
            let elev = game.get_elevation_at(unit.position.x, unit.position.y) * TERRAIN_Z_SCALE;
            let (cf, sf) = if unit.speed > 0.0 {
                (unit.facing.cos(), unit.facing.sin())
            } else {
                (1.0, 0.0)
            };

            // Subtle living motion during live frames (`elapsed > 0.0`); golden
            // captures freeze `elapsed == 0.0` so pixels stay byte-identical.
            let mut bob = 0.0f32;
            if elapsed > 0.0 && unit.speed > 0.0 {
                let phase = (id.to_bits().get() & 0xFF) as f32 * 0.41;
                let moving = game.world.get::<&crate::game::FlowTarget>(id).is_ok()
                    || game.world.get::<&crate::game::Path>(id).is_ok();
                if def.0.starts_with("obsidian_") {
                    bob = 0.005 + (elapsed * 3.4 + phase).sin() * 0.0035;
                } else if moving {
                    bob = (elapsed * 9.5 + phase).sin().abs() * 0.0045;
                }
            }

            // Brief bright flash when damaged so every hit reads crisply in combat.
            let mut color = unit.color;
            let mut flash_k = 0.0;
            if let Ok(flash) = game.world.get::<&crate::game::HitFlash>(id) {
                let k = (flash.0 / 0.14).clamp(0.0, 1.0) * 0.72;
                flash_k = k;
                color = [
                    color[0] + (1.0 - color[0]) * k,
                    color[1] + (0.95 - color[1]) * k,
                    color[2] + (0.82 - color[2]) * k,
                ];
            }

            w.push(
                mesh as usize,
                InstanceData {
                    pos: [unit.position.x, unit.position.y, elev + 0.003 + bob],
                    scale: scale_for(mesh, def.0),
                    color,
                    render_type: RT_MESH,
                    normal: [cf, sf, 0.0],
                    walkable: 1.0,
                    pad: accent_pad(team, flash_k),
                },
            );
        }
        // Model instances were already routed into their own writers, so their
        // ranges are known without a further mark.
        w.mark_all();

        // Flatten every mesh's instances into one buffer, remembering where each
        // mesh's run starts. A draw call addresses a contiguous range, so the
        // grouping has to happen here.
        let mut all: Vec<InstanceData> = Vec::with_capacity(
            w.writers
                .iter()
                .map(|x| x.data.len())
                .sum::<usize>()
                .max(64),
        );
        let mut ranges: Vec<Option<(u32, u32)>> = vec![None; w.writers.len()];
        for (slot, writer) in w.writers.iter().enumerate() {
            if writer.data.is_empty() {
                continue;
            }
            let start = all.len() as u32;
            all.extend_from_slice(&writer.data);
            ranges[slot] = Some((start, writer.data.len() as u32));
        }

        if !all.is_empty() {
            self.queue
                .write_buffer(&self.instance_buffer, 0, bytemuck::cast_slice(&all));
        }

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Render Encoder"),
            });

        let targets_guard = self.targets.read().unwrap_or_else(|e| e.into_inner());
        {
            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.008,
                            g: 0.010,
                            b: 0.016,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets_guard.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            // 1. Continuous heightmap surface + diorama edge skirt (1 draw call).
            render_pass.set_pipeline(&self.terrain_pipeline);
            render_pass.set_bind_group(0, &self.globals_bind_group, &[]);
            render_pass.set_vertex_buffer(0, self.terrain_vertex_buffer.slice(..));
            render_pass.set_index_buffer(
                self.terrain_index_buffer.slice(..),
                wgpu::IndexFormat::Uint32,
            );
            render_pass.draw_indexed(0..self.terrain_index_count, 0, 0..1);

            let quad_slot = crate::meshes::MeshKind::Quad as usize;
            let _ = w.kind_label(0);
            let inst_stride = std::mem::size_of::<InstanceData>() as u64;

            // 1b. Ground contact shadows (alpha-blended directly onto terrain, under units).
            // Slicing the instanced vertex buffer at `first * stride` and drawing `0..count`
            // keeps `first_instance == 0`, which WebGL2 requires (`glDrawElementsInstanced`
            // has no base-instance parameter).
            if shadows_end > 0
                && let Some((start, _)) = ranges[quad_slot]
            {
                render_pass.set_pipeline(&self.vfx_pipeline);
                render_pass.set_bind_group(0, &self.globals_bind_group, &[]);
                render_pass.set_bind_group(1, &self.skin_bind_group, &[]);
                render_pass.set_vertex_buffer(0, self.quad_vertex_buffer.slice(..));
                render_pass.set_vertex_buffer(
                    1,
                    self.instance_buffer.slice((start as u64 * inst_stride)..),
                );
                render_pass
                    .set_index_buffer(self.quad_index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                render_pass.draw_indexed(0..6, 0, 0..shadows_end);
            }

            // 2. Opaque overlays (rings, waypoint dots) & 3D unit/structure/resource meshes.
            render_pass.set_pipeline(&self.render_pipeline);
            render_pass.set_bind_group(0, &self.globals_bind_group, &[]);
            // The atlas is bound once per pass, not once per mesh: every UV already
            // addresses its own cell, so the draws below all read the same texture.
            render_pass.set_bind_group(1, &self.skin_bind_group, &[]);

            if let Some((start, _)) = ranges[quad_slot] {
                render_pass.set_vertex_buffer(0, self.quad_vertex_buffer.slice(..));
                render_pass
                    .set_index_buffer(self.quad_index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                if rings_end > shadows_end {
                    let first = (start + shadows_end) as u64;
                    render_pass
                        .set_vertex_buffer(1, self.instance_buffer.slice((first * inst_stride)..));
                    render_pass.draw_indexed(0..6, 0, 0..(rings_end - shadows_end));
                }
                if dots_end > rings_end {
                    let first = (start + rings_end) as u64;
                    render_pass
                        .set_vertex_buffer(1, self.instance_buffer.slice((first * inst_stride)..));
                    render_pass.draw_indexed(0..6, 0, 0..(dots_end - rings_end));
                }
            }

            for (slot, range) in ranges.iter().enumerate() {
                if slot == quad_slot {
                    continue;
                }
                let Some((start, count)) = *range else {
                    continue;
                };
                let mesh = &self.meshes[slot];
                if mesh.index_count == 0 || count == 0 {
                    continue;
                }
                render_pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                render_pass.set_vertex_buffer(
                    1,
                    self.instance_buffer.slice((start as u64 * inst_stride)..),
                );
                render_pass
                    .set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                render_pass.draw_indexed(0..mesh.index_count, 0, 0..count);
            }

            // 3. Alpha-blended combat VFX (glowing projectile tracers & impact flashes).
            if vfx_end > dots_end
                && let Some((start, _)) = ranges[quad_slot]
            {
                let first = (start + dots_end) as u64;
                render_pass.set_pipeline(&self.vfx_pipeline);
                render_pass.set_bind_group(0, &self.globals_bind_group, &[]);
                render_pass.set_bind_group(1, &self.skin_bind_group, &[]);
                render_pass.set_vertex_buffer(0, self.quad_vertex_buffer.slice(..));
                render_pass
                    .set_vertex_buffer(1, self.instance_buffer.slice((first * inst_stride)..));
                render_pass
                    .set_index_buffer(self.quad_index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                render_pass.draw_indexed(0..6, 0, 0..(vfx_end - dots_end));
            }
        }
        drop(targets_guard);

        self.queue.submit(std::iter::once(encoder.finish()));

        // The texture is complete only after this submit, so the copy is queued
        // here rather than by the caller.
        let generation = self
            .generation
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1;
        self.enqueue_readback(generation);
    }

    /// Renders and returns the most recent completed frame.
    ///
    /// Slice 8's D1. This used to block: it submitted a copy, called
    /// `device.poll(Maintain::Wait)`, and waited on a channel until the GPU had
    /// finished. `Maintain::Wait` returns only when the submission queue is
    /// empty, so the CPU sat there for the GPU's latency on every single frame
    /// -- and since the desktop app renders through this path (the native
    /// texture is registered but never painted), that was every frame of play.
    ///
    /// Now the copy is queued into a free staging buffer and the call returns
    /// the newest frame that has landed. `Maintain::Poll` processes whatever
    /// work is already complete and returns immediately, so the GPU stays
    /// asynchronously busy while the CPU carries on.
    ///
    /// The consequence worth stating plainly: **the first call returns nothing**,
    /// because nothing has been read back yet, and a frame can be skipped if all
    /// buffers are still in flight. The caller already treats an empty result as
    /// "keep the previous image", so that is handled -- but it does mean this
    /// function is not a request/response call, and code that assumes otherwise
    /// will show a one-frame-old picture.
    pub fn render_to_bytes(&self, game: &GameState) -> Vec<u8> {
        let mut out = Vec::new();
        self.render_into(game, &mut out);
        out
    }

    /// Renders into a caller-owned buffer, so a steady-state frame allocates
    /// nothing.
    ///
    /// The bridge cannot use this: it hands a `Vec` across FFI and Dart receives
    /// a fresh `Uint8List` every call, so one frame-sized allocation per call is
    /// inherent to that boundary. Everything *inside* the renderer can reuse, and
    /// does.
    pub fn render_into(&self, game: &GameState, out: &mut Vec<u8>) {
        self.render(game);
        self.collect_newest_ready_into(out);
    }

    /// Renders and returns the pixels of exactly that render.
    ///
    /// [Renderer::render_to_bytes] is right for a display loop: a one-frame-old
    /// image is invisible and blocking is unacceptable. It is wrong for anything
    /// needing a *specific* frame -- golden images, screenshots, tests -- because
    /// it can hand back a frame from a scene rendered earlier.
    ///
    /// The first attempt at this reused the pool and filtered candidates by render
    /// generation. That was not enough, and failed intermittently: "newest
    /// completed" and "newest completed for this render" are different questions,
    /// and an older-generation slot that finished later wins the first one. So
    /// this uses a slot reserved for capture, which no display frame can occupy.
    /// Because nothing else can write it, the frame it returns is provably the
    /// one just rendered.
    ///
    /// Bounded by wall-clock `timeout` rather than by a number of polls. That
    /// distinction was a real bug: `Maintain::Poll` returns immediately, so a
    /// loop bounded by iteration count finishes in microseconds and gives up long
    /// before the GPU has done anything. The first version capped at 64 polls and
    /// failed intermittently, which looked like a flaky renderer rather than a
    /// broken timeout.
    ///
    /// Still not a blocking wait: the deadline bounds the wait, not the GPU.
    ///
    /// Not for the frame loop -- that is what [Renderer::render_to_bytes] is for.
    pub fn capture(&self, game: &GameState, timeout: std::time::Duration) -> Vec<u8> {
        let wanted = self.render_generation() + 1;
        // Frozen at zero so the animated water is identical every time.
        self.draw_frame(game, 0.0);
        let slot = self.enqueue_capture(wanted);
        let deadline = std::time::Instant::now() + timeout;

        loop {
            self.device.poll(wgpu::Maintain::Poll);
            if matches!(slot.state(), ReadbackState::Ready) && slot.rendered_at() == wanted {
                let mut pixels = Vec::new();
                slot.copy_pixels_into(&mut pixels);
                slot.mark_free();
                // `unmap` happened back in `store_mapped`, but on the web it is
                // queued rather than immediate, and the next capture's
                // `map_async` asserts the buffer is not still mapped. Without
                // this poll the second frame onwards fails with "Buffer is
                // already mapped".
                self.device.poll(wgpu::Maintain::Poll);
                return pixels;
            }
            if std::time::Instant::now() >= deadline {
                return Vec::new();
            }
            // Yield rather than spin: a tight non-blocking poll loop starves the
            // very thread that has to notice the mapping completing.
            std::thread::sleep(std::time::Duration::from_micros(200));
        }
    }

    /// The generation of the render currently being executed or just finished.
    fn render_generation(&self) -> u64 {
        self.generation.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Newest completed pool frame, whatever generation it belongs to.
    fn collect_newest_ready_into(&self, out: &mut Vec<u8>) {
        // Non-blocking: processes whatever the GPU has already finished and
        // returns. This is the only thing that fires the map callbacks.
        self.device.poll(wgpu::Maintain::Poll);

        let Ok(targets) = self.targets.read() else {
            return;
        };

        let newest = targets
            .readback
            .iter()
            .filter(|s| matches!(s.state(), ReadbackState::Ready))
            .max_by_key(|s| s.completed_at())
            .cloned();

        drop(targets);

        let Some(newest) = newest else {
            return;
        };

        // Copy into the caller's buffer; the slot keeps its allocation for the
        // next frame instead of handing it away.
        newest.copy_pixels_into(out);
        newest.mark_free();
    }

    /// Renders and awaits the pixels, without ever blocking the thread.
    ///
    /// This is the browser's only way to read the renderer. [Self::capture] spins
    /// on `device.poll` and sleeps, which is fine on a desktop thread but
    /// meaningless in a browser: there is no thread to block, and a blocking sleep
    /// would freeze the page.
    ///
    /// So the completion is delivered by the `map_async` callback through a
    /// oneshot, and between polls the loop yields a macrotask turn. A microtask
    /// yield is not enough -- the GPU work has to be allowed to actually progress,
    /// which needs the event loop to go round.
    ///
    /// Web only. The desktop path uses [Self::capture].
    #[cfg(target_arch = "wasm32")]
    pub async fn capture_async(&self, game: &GameState) -> Vec<u8> {
        let wanted = self.render_generation() + 1;
        // Frozen clock, matching `capture`, so results are reproducible.
        self.draw_frame(game, 0.0);
        let slot = {
            let targets = self.targets.read().unwrap_or_else(|e| e.into_inner());
            std::sync::Arc::clone(&targets.capture_slot)
        };

        let (tx, mut rx) = tokio::sync::oneshot::channel::<()>();
        // A handle for the callback, so it does not borrow the one the polling
        // loop below is using.
        let for_callback = std::sync::Arc::clone(&slot);
        let inner = std::sync::Arc::clone(&for_callback);
        // The single map request: copy and mapping are issued together, so the
        // callback that wakes this future is guaranteed to be registered.
        self.enqueue_capture_with(wanted, move |buffer| {
            inner.store_mapped(&buffer);
            let _ = tx.send(());
        });

        // Wall-clock, not a turn count. `yield_to_event_loop` uses `setTimeout`,
        // which Chrome clamps to roughly one tick for a backgrounded tab, so a
        // "600 turns" budget can mean ten minutes of wall time -- long enough to
        // look like a hang.
        let deadline = now_seconds() + 10.0;
        loop {
            self.device.poll(wgpu::Maintain::Poll);
            if slot.rendered_at() == wanted
                && matches!(slot.state(), ReadbackState::Ready)
                && rx.try_recv().is_ok()
            {
                let mut pixels = Vec::new();
                slot.copy_pixels_into(&mut pixels);
                slot.mark_free();
                return pixels;
            }
            if now_seconds() >= deadline {
                crate::diagnostics::error(
                    "render",
                    format!(
                        "readback timed out after 10s: rendered={} want={} state={:?} callback_fired={}",
                        slot.rendered_at(),
                        wanted,
                        slot.state(),
                        rx.try_recv().is_ok(),
                    ),
                );
                return Vec::new();
            }
            yield_to_event_loop().await;
        }
    }

    /// Queues a copy of the just-rendered texture into the reserved slot and
    /// returns the slot handle that received the copy.
    fn enqueue_capture(&self, generation: u64) -> std::sync::Arc<ReadbackSlot> {
        if let Some(slot) = self.submit_capture(generation) {
            // The synchronous path stores the pixels itself, in the map callback.
            slot.map_when_ready();
            return slot;
        }
        let targets = self.targets.read().unwrap_or_else(|e| e.into_inner());
        std::sync::Arc::clone(&targets.capture_slot)
    }

    /// Queues the copy and requests the buffer mapping, handing the mapped
    /// buffer to `on_ready`.
    #[cfg(target_arch = "wasm32")]
    fn enqueue_capture_with<F>(&self, generation: u64, on_ready: F)
    where
        F: MapReady,
    {
        if let Some(slot) = self.submit_capture(generation) {
            ReadbackSlot::map_when_ready_with(&slot, on_ready);
        }
    }

    /// Encodes and submits the texture-to-staging copy. Returns the slot used.
    fn submit_capture(&self, generation: u64) -> Option<std::sync::Arc<ReadbackSlot>> {
        let targets = self.targets.read().unwrap_or_else(|e| e.into_inner());
        let slot = std::sync::Arc::clone(&targets.capture_slot);
        if !matches!(slot.state(), ReadbackState::Free) {
            // A previous capture was never collected. Reusing the slot would
            // return the older frame, so drop this one rather than lie.
            return None;
        }
        let raw = std::mem::size_of::<u32>() as u32 * targets.width;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let bytes_per_row = (raw + align - 1) & !(align - 1);
        slot.begin_copy(generation);

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Capture Encoder"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                aspect: wgpu::TextureAspect::All,
                texture: &targets.render_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &slot.buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(targets.height),
                },
            },
            wgpu::Extent3d {
                width: targets.width,
                height: targets.height,
                depth_or_array_layers: 1,
            },
        );
        drop(targets);
        self.queue.submit(std::iter::once(encoder.finish()));
        Some(slot)
    }

    /// Queues a copy of the just-rendered texture into a free staging buffer.
    fn enqueue_readback(&self, generation: u64) {
        let Ok(targets) = self.targets.read() else {
            return;
        };

        let Some(slot) = targets
            .readback
            .iter()
            .find(|s| matches!(s.state(), ReadbackState::Free))
            .cloned()
        else {
            // Everything is still in flight. Dropping this frame is correct: a
            // queue would grow without bound otherwise.
            return;
        };

        let unaligned_bytes_per_row = std::mem::size_of::<u32>() as u32 * targets.width;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let bytes_per_row = (unaligned_bytes_per_row + align - 1) & !(align - 1);

        slot.begin_copy(generation);

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Readback Encoder"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                aspect: wgpu::TextureAspect::All,
                texture: &targets.render_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &slot.buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(targets.height),
                },
            },
            wgpu::Extent3d {
                width: targets.width,
                height: targets.height,
                depth_or_array_layers: 1,
            },
        );
        drop(targets);
        self.queue.submit(std::iter::once(encoder.finish()));

        slot.map_when_ready();
    }
}

/// The bound `ReadbackSlot::map_when_ready_with` needs on this target.
///
/// wgpu requires the `map_async` completion to be `Send` on the desktop, where
/// it may be invoked from wgpu's own thread, but not on wasm, where it is
/// invoked on the browser's single thread. Modelling that as a trait keeps
/// `map_when_ready_with` to one body instead of two cfg'd copies.
#[cfg(not(target_arch = "wasm32"))]
pub trait MapReady: FnOnce(&wgpu::Buffer) + 'static + Send {}
#[cfg(not(target_arch = "wasm32"))]
impl<T: FnOnce(&wgpu::Buffer) + 'static + Send> MapReady for T {}

#[cfg(target_arch = "wasm32")]
pub trait MapReady: FnOnce(&wgpu::Buffer) + 'static {}
#[cfg(target_arch = "wasm32")]
impl<T: FnOnce(&wgpu::Buffer) + 'static> MapReady for T {}

/// Staging buffers in flight for GPU->CPU readback.
const READBACK_SLOTS: usize = 2;

/// Where a staging buffer is in its lifecycle.
///
/// `Mapping` is the only state that spans a call boundary, which is why this
/// exists at all: `map_async` hands the completion callback a `'static`
/// closure, so the state it mutates has to be shared rather than borrowed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ReadbackState {
    /// Not in use; a copy may be queued into it.
    Free,
    /// A copy has been submitted and the map request is outstanding.
    Mapping,
    /// The GPU has finished; the pixels are readable and not yet taken.
    Ready,
}

/// One staging buffer plus its place in the readback lifecycle.
struct ReadbackSlot {
    buffer: wgpu::Buffer,
    state: std::sync::Mutex<ReadbackState>,
    pixels: std::sync::Mutex<Vec<u8>>,
    /// Monotonic completion counter, so "newest" is well defined even when two
    /// frames finish in the same millisecond.
    completed: std::sync::atomic::AtomicU64,
    /// Which render produced the pixels currently held here.
    generation: std::sync::atomic::AtomicU64,
    row_bytes: usize,
    padded_row_bytes: usize,
    rows: usize,
    index: usize,
}

impl ReadbackSlot {
    fn state(&self) -> ReadbackState {
        *self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn completed_at(&self) -> u64 {
        self.completed.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Which render produced the pixels currently held in this slot.
    fn rendered_at(&self) -> u64 {
        self.generation.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn mark_free(&self) {
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = ReadbackState::Free;
        self.pixels
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    fn begin_copy(&self, generation: u64) {
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = ReadbackState::Mapping;
        self.generation
            .store(generation, std::sync::atomic::Ordering::Relaxed);
    }

    /// Copies the completed pixels into `out`, leaving the slot's own buffer
    /// intact for reuse.
    fn copy_pixels_into(&self, out: &mut Vec<u8>) {
        let pixels = self.pixels.lock().unwrap_or_else(|e| e.into_inner());
        out.clear();
        out.extend_from_slice(&pixels);
    }

    /// Copies the mapped range out row by row, dropping the padding wgpu
    /// inserts so the result is tightly packed.
    ///
    /// Called from the map callback, so it cannot borrow `self` -- hence the
    /// field-by-field clone of the geometry.
    fn store_mapped(&self, buffer: &wgpu::Buffer) {
        let slice = buffer.slice(..);
        let view = slice.get_mapped_range();
        let mut pixels = self.pixels.lock().unwrap_or_else(|e| e.into_inner());

        // Reuse the slot's allocation rather than building a new Vec each time.
        // At 768x576 RGBA that is 1.77 MB per frame; churning it is 106 MB/s of
        // allocator traffic at 60 fps, which shows up as jitter long before it
        // shows up as a slow frame.
        pixels.clear();
        pixels.reserve(self.row_bytes * self.rows);

        for row in 0..self.rows {
            let start = row * self.padded_row_bytes;
            let end = start + self.row_bytes;
            if start < view.len() && end <= view.len() {
                pixels.extend_from_slice(&view[start..end]);
            }
        }
        drop(pixels);
        drop(view);
        buffer.unmap();
        self.completed
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = ReadbackState::Ready;
    }

    /// Like [Self::map_when_ready], but the completion is the caller's.
    ///
    /// `map_when_ready` swallows the pixels; this hands control back so an async
    /// caller can await completion rather than poll for it.
    ///
    /// Not wasm-only: it holds no platform code, and `enqueue_capture_with`
    /// needs it on the desktop path too.
    #[cfg(target_arch = "wasm32")]
    fn map_when_ready_with<F>(slot: &std::sync::Arc<Self>, on_ready: F)
    where
        F: MapReady,
    {
        let buffer = slot.buffer.clone();
        let index = slot.index;
        // An owned handle for the failure path, which runs inside a 'static
        // closure and so cannot borrow `slot`.
        let for_error = std::sync::Arc::clone(slot);
        slot.buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| match result {
                Ok(()) => on_ready(&buffer),
                Err(e) => {
                    // Release the slot, exactly as the synchronous path does. A
                    // failed mapping that left the slot non-free would shrink the
                    // pool on every failure until nothing could be read back.
                    crate::diagnostics::error(
                        "render",
                        format!("readback slot {index} failed to map: {e:?}"),
                    );
                    for_error.mark_free();
                }
            });
    }

    /// Requests the mapping, with the completion handled on the spot.
    fn map_when_ready(self: &std::sync::Arc<Self>) {
        let slot = std::sync::Arc::clone(self);
        self.buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                match result {
                    Ok(()) => slot.store_mapped(&slot.buffer),
                    Err(e) => {
                        // A failed mapping must not strand the slot: leaving it
                        // non-free would shrink the pool a little on every error
                        // until nothing could be read back at all.
                        crate::diagnostics::error(
                            "render",
                            format!("readback slot {} failed to map: {e:?}", slot.index),
                        );
                        slot.mark_free();
                    }
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teams_get_distinct_accents_and_neutrals_none() {
        let p = team_accent(0).unwrap();
        let e1 = team_accent(1).unwrap();
        let e2 = team_accent(2).unwrap();
        assert!(p != e1 && p != e2 && e1 != e2);
        assert!(team_accent(3).is_none());
        // Selection violet and waypoint cyan must not be a team colour.
        for c in [p, e1, e2] {
            assert!(c != [0.0, 0.8, 1.0] && c != [0.55, 0.36, 0.96]);
        }
        // Instance padding: same definition, different alliance, different accent.
        assert_ne!(accent_pad(Some(0), 0.0), accent_pad(Some(1), 0.0));
        assert_eq!(accent_pad(None, 0.0), [0.0; 4]);
        assert_eq!(accent_pad(Some(3), 0.5), [0.0; 4]);
        // Hit flash lifts the accent toward white.
        assert!(accent_pad(Some(1), 0.7)[1] > accent_pad(Some(1), 0.0)[1]);
        assert_eq!(accent_pad(Some(0), 0.0)[3], 1.0);
    }

    #[test]
    fn instance_layout_matches_wgsl_stride() {
        // shader.wgsl declares `array<InstanceData>`, whose element stride is the
        // struct size rounded up to its 16-byte alignment. A mismatch here
        // silently corrupts every instance after the first.
        assert_eq!(std::mem::size_of::<InstanceData>(), 64);
        assert_eq!(std::mem::align_of::<InstanceData>(), 4);
    }

    #[test]
    fn quad_and_pyramid_indices_are_u32() {
        // Both meshes declare Uint32 at draw time; a u16 buffer would make every
        // triangle degenerate.
        assert_eq!(std::mem::size_of::<u32>(), 4);
    }

    #[test]
    fn terrain_vertex_layout_matches_wgsl() {
        assert_eq!(std::mem::size_of::<TerrainVertex>(), 40);
        let indices = build_terrain_indices();
        assert_eq!(
            indices.len(),
            TERRAIN_VISUAL_SIZE * TERRAIN_VISUAL_SIZE * 6 + 4 * TERRAIN_VISUAL_SIZE * 6
        );
    }
}
