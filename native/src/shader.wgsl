// Quick-RTS forward renderer.
//
// Primitives are drawn instanced via a `VertexStepMode::Instance` vertex buffer
// so the exact same WGSL runs on WebGPU, Vulkan, Metal, DX12, GLES, and WebGL2
// (WebGL2 has no vertex-stage storage buffers). Per-draw uniform buffer rewrites
// are not used, because queue writes are ordered ahead of command-buffer
// submission and would make every draw observe only the final value.

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tex_coords: vec2<f32>,
    @location(6) material: f32,
    @location(8) joint: f32,
    @location(9) ao: f32,
};

// Layout must match `InstanceData` in renderer.rs (64 bytes, stride 64).
struct InstanceInput {
    @location(3) pos_scale: vec4<f32>,
    @location(4) color_type: vec4<f32>,
    @location(5) normal_walk: vec4<f32>,
    // Team accent: `xyz` colour, `w` = 1 + side for anything wearing a livery.
    @location(7) accent: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) local_xy: vec2<f32>,
    // Skin coordinates, already mapped into this mesh's atlas cell by the CPU.
    @location(6) uv: vec2<f32>,
    @location(3) @interpolate(flat) render_type: f32,
    // World position, needed for distance fog and the water surface ripple.
    // Interpolated rather than recomputed from the instance buffer, because a
    // quad's corners are what carry it across the cell.
    @location(4) world_pos: vec3<f32>,
    // 1.0 on a water cell. Carried through so the fragment stage can animate
    // the surface without knowing anything about terrain.
    @location(5) @interpolate(flat) is_water: f32,
    @location(8) @interpolate(flat) material: f32,
    @location(9) local_height: f32,
    @location(7) @interpolate(flat) accent: vec4<f32>,
    // Position and normal in the model's own space, so paint and panel seams turn
    // with the unit instead of sliding over it.
    @location(10) local_pos: vec3<f32>,
    @location(11) local_normal: vec3<f32>,
    @location(12) ao: f32,
};

struct Globals {
    view_proj: mat4x4<f32>,
    // Camera position, for distance fog.
    camera: vec4<f32>,
    // Elapsed time in seconds, for water motion.
    time: vec4<f32>,
    // Visible half-extent of the orthographic box in `x` -- that is, the zoom.
    // Fog is measured against this rather than against world units, because the
    // whole map spans only two world units, so a world-space distance test never
    // fires no matter how far out the camera pulls.
    view_extent: vec4<f32>,
    // Per side: hull rgb + gloss, then trim rgb + pattern. See livery.rs.
    livery: array<vec4<f32>, 6>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var fog_sampler: sampler;
@group(0) @binding(2) var fog_tex: texture_2d<f32>;

// The unit skin atlas: every mesh kind owns a cell in one shared texture.
//
// One texture for the battlefield rather than one per mesh, because every mesh
// is drawn from the same bind group -- switching textures per mesh would mean a
// bind group change per draw call, and the instanced draw is the thing that
// keeps a hundred units at one draw each.
@group(1) @binding(0) var skin_sampler: sampler;
@group(1) @binding(1) var skin_atlas: texture_2d<f32>;

const RT_MESH: f32 = 0.0;
const RT_RING: f32 = 1.0;
const RT_DOT: f32 = 2.0;
const RT_TERRAIN: f32 = 3.0;
const RT_TRACER: f32 = 4.0;
const RT_IMPACT: f32 = 5.0;
const RT_SHADOW: f32 = 6.0;
const RT_MOTE: f32 = 7.0;
const RT_REPAIR: f32 = 8.0;
const RT_HEAL_MARK: f32 = 9.0;

// From the left and slightly in front. The camera looks north, so the faces it
// sees are the south ones: a sun behind the models left every one of them in shade.
// Must match renderer.rs.
const WATER_SURFACE_Z: f32 = -0.024;
const LIGHT_DIR: vec3<f32> = vec3<f32>(-0.6126, -0.3216, 0.7220);
const BACK_LIGHT_DIR: vec3<f32> = vec3<f32>(0.6900, 0.3100, 0.6540);

// Distant terrain fades toward this, matching the dark obsidian studio canvas
// clear colour `(0.008, 0.010, 0.016)` linear (~#161922 sRGB) so the diorama
// dissolves smoothly into the Studio shell.
const FOG_COLOR: vec3<f32> = vec3<f32>(0.008, 0.010, 0.016);

// ---------------------------------------------------------------------------
// Ground detail
// ---------------------------------------------------------------------------
//
// Terrain is drawn as one flat-shaded quad per cell, so at 20x20 every cell is a
// single flat colour and the map reads as a grid of blocks. That blockiness is
// the single most artificial thing about the battlefield.
//
// Rather than model this with geometry -- 20x20 quads cannot describe ground --
// the surface gets procedural mottling in the fragment stage. Two octaves of
// value noise, plus a little extra on steep ground where scree collects.

fn hash21(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    p3 += dot(p3, vec3<f32>(p3.y, p3.z, p3.x) + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn value_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    // Smoothstep the interpolation, or the noise shows its grid and the map ends
    // up blocky for a different reason.
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn apply_fog_of_war(col: vec3<f32>, vis: f32) -> vec3<f32> {
    let shroud_col = vec3<f32>(0.014, 0.018, 0.028);
    let explored_col = col * vec3<f32>(0.36, 0.40, 0.48);
    return select(
        mix(shroud_col, explored_col, clamp(vis * 2.0, 0.0, 1.0)),
        mix(explored_col, col, clamp((vis - 0.5) * 2.0, 0.0, 1.0)),
        vis >= 0.5,
    );
}

fn fog_of_war_sample(world_xy: vec2<f32>) -> f32 {
    let uv = clamp(world_xy * 0.5 + vec2<f32>(0.5, 0.5), vec2<f32>(0.0), vec2<f32>(1.0));
    return textureSampleLevel(fog_tex, fog_sampler, uv, 0.0).r;
}

/// How fogged a world position is, from 0 at the centre of the view to 1 at its
/// corners.
///
/// Measured in units of the visible half-extent, which is what zoom actually is.
/// A world-space distance would be useless here: the entire map is two units
/// across, so nothing is ever far enough away to fade.
fn fog_amount(world: vec3<f32>) -> f32 {
    let extent = max(globals.view_extent.x, 0.0001);
    let d = length(world - globals.camera.xyz) / extent;
    // Nothing within the middle of the view, and a gentle fade past it. The first
    // version reached 50% at the corners, which turned the whole map grey and
    // read as haze rather than as distance.
    return clamp((d - 0.75) / 1.6, 0.0, 1.0) * 0.30;
}

/// Fractional Brownian motion: octaves of value noise, each half the amplitude
/// and twice the frequency of the last.
///
/// Three octaves rather than two. Two left a visible repeat -- the eye picks out
/// the coarse octave as blotches of a fixed size and reads them as stains rather
/// than as ground. The third octave is what makes the pattern lose its own
/// frequency, which is the difference between "noise" and "texture".
fn fbm(world: vec2<f32>) -> f32 {
    var sum = 0.0;
    var amplitude = 0.5;
    var frequency = 12.0;
    for (var octave = 0; octave < 3; octave++) {
        sum += value_noise(world * frequency) * amplitude;
        amplitude *= 0.5;
        frequency *= 2.17; // not exactly 2, so the octaves do not align
    }
    return sum; // already normalised: 0.5 + 0.25 + 0.125
}

/// Ground mottling in [0, 1].
fn ground_detail(world: vec2<f32>) -> f32 {
    return clamp(fbm(world), 0.0, 1.0);
}

/// A second, decorrelated field used to vary hue rather than brightness.
///
/// Brightness-only mottling is why the battlefield still read as flat: varying
/// the value of one colour leaves the hue constant, and the eye reads a single
// hue as a flat fill however much its brightness moves. Two independent fields
/// let the ground drift warm and cool as well as light and dark, which is what
/// breaks up a large region.
fn ground_tint(world: vec2<f32>) -> f32 {
    let shifted = world + vec2<f32>(37.2, 11.9);
    return clamp(value_noise(shifted * 9.0) * 0.65 + fbm(shifted * 21.0) * 0.35, 0.0, 1.0);
}

/// Exposed rock and scree, for ground steep enough to shed soil.
fn rock_colour(base: vec3<f32>, slope: f32, grit: f32) -> vec3<f32> {
    // A desaturated grey-brown, warm enough to sit in the same light as the soil
    // rather than reading as a different material pasted on top.
    let rock = vec3<f32>(0.42, 0.39, 0.35) * (0.82 + grit * 0.36);
    // Only the steeper ground turns, and it turns progressively, so a hillside
    // grades into a cliff instead of flipping at a threshold.
    return mix(base, rock, smoothstep(0.30, 0.85, slope));
}

// Terrain colour is *not* computed here.
//
// It used to be, and the editor minimap had a Dart copy of the same palette --
// two languages to keep in step, which is a thing that quietly does not stay in
// step. The palette now lives in `native/src/terrain.rs` and arrives in the
// instance buffer, so the battlefield and the minimap are the same numbers.
//
// What stays here is what genuinely needs to run per pixel: lighting, water
// motion, and fog.

/// Turns the camera's nearness back into clip depth (the box is 20 units deep).
fn depth_nudge(scale: f32, amount: f32) -> f32 {
    return -amount * scale / 20.0;
}

@vertex
fn vs_main(model: VertexInput, inst: InstanceInput) -> VertexOutput {
    return place(model, inst);
}

// ---------------------------------------------------------------------------
// Silhouettes: cast shadows and outlines, from the same posed vertices.
// ---------------------------------------------------------------------------

struct SilhouetteOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) @interpolate(flat) color: vec3<f32>,
    @location(1) world_xy: vec2<f32>,
};

@vertex
fn vs_cast_shadow(model: VertexInput, inst: InstanceInput) -> SilhouetteOutput {
    let posed = place(model, inst);
    let base = inst.pos_scale.z;
    let height = max(posed.world_pos.z - base, 0.0) * 0.85;
    let ground = posed.world_pos.xy - LIGHT_DIR.xy / LIGHT_DIR.z * height;
    var out: SilhouetteOutput;
    out.clip_position = globals.view_proj * vec4<f32>(ground, base + 0.001, 1.0);
    // Enough to clear the slope it falls on, far less than a unit is tall.
    out.clip_position.z += depth_nudge(inst.pos_scale.w, 0.30);
    out.color = vec3<f32>(0.0);
    out.world_xy = ground;
    return out;
}

@fragment
fn fs_cast_shadow(in: SilhouetteOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(0.010, 0.016, 0.050, 0.56);
}

fn outline(model: VertexInput, inst: InstanceInput, side: vec2<f32>) -> SilhouetteOutput {
    let posed = place(model, inst);
    var out: SilhouetteOutput;
    out.clip_position = posed.clip_position;
    // Thinner as the view pulls out, or a small unit becomes all outline.
    let px = mix(1.5, 0.9, smoothstep(0.35, 0.9, globals.view_extent.x));
    out.clip_position.x += side.x * px * globals.view_extent.z;
    out.clip_position.y += side.y * px * globals.view_extent.w;
    // Behind its own model, so only the contour survives.
    out.clip_position.z += depth_nudge(inst.pos_scale.w, -0.22);
    out.color = inst.accent.xyz * 0.10 + vec3<f32>(0.004, 0.005, 0.009);
    out.world_xy = posed.world_pos.xy;
    if (inst.accent.w < 0.5) {
        // Scenery and resources stay soft; collapse the triangle.
        out.clip_position = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    }
    return out;
}

@vertex
fn vs_outline_0(model: VertexInput, inst: InstanceInput) -> SilhouetteOutput {
    return outline(model, inst, vec2<f32>(1.0, 0.7));
}
@vertex
fn vs_outline_1(model: VertexInput, inst: InstanceInput) -> SilhouetteOutput {
    return outline(model, inst, vec2<f32>(-1.0, 0.7));
}
@vertex
fn vs_outline_2(model: VertexInput, inst: InstanceInput) -> SilhouetteOutput {
    return outline(model, inst, vec2<f32>(0.7, -1.0));
}
@vertex
fn vs_outline_3(model: VertexInput, inst: InstanceInput) -> SilhouetteOutput {
    return outline(model, inst, vec2<f32>(-0.7, -1.0));
}

@fragment
fn fs_outline(in: SilhouetteOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(apply_fog_of_war(in.color, fog_of_war_sample(in.world_xy)), 1.0);
}

fn place(model: VertexInput, inst: InstanceInput) -> VertexOutput {
    let inst_pos = inst.pos_scale.xyz;
    let inst_scale = inst.pos_scale.w;
    let inst_color = inst.color_type.xyz;
    let inst_render_type = inst.color_type.w;
    let inst_normal = inst.normal_walk.xyz;
    let inst_walkable = inst.normal_walk.w;
    var out: VertexOutput;

    var world_pos: vec3<f32>;
    var world_normal: vec3<f32> = model.normal;
    if (inst_render_type == RT_REPAIR) {
        world_pos = inst_pos + inst_normal * (model.position.x * 0.5 + 0.5)
            + vec3<f32>(inst.accent.xy * inst_scale * model.position.y, 0.0);
    } else if (inst_render_type == RT_HEAL_MARK) {
        world_pos = inst_pos + vec3<f32>(model.position.xy * inst.accent.xy * inst_scale, 0.0);
    } else if (inst_render_type == RT_TRACER) {
        // Orient the quad along the bolt's XY travel direction so `local_xy.x`
        // runs tail->head (half-length in `inst_normal.z`) and `local_xy.y`
        // spans its glowing width (`inst_scale`).
        let raw_dir = inst_normal.xy;
        let dir_len = max(length(raw_dir), 0.0001);
        let fwd = raw_dir / dir_len;
        let right = vec2<f32>(-fwd.y, fwd.x);
        let half_len = inst_normal.z;
        let offset_xy = fwd * (model.position.x * half_len) + right * (model.position.y * inst_scale);
        world_pos = vec3<f32>(
            inst_pos.x + offset_xy.x,
            inst_pos.y + offset_xy.y,
            inst_pos.z + model.position.z
        );
    } else if (inst_render_type == RT_MESH) {
        // Rotate unit meshes around Z by facing `(cos, sin)` carried in `inst_normal.xy`.
        let fl = length(inst_normal.xy);
        let cf = select(1.0, inst_normal.x / max(fl, 0.0001), fl > 0.01);
        let sf = select(0.0, inst_normal.y / max(fl, 0.0001), fl > 0.01);
        var local = model.position;
        // Mesh instances reuse normal.z for gait phase and walkable for recoil.
        if (abs(model.joint) == 1.0 && inst_normal.z > 0.0) {
            let phase = inst_normal.z - 1.0;
            let foot = clamp(1.0 - local.z / 0.17, 0.0, 1.0);
            local.x += model.joint * sin(phase) * 0.078 * foot;
            local.z += max(0.0, model.joint * cos(phase)) * 0.046 * foot;
        } else if (model.joint == 2.0) {
            local.x -= inst_walkable * 0.064;
        } else if (model.joint == 4.0 && inst_walkable < 0.0) {
            // Pivot the scoop around its hinge as the repair pulse leaves the cab.
            let angle = -inst_walkable * 0.58;
            let hinge = local.xz - vec2<f32>(0.1, 0.11);
            local.x = 0.1 + hinge.x * cos(angle) - hinge.y * sin(angle);
            local.z = 0.11 + hinge.x * sin(angle) + hinge.y * cos(angle);
        } else if (model.joint == 3.0) {
            let gust = sin(dot(inst_pos.xy, vec2<f32>(13.0, 7.0)) - globals.time.x * 1.7);
            let bend = local.z * local.z * (0.034 + gust * 0.055);
            local.x += cf * bend;
            local.y -= sf * bend;
        }
        let rx = local.x * cf - local.y * sf;
        let ry = local.x * sf + local.y * cf;
        world_pos = inst_pos + vec3<f32>(rx, ry, local.z) * inst_scale;
        world_normal = vec3<f32>(
            model.normal.x * cf - model.normal.y * sf,
            model.normal.x * sf + model.normal.y * cf,
            model.normal.z
        );
    } else {
        world_pos = vec3<f32>(
            model.position.x * inst_scale + inst_pos.x,
            model.position.y * inst_scale + inst_pos.y,
            model.position.z * inst_scale + inst_pos.z
        );
    }

    out.clip_position = globals.view_proj * vec4<f32>(world_pos, 1.0);
    if (inst_render_type == RT_MESH) {
        // A slope must not swallow the feet of whoever stands on it.
        out.clip_position.z += depth_nudge(inst_scale, 0.45);
    } else {
        // Decals and effects are far thinner than anything they lie on.
        out.clip_position.z += depth_nudge(inst_scale, 0.12);
    }
    out.local_xy = model.position.xy;
    out.uv = model.tex_coords;
    out.material = model.material;
    out.local_height = model.position.z;
    out.local_pos = model.position;
    out.local_normal = model.normal;
    out.ao = model.ao;
    out.render_type = inst_render_type;
    out.normal = world_normal;
    out.world_pos = world_pos;
    out.is_water = inst_walkable;
    out.accent = inst.accent;

    if (inst_render_type == RT_TERRAIN) {
        let diffuse = clamp(dot(normalize(inst_normal), LIGHT_DIR), 0.38, 1.0);
        out.color = inst_color * diffuse;
    } else {
        out.color = inst_color;
    }

    return out;
}

// ---------------------------------------------------------------------------
// Connected heightmap terrain pipeline
// ---------------------------------------------------------------------------
//
// Draws the continuous indexed (MAP_SIZE+1)x(MAP_SIZE+1) surface mesh plus its
// solid edge skirt in one draw call, eliminating the stair-step gaps that
// instanced flat quads produced along steep hills and shorelines.

struct TerrainVertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) is_water: f32,
    // Baked on the CPU: sunlight reaching the ground, then open sky.
    @location(4) shade: vec2<f32>,
};

struct TerrainVertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) world_pos: vec3<f32>,
    @location(3) is_water: f32,
    @location(4) shade: vec2<f32>,
};

@vertex
fn vs_terrain(v: TerrainVertexInput) -> TerrainVertexOutput {
    var out: TerrainVertexOutput;
    out.clip_position = globals.view_proj * vec4<f32>(v.position, 1.0);
    out.color = v.color;
    out.normal = v.normal;
    out.world_pos = v.position;
    out.is_water = v.is_water;
    out.shade = v.shade;
    return out;
}

/// Short crisp strokes -- grass tips, pebbles, cracks -- scattered over the ground.
///
/// Smooth noise alone reads as an out-of-focus photograph. A few hard-edged marks
/// give the eye something to focus on, and a sense of scale. They fade out before
/// they get small enough to shimmer.
fn ground_marks(p: vec2<f32>, extent: f32) -> f32 {
    let fade = 1.0 - smoothstep(0.7, 1.3, extent);
    let q = p * 62.0;
    let cell = floor(q);
    let pick = hash21(cell);
    if (pick > 0.34 || fade <= 0.0) {
        return 1.0;
    }
    let jitter = vec2<f32>(hash21(cell + 17.3), hash21(cell + 41.7)) * 0.5 + 0.25;
    let d = fract(q) - jitter;
    // Three leaning blades from one root.
    var ink = 0.0;
    for (var i = -1; i <= 1; i++) {
        let lean = f32(i) * 0.55;
        let across = abs(d.x - f32(i) * 0.045 - lean * d.y);
        ink = max(ink, (1.0 - smoothstep(0.012, 0.045, across))
            * smoothstep(-0.02, 0.02, d.y) * (1.0 - smoothstep(0.12, 0.23, d.y)));
    }
    return 1.0 + ink * fade * select(-0.20, 0.17, pick < 0.17);
}

/// Low rolling relief, finer than the height grid can carry.
fn ground_swell(gp: vec2<f32>) -> f32 {
    return value_noise(gp * 6.5) * 0.64 + value_noise(gp * 17.0 + 9.3) * 0.36;
}

// Light and grain are baked by sync_terrain_mesh when loading the map.
@fragment
fn fs_terrain_gl(in: TerrainVertexOutput) -> @location(0) vec4<f32> {
    let wp = in.world_pos.xy;
    let visibility = fog_of_war_sample(wp);
    // Fully unexplored ground has a constant colour. Avoid water, lighting and
    // distance-fog work there, particularly in the zoomed-out campaign view.
    if (visibility <= 0.0) {
        return vec4<f32>(0.014, 0.018, 0.028, 1.0);
    }
    let light = in.shade.x;
    let grain = in.shade.y;
    var col = in.color * light * (0.93 + 0.14 * grain);
    if (in.is_water > 0.3) {
        let ripple = sin(wp.x * 91.0 + wp.y * 47.0 + globals.time.x * 1.6);
        let water = in.color * (0.93 + 0.08 * ripple + 0.12 * grain);
        let shore = 1.0 - smoothstep(0.36, 0.60, in.is_water);
        let mix_water = smoothstep(0.33, 0.43, in.is_water)
            * (1.0 - smoothstep(0.004, 0.016, in.world_pos.z - WATER_SURFACE_Z));
        col = mix(col, water + vec3<f32>(0.22 * shore), mix_water);
    }
    col = mix(col, FOG_COLOR, fog_amount(in.world_pos));
    return vec4<f32>(apply_fog_of_war(col, visibility), 1.0);
}

@fragment
fn fs_terrain(in: TerrainVertexOutput) -> @location(0) vec4<f32> {
    let n = normalize(in.normal);
    let wp = in.world_pos.xy;
    let t = globals.time.x;
    let fow_vis = fog_of_war_sample(wp);

    // Solid diorama bedrock edge skirt: stratified dark geological cutaway
    // fading cleanly into the dark studio obsidian void.
    if (in.is_water < -0.5) {
        let strata_band = 0.5 + 0.5 * sin(in.world_pos.z * 85.0 + value_noise(wp * 24.0) * 4.5);
        let grain = value_noise(vec2<f32>(wp.x * 32.0 + wp.y * 32.0, in.world_pos.z * 72.0));
        let ndl = max(dot(n, LIGHT_DIR), 0.0);
        let skirt_light = vec3<f32>(0.24, 0.27, 0.34) + vec3<f32>(0.72, 0.70, 0.68) * ndl;
        var skirt = in.color * skirt_light * (0.78 + strata_band * 0.20 + grain * 0.14);
        let depth_fade = smoothstep(-0.02, -0.14, in.world_pos.z);
        skirt = mix(skirt, FOG_COLOR, depth_fade * 0.65);
        skirt = mix(skirt, FOG_COLOR, fog_amount(in.world_pos));
        return vec4<f32>(skirt, 1.0);
    }

    // -----------------------------------------------------------------------
    // Land shading: macro fBM + crisp grass/soil clumps + micro-normal relief
    // + stratified cliff rock faces + damp shoreline sand + alpine snow peaks.
    // -----------------------------------------------------------------------
    // Everything below is measured against the units, not the map, so a blade of
    // grass is the same size beside a rifleman on a small map and a large one.
    let gp = wp * globals.view_extent.y;
    let detail = ground_detail(wp);
    let tint = ground_tint(wp);
    let tufts = value_noise(gp * 38.0) * 0.55 + value_noise(gp * 82.0) * 0.45;
    let fine_grit = value_noise(gp * 210.0);

    // Finite-difference micro-normal perturbation for tactile sunlit soil & stone.
    let eps = 0.0045;
    let h0 = value_noise(gp * 46.0) * 0.7 + value_noise(gp * 96.0) * 0.3;
    let hx = value_noise((gp + vec2<f32>(eps, 0.0)) * 46.0) * 0.7
           + value_noise((gp + vec2<f32>(eps, 0.0)) * 96.0) * 0.3;
    let hy = value_noise((gp + vec2<f32>(0.0, eps)) * 46.0) * 0.7
           + value_noise((gp + vec2<f32>(0.0, eps)) * 96.0) * 0.3;
    // Hummocks a few strides across. Too small to matter to anyone walking over
    // them, and the difference between a field and a sheet of felt.
    let rough = vec2<f32>(
        ground_swell(gp - vec2<f32>(0.02, 0.0)) - ground_swell(gp + vec2<f32>(0.02, 0.0)),
        ground_swell(gp - vec2<f32>(0.0, 0.02)) - ground_swell(gp + vec2<f32>(0.0, 0.02)),
    );
    let land_n = normalize(n + vec3<f32>((h0 - hx) * 0.26, (h0 - hy) * 0.26, 0.0)
        + vec3<f32>(rough * 0.95, 0.0));

    let land_ndl = max(dot(land_n, LIGHT_DIR), 0.0);
    let land_back = max(dot(land_n, BACK_LIGHT_DIR), 0.0);
    let hemi = mix(
        vec3<f32>(0.18, 0.22, 0.30),
        vec3<f32>(0.34, 0.40, 0.48),
        clamp(land_n.z * 0.5 + 0.5, 0.0, 1.0)
    );
    // Warm where the sun lands, cool where it does not. The split in hue does as
    // much as the split in brightness to say which way a slope faces.
    let sun = in.shade.x * smoothstep(0.30, 0.95, land_ndl);
    let land_light = hemi * in.shade.y * vec3<f32>(0.92, 1.0, 1.16)
        + vec3<f32>(1.30, 1.14, 0.86) * (sun * 0.80)
        + vec3<f32>(0.52, 0.64, 0.78) * (land_back * 0.12 * in.shade.y);

    // Subtle elevation-based valley darkening so ridges pop cleanly from lowlands.
    let elev_ao = clamp(0.86 + in.world_pos.z * 0.55, 0.80, 1.14);

    var land = in.color;
    land *= (0.83 + detail * 0.20 + (tufts - 0.5) * 0.10 + (fine_grit - 0.5) * 0.07) * elev_ao;
    land *= ground_marks(gp, globals.view_extent.x * globals.view_extent.y);
    land *= mix(
        vec3<f32>(1.05, 1.00, 0.90),
        vec3<f32>(0.93, 1.00, 1.04),
        tint
    );

    // Stratified cliff faces & fracture seams on steep slopes, harmonised with
    // each biome's regional geology (red sandstone, dark basalt, glacial slate).
    let slope = clamp(1.0 - max(n.z, 0.0), 0.0, 1.0);
    let strata = 0.5 + 0.5 * sin(in.world_pos.z * 75.0 * max(globals.view_extent.y * 0.5, 1.0) + detail * 5.5 + tufts * 2.4);
    let crack = smoothstep(
        0.16,
        0.56,
        value_noise(vec2<f32>(wp.x * 46.0 + wp.y * 28.0, in.world_pos.z * 60.0))
    );
    let cliff_tint = mix(in.color * 0.80, vec3<f32>(0.36, 0.34, 0.33), 0.38);
    let cliff_col = cliff_tint * (0.72 + strata * 0.32) * (0.76 + crack * 0.30);
    land = mix(land, cliff_col, smoothstep(0.10, 0.34, slope));

    // Damp shoreline sand / scorched caldera rim right along the waterline.
    let wet_shore = smoothstep(0.02, 0.34, in.is_water) * (1.0 - smoothstep(0.36, 0.50, in.is_water));
    land = mix(land, land * vec3<f32>(0.68, 0.66, 0.60), wet_shore * 0.70);

    // Alpine peak highlight — bright snow on cool/temperate peaks, warm sunlit
    // rim on arid/volcanic peaks so desert mesas don't turn winter-white.
    let warm_biome = smoothstep(0.08, 0.25, in.color.r - in.color.b);
    let peak_tint = mix(vec3<f32>(0.90, 0.94, 0.98), in.color * 1.32, warm_biome);
    let snow_cap = smoothstep(0.28, 0.37, in.world_pos.z) * smoothstep(0.55, 0.85, land_n.z);
    land = mix(land, peak_tint * (0.93 + tufts * 0.12), snow_cap * 0.68);
    land *= land_light;

    // -----------------------------------------------------------------------
    // Flat theme-aware liquid surface: alpine turquoise->sapphire, emerald bog,
    // glacial ice-cyan, arcane amethyst, or glowing molten volcanic lava!
    // -----------------------------------------------------------------------
    let depth = smoothstep(0.36, 0.86, in.is_water);
    // MapTheme::Ashlands. A red desert shoreline is still water.
    let is_lava = select(0.0, 1.0, globals.time.y == 6.0);

    // Water palette derived from the theme's `Biome::Water` vertex albedo.
    let shallow_water = clamp(in.color * vec3<f32>(0.85, 1.35, 1.12) + vec3<f32>(0.01, 0.04, 0.04), vec3<f32>(0.02), vec3<f32>(0.95));
    let deep_water = clamp(in.color * vec3<f32>(0.24, 0.32, 0.44), vec3<f32>(0.01), vec3<f32>(0.45));
    var water = mix(shallow_water, deep_water, depth);

    // Animated underwater caustics shimmering in translucent shallows.
    let c1 = value_noise(wp * 34.0 + vec2<f32>(t * 0.35, -t * 0.25));
    let c2 = value_noise(wp * 52.0 + vec2<f32>(-t * 0.28, t * 0.32));
    let caustic = smoothstep(0.45, 0.84, c1 * c2 * 2.15);
    water += (shallow_water * 0.85 + vec3<f32>(0.06, 0.12, 0.12)) * caustic * (1.0 - depth) * 0.48;

    // Crossed animated wave swells + fine capillary chop -> perturbed water normal.
    let p = wp * 24.0;
    let wdx = cos(p.x * 1.4 + t * 2.1) * 0.11
            + cos((p.x + p.y) * 2.5 - t * 2.8) * 0.08
            + (value_noise(wp * 95.0 + vec2<f32>(t * 0.6, -t * 0.4)) - 0.5) * 0.10;
    let wdy = -sin(p.y * 1.3 - t * 1.7) * 0.11
            + cos((p.x - p.y) * 2.3 + t * 2.3) * 0.08
            + (value_noise(wp * 95.0 + vec2<f32>(-t * 0.4, t * 0.6)) - 0.5) * 0.10;
    let wn = normalize(vec3<f32>(wdx, wdy, 1.0));

    let w_ndl = max(dot(wn, LIGHT_DIR), 0.0);
    water *= 0.74 + w_ndl * 0.48;

    // Sky reflection + crisp sunlit specular sparkles on wave crests.
    let view_w = normalize(vec3<f32>(0.0, -0.58, 0.81));
    let half_w = normalize(LIGHT_DIR + view_w);
    let fresnel = pow(1.0 - max(dot(wn, view_w), 0.0), 3.2);
    water = mix(water, shallow_water * 0.72 + vec3<f32>(0.10, 0.16, 0.22), fresnel * 0.34);
    let sparkle = pow(max(dot(wn, half_w), 0.0), 48.0) * 0.62;
    water += vec3<f32>(0.90, 0.97, 1.0) * sparkle;

    // Crisp lacy shoreline foam hugging the bank contour.
    let foam_noise = value_noise(wp * 54.0 + vec2<f32>(t * 0.45, -t * 0.35)) * 0.60
                   + value_noise(wp * 115.0 - vec2<f32>(t * 0.65, t * 0.40)) * 0.40;
    let foam_pulse = 0.018 * sin(t * 2.1 + wp.x * 18.0 + wp.y * 15.0);
    let foam_band = smoothstep(0.33, 0.38, in.is_water + foam_pulse)
                  * (1.0 - smoothstep(0.39, 0.47, in.is_water + foam_pulse));
    let foam = smoothstep(0.38, 0.70, foam_noise) * foam_band;
    let foam_col = mix(vec3<f32>(0.84, 0.93, 0.97), shallow_water + vec3<f32>(0.35), 0.25);
    water = mix(water, foam_col, foam * 0.72);

    // Volcanic lava shading when the Ashlands theme paints molten caldera lakes.
    if (is_lava > 0.01) {
        let crust = value_noise(wp * 26.0 + vec2<f32>(t * 0.12, -t * 0.09)) * 0.62
                  + value_noise(wp * 64.0 - vec2<f32>(t * 0.18, t * 0.14)) * 0.38;
        let magma_vein = smoothstep(0.36, 0.76, crust);
        let cooled_crust = vec3<f32>(0.12, 0.045, 0.035);
        let molten_core = mix(vec3<f32>(0.95, 0.28, 0.04), vec3<f32>(1.0, 0.78, 0.20), magma_vein);
        var lava = mix(cooled_crust, molten_core, smoothstep(0.28, 0.72, crust) * (0.55 + depth * 0.45));
        lava += vec3<f32>(1.0, 0.55, 0.12) * foam_band * (0.45 + foam_noise * 0.55);
        water = mix(water, lava, is_lava);
    }

    // Only what lies at the waterline is water; the bluff above it is still rock.
    let water_mix = smoothstep(0.33, 0.43, in.is_water)
        * (1.0 - smoothstep(0.004, 0.016, in.world_pos.z - WATER_SURFACE_Z));
    var final_col = mix(land, water, water_mix);
    // Cloud shadows cross land and water together, anchored in world space.
    let wind = wp * 3.4 - vec2<f32>(0.085, 0.036) * t;
    let cloud = smoothstep(0.38, 0.78, value_noise(wind) * 0.72 + value_noise(wind * 2.3) * 0.28);
    final_col *= mix(vec3<f32>(1.04, 1.025, 1.0), vec3<f32>(0.75, 0.81, 0.90), cloud);
    final_col = mix(final_col, FOG_COLOR, fog_amount(in.world_pos));
    final_col = apply_fog_of_war(final_col, fow_vis);
    return vec4<f32>(final_col, 1.0);
}

/// Sheet-metal seams: a dark groove with a lit lip under it, and plates that do
/// not quite match. Returns a brightness offset around zero.
fn panel_seams(face: vec2<f32>) -> f32 {
    // Staggered like brickwork, or it reads as graph paper.
    let size = vec2<f32>(0.21, 0.13);
    let row = floor(face.y / size.y + 0.5);
    let q = vec2<f32>(face.x / size.x + 0.5 * (row - 2.0 * floor(row * 0.5)), face.y / size.y + 0.5);
    let f = fract(q);
    let from_edge = min(f, vec2<f32>(1.0) - f) * size;
    let groove = 1.0 - smoothstep(0.003, 0.009, min(from_edge.x, from_edge.y));
    let lip = (1.0 - smoothstep(0.008, 0.022, min(f.x * size.x, (1.0 - f.y) * size.y))) * (1.0 - groove);
    let plate = hash21(floor(q) + 3.7) - 0.5;
    // Darker toward the bottom of each plate, as if it were slightly dished.
    return -0.42 * groove + 0.20 * lip + 0.13 * plate + (f.y - 0.5) * 0.10;
}

/// Where a livery's second colour goes, 0..1. Order matches `livery::Pattern`.
fn livery_pattern(pattern: i32, p: vec3<f32>, face: vec2<f32>, near: f32) -> f32 {
    switch pattern {
        case 1: {
            let blot = value_noise(p.xy * 6.5 + p.z * 5.0) * 0.7 + value_noise(p.yx * 14.0 + p.z * 9.0) * 0.3;
            return smoothstep(0.50, 0.54, blot);
        }
        case 2: {
            let q = floor(vec2<f32>(p.x + p.z * 0.7, p.y - p.z * 0.7) * 17.0) / 17.0;
            return step(0.53, value_noise(q * 6.0) * 0.72 + value_noise(q * 15.0) * 0.28);
        }
        case 3: {
            let a = fract((p.x * 1.3 + p.y * 0.8 + p.z) * 2.6);
            let b = fract((p.x * -0.7 + p.y * 1.5 + p.z * 0.6) * 1.9);
            return step(0.55, max(a, b) - min(a, b) * 0.5);
        }
        case 4: {
            let v = fract((p.x - abs(p.y) * 0.9 + p.z * 0.5) * 3.2);
            return step(0.70, v);
        }
        case 5: {
            let q = vec2<f32>(p.x + p.z * 0.6, p.y + p.z * 0.4) * 5.0;
            let c = floor(q);
            let f = fract(q) - 0.5;
            let along = select(f.y, f.x, hash21(c) > 0.5);
            let trace = 1.0 - smoothstep(0.03, 0.09, abs(along));
            let node = 1.0 - smoothstep(0.12, 0.18, length(f));
            return max(trace, node * step(0.6, hash21(c + 5.1))) * mix(0.55, 1.0, near);
        }
        case 6: {
            // Only a band near the leading edge: hazard tape, not a tiger.
            let band = step(0.20, p.x) * step(p.x, 0.36);
            return band * select(0.25, 0.75, fract((p.y + p.x + p.z) * 7.0) > 0.5);
        }
        case 7: {
            let spots = value_noise(p.xy * 11.0 + p.z * 8.0);
            let rings = 0.5 + 0.5 * sin(p.x * 34.0 + spots * 5.0);
            return spots * 0.65 + rings * 0.35;
        }
        case 8: {
            let vein = abs(value_noise(p.xy * 7.0 + p.z * 9.0) - 0.5);
            return 1.0 - smoothstep(0.015, 0.075, vein);
        }
        default: { return 0.0; }
    }
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let far = smoothstep(0.12, 0.7, globals.view_extent.x);
    let fow_vis = fog_of_war_sample(in.world_pos.xy);
    // Selection ring: an annulus, so the selected unit stays visible inside it.
    // Quad vertices span `[-0.5, 0.5]`, so `* 2.0` maps the circle to `[0, 1]`.
    if (in.render_type == RT_RING) {
        let r = length(in.local_xy) * 2.0;
        // A thin outlined band at tactical zoom, widening at overview zoom.
        let width = mix(0.105, 0.26, far);
        let spoke = min(abs(in.local_xy.x), abs(in.local_xy.y)) < 0.028;
        if (r > 1.0 || r < 1.0 - width - select(0.0, 0.095, spoke)) {
            discard;
        }
        let rim = smoothstep(0.0, 0.026, min(1.0 - r, r - (1.0 - width)));
        let band = mix(vec3<f32>(0.075, 0.043, 0.19), in.color, rim);
        return vec4<f32>(select(band, vec3<f32>(0.88,0.80,1.0), spoke), 1.0);
    }

    // Waypoint marker: a filled disc rather than a square.
    if (in.render_type == RT_DOT) {
        if (length(in.local_xy) * 2.0 > 1.0) {
            discard;
        }
        return vec4<f32>(in.color, 1.0);
    }

    if (in.render_type == RT_REPAIR) {
        let across = abs(in.local_xy.y) * 2.0;
        let along = in.local_xy.x * 0.5 + 0.5;
        let pulse = 1.0 - smoothstep(0.0, 0.15, abs(along - in.is_water));
        let core = 1.0 - smoothstep(0.06, 0.34 + pulse * 0.32, across);
        let glow = 1.0 - smoothstep(0.0, 1.0, across);
        return vec4<f32>(mix(in.color, vec3<f32>(0.92, 1.0, 0.95), pulse * core),
            (core * 0.65 + glow * 0.34) * fow_vis);
    }
    if (in.render_type == RT_HEAL_MARK) {
        let p = abs(in.local_xy) * 2.0;
        let d = max(min(p.x,p.y) - 0.21, max(p.x,p.y) - 0.75);
        let fill = 1.0 - smoothstep(-0.08, 0.03, d);
        let opacity = (1.0 - smoothstep(0.09, 0.22, d)) * (1.0 - smoothstep(0.65,1.0,in.is_water));
        return vec4<f32>(mix(vec3<f32>(0.01,0.14,0.11), in.color, fill), opacity * fow_vis);
    }

    // Combat projectile bolt: white-hot leading core with a soft glowing tail.
    if (in.render_type == RT_TRACER) {
        let ax = in.local_xy.x; // -1 = tail, +1 = leading tip
        let ay = abs(in.local_xy.y);
        let tail_fade = smoothstep(-1.0, 0.35, ax);
        let tip_round = 1.0 - smoothstep(0.65, 1.0, ax);
        let radial = 1.0 - smoothstep(0.12, 1.0, ay);
        let core = (1.0 - smoothstep(0.0, 0.42, ay)) * smoothstep(-0.2, 0.65, ax);
        let alpha = clamp(tail_fade * tip_round * radial, 0.0, 1.0);
        if (alpha < 0.02) {
            discard;
        }
        let glow = mix(in.color, vec3<f32>(1.0, 1.0, 0.96), core * 0.78);
        return vec4<f32>(glow, alpha * 0.95);
    }

    // Soft ground contact shadow under every unit, structure, and resource node.
    if (in.render_type == RT_MOTE) {
        let radius2 = dot(in.local_xy, in.local_xy);
        let opacity = in.is_water * (1.0 - smoothstep(0.0, 1.0, radius2));
        return vec4<f32>(in.color, opacity * fow_vis);
    }

    // Muzzle flash / impact burst ring: bright expanding glow fading over age.
    if (in.render_type == RT_IMPACT) {
        let r = length(in.local_xy);
        let age = clamp(in.is_water, 0.0, 1.0);
        if (r > 1.0) {
            discard;
        }
        let ring = smoothstep(0.25, 0.72, r) * (1.0 - smoothstep(0.72, 1.0, r));
        let center_flash = (1.0 - smoothstep(0.0, 0.65, r)) * (1.0 - age);
        let alpha = clamp((ring * 0.9 + center_flash) * (1.0 - age * 0.85), 0.0, 1.0);
        if (alpha < 0.02) {
            discard;
        }
        let col = mix(in.color, vec3<f32>(1.0, 0.98, 0.92), center_flash * 0.8);
        return vec4<f32>(col, alpha);
    }

    if (in.render_type == RT_TERRAIN) {
        var base = in.color;

        // Mottling first, so the water shimmer and the fog operate on the
        // textured surface rather than on a flat wash.
        if (in.is_water < 0.5) {
            let detail = ground_detail(in.world_pos.xy);
            let tint = ground_tint(in.world_pos.xy);

            // Amplitude nearly doubled. +/-12% was below the threshold where the
            // eye reads variation as material rather than as a rendering fault,
            // which is why the ground still looked like flat colour with noise
            // faintly suggested on top.
            base *= 0.78 + detail * 0.44;

            // Warm/cool drift. Multiplying by a tint around 1.0 moves hue without
            // desaturating, so dry ground goes strawy and damp ground goes green
            // rather than both going grey.
            base *= mix(
                vec3<f32>(1.06, 0.99, 0.90),
                vec3<f32>(0.92, 1.00, 1.07),
                tint
            );

            // Slope-driven rock. The old code only *darkened* steep ground, which
            // made a cliff look like a shadow rather than like stone.
            let slope = 1.0 - clamp(
                dot(normalize(in.normal), vec3<f32>(0.0, 0.0, 1.0)), 0.0, 1.0
            );
            base = rock_colour(base, slope, detail);

            // A darker seam where the ground meets itself at a height step.
            //
            // Cheap contact shading: the cell-local coordinate is near an edge at
            // the same place the elevation changes, so fading toward the border
            // reads as the shadow a real cliff base would cast. Without it the
            // terraces have no thickness and the map looks like stacked paper.
            let cell = fract(in.world_pos.xy * 64.0);
            let edge = min(min(cell.x, 1.0 - cell.x), min(cell.y, 1.0 - cell.y));
            base *= 1.0 - smoothstep(0.0, 0.16, edge) * 0.22 * slope;
        }

        if (in.is_water > 0.5) {
            // Two crossed sine waves standing in for a ripple. Not a normal-map
            // ocean, but it moves, which is the whole point: still water reads as
            // a flat blue rectangle rather than as a liquid surface.
            let phase = in.world_pos.x * 5.0 + in.world_pos.y * 4.0;
            let ripple = sin(phase + globals.time.x * 1.6)
                       * sin(phase * 0.7 - globals.time.x * 1.1);
            let crest = clamp(ripple * 0.5 + 0.5, 0.0, 1.0);

            // Brighten the crests and darken the troughs, and lean the whole
            // thing toward the light so the surface catches it.
            base = mix(base * 0.86, base * 1.35, crest);
            // A moving glint band, kept subtle so it does not strobe.
            let glint = pow(crest, 12.0) * 0.5;
            base += vec3<f32>(0.55, 0.62, 0.7) * glint;

            // Depth: a broad, slow field that darkens and cools the water away
            // from the shore, so a lake has a body instead of being one flat
            // rectangle of teal. The gradient is in world space and therefore
            // survives a change of grid size.
            let depth = clamp(value_noise(in.world_pos.xy * 7.0 + vec2<f32>(3.1, 7.7)), 0.0, 1.0);
            base = mix(base * 0.78, base * 1.06, depth);
            base = mix(base, base * vec3<f32>(0.72, 0.88, 1.05), depth * 0.55);

            // Fine chop on top of the swell, so the surface has detail at a
            // working zoom rather than only when zoomed out.
            let chop = value_noise(
                in.world_pos.xy * 90.0 + vec2<f32>(globals.time.x * 0.7, -globals.time.x * 0.5)
            );
            base *= 0.94 + chop * 0.12;
        }

        // Distance fog. Ground far from the camera desaturates toward the sky
        // colour, which gives the map depth instead of reading as a flat sheet
        // of colour with no indication of scale.
        base = mix(base, FOG_COLOR, fog_amount(in.world_pos));

        return vec4<f32>(base, 1.0);
    }

    return vec4<f32>(in.color, 1.0);
}

// Ground decals need neither the skin atlas nor a fog lookup.
struct ContactVertex {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) local_xy: vec2<f32>,
};

@vertex
fn vs_contact(model: VertexInput, inst: InstanceInput) -> ContactVertex {
    let world = inst.pos_scale.xyz + model.position * inst.pos_scale.w;
    var clip = globals.view_proj * vec4<f32>(world, 1.0);
    clip.z += depth_nudge(inst.pos_scale.w, 0.12);
    return ContactVertex(clip, model.position.xy);
}

@fragment
fn fs_contact(in: ContactVertex) -> @location(0) vec4<f32> {
    let r = length(in.local_xy);
    if (r > 1.0) {
        discard;
    }
    let contact = exp(-dot(in.local_xy + vec2<f32>(0.14, -0.14),
        in.local_xy + vec2<f32>(0.14, -0.14)) * 6.0);
    let alpha = (0.41 * exp(-r*r*2.0) + 0.34*contact) * (1.0 - smoothstep(0.67, 1.0, r));
    if (alpha < 0.02) {
        discard;
    }
    return vec4<f32>(0.03, 0.04, 0.07, alpha);
}

// Opaque meshes never discard. Keep this separate from cutout overlays so
// the rasterizer can reject hidden fragments before shading them.
@fragment
fn fs_mesh(in: VertexOutput) -> @location(0) vec4<f32> {
    // Sample textures in uniform control flow at the top of the fragment shader
    // so WebGPU validation stays satisfied across every render_type branch.
    // Browsers reject derivatives taken inside a per-fragment branch, and naga
    // does not notice, so this stays at the top level.
    let local_width = fwidth(in.local_pos);
    let skin_texel = textureSampleBias(skin_atlas, skin_sampler, in.uv, -0.45);
    let skin = skin_texel.rgb;
    // Alpha channel = team accent mask (0 body material, 1 accent trim).
    // Distance boost: view_extent.x is the visible half-extent (1.0 = whole map,
    // ~0.1 = close-up). Zoomed out, grow the mask (lower threshold) and brighten
    // the accent so a ~13px unit still reads its team.
    let far = smoothstep(0.12, 0.7, globals.view_extent.x);
    let accent_mask = smoothstep(0.32 - 0.12 * far, 0.68 - 0.12 * far, skin_texel.a);
    let fow_vis = fog_of_war_sample(in.world_pos.xy);

    let n = normalize(in.normal);
    let ndl = max(dot(n, LIGHT_DIR), 0.0);
    let back_ndl = max(dot(n, BACK_LIGHT_DIR), 0.0);

    // Which livery, if any. Resources and scenery keep their own colours.
    let owned = in.accent.w > 0.5;
    let side = clamp(i32(in.accent.w + 0.5) - 1, 0, 2);
    let hull_paint = globals.livery[side * 2];
    let trim_paint = globals.livery[side * 2 + 1];
    let pattern = i32(trim_paint.w + 0.5);
    var gloss = select(0.10, hull_paint.w, owned);

    // Position across whichever way this face points, in model units.
    let an = abs(in.local_normal);
    var face = in.local_pos.xy;
    if (an.x > an.y && an.x > an.z) {
        face = in.local_pos.yz;
    } else if (an.y > an.z) {
        face = in.local_pos.xz;
    }
    // How many pixels a model unit covers decides how much detail survives.
    let px = max(local_width.x + local_width.y + local_width.z, 1e-5);
    let near = 1.0 - smoothstep(0.012, 0.045, px);

    // Paint is authored as it should look, so undo the display curve.
    let hull = pow(hull_paint.rgb, vec3<f32>(1.9));
    let trim = pow(trim_paint.rgb, vec3<f32>(1.9));
    let deep = pow(in.accent.rgb, vec3<f32>(1.45)) * 0.80;
    var team = select(in.color, deep, owned);
    var body = select(in.color * 0.86, hull, owned);
    var glow = vec3<f32>(0.0);
    if (owned) {
        let mark = livery_pattern(pattern, in.local_pos, face, near);
        switch pattern {
            case 1, 2: {
                body = mix(body, mix(hull * 0.42, deep, 0.55), mark);
                team = mix(team, deep * 0.52, mark);
            }
            case 3: {
                body = mix(body, mix(deep, hull, 0.25), mark * 0.80);
                team = mix(team, mix(deep, hull, 0.72), mark * 0.85);
            }
            case 4: { team = mix(team, trim, mark); }
            case 5: {
                glow = in.accent.rgb * mark * (0.55 + 0.20 * sin(globals.time.x * 2.0 + in.local_pos.x * 7.0));
                body = mix(body, deep, mark);
            }
            case 6: {
                team = mix(team, mix(vec3<f32>(0.03), trim, step(0.5, mark)), step(0.01, mark));
            }
            case 7: {
                body *= mix(0.62, 1.30, mark);
                team *= mix(0.60, 1.18, mark);
            }
            case 8: {
                body = mix(body * 0.80, mix(body, in.accent.rgb, 0.45) * 1.5, mark);
                team *= mix(0.86, 1.35, mark);
            }
            default: {}
        }
    }

    // Small parts use solid finishes, so the hull stripe does not repeat on
    // every tread, eye and barrel. Must match meshes::Material.
    var surface = body;
    var plated = 1.0;
    switch u32(in.material + 0.5) {
        case 0u: {
            surface = body * mix(vec3<f32>(1.0), skin * 1.25, select(1.0, 0.60, owned));
            if (owned) {
                surface = mix(surface, team * (0.55 + 0.55 * skin), accent_mask);
                glow += team * (0.05 + 0.20 * far) * accent_mask;
            }
        }
        case 1u: { surface = vec3<f32>(0.090, 0.104, 0.130); gloss = max(gloss, 0.45); plated = 0.7; glow *= 0.0; }
        case 2u: { surface = select(in.color, trim, owned); gloss = 1.0; plated = 0.0; }
        case 3u: {
            surface = mix(select(in.color, in.accent.rgb, owned), vec3<f32>(1.0), 0.30);
            glow = surface * 0.42;
            plated = 0.0;
        }
        case 4u: {
            surface = team;
            glow += team * (0.05 + 0.18 * far);
        }
        case 5u: { surface = select(vec3<f32>(0.86, 0.80, 0.67), mix(vec3<f32>(0.80, 0.74, 0.62), trim, 0.25), owned); plated = 0.0; glow *= 0.0; }
        case 6u: { surface = vec3<f32>(0.035, 0.060, 0.090); gloss = 1.4; plated = 0.0; glow *= 0.0; }
        case 8u: { surface = vec3<f32>(0.40, 0.37, 0.34); gloss = 0.05; plated = 0.0; }
        case 9u: { surface = vec3<f32>(0.36, 0.25, 0.16); gloss = 0.05; plated = 0.0; }
        case 10u: { surface = vec3<f32>(1.0, 0.84, 0.50); glow = surface * 0.45; plated = 0.0; }
        case 11u: { surface = vec3<f32>(1.0, 0.42, 0.10); glow = surface * 0.55; plated = 0.0; }
        default: {}
    }
    // Hides and crystals have no rivets.
    let seams = panel_seams(face) * near * plated
        * select(0.0, 1.0, owned && pattern != 7 && pattern != 8);
    surface *= 1.0 + seams;

    // A low warm sun against a cool sky. Shade is where the form is, so it is
    // kept coloured and well below the lit side rather than filled back in.
    let ao = mix(1.0, in.ao, select(0.55, 0.92, owned));
    let facing_sun = smoothstep(0.02, 0.92, ndl);
    let sky = mix(
        vec3<f32>(0.17, 0.16, 0.16),
        vec3<f32>(0.33, 0.39, 0.50),
        clamp(n.z * 0.5 + 0.5, 0.0, 1.0)
    );
    // Sunlight comes back up off the ground onto the lower walls.
    let bounce = vec3<f32>(0.20, 0.19, 0.11) * (1.0 - smoothstep(0.0, 0.45, in.local_height))
        * clamp(0.6 - n.z, 0.0, 1.0);
    let lighting = (sky + bounce) * ao * ao
        + vec3<f32>(1.28, 1.13, 0.90) * (facing_sun * 0.86 * mix(1.0, ao, 0.55))
        + vec3<f32>(0.50, 0.62, 0.84) * (back_ndl * 0.13 * ao);

    // Orthographic, so every pixel is seen from the same direction.
    let view_dir = vec3<f32>(0.0, -0.819, 0.574);
    let half_dir = normalize(LIGHT_DIR + view_dir);
    let nh = max(dot(n, half_dir), 0.0);
    let specular = (pow(nh, 14.0) * 0.16 + pow(nh, 60.0) * 0.55) * gloss * ao;
    // Polished armour mirrors a bright horizon over dark ground.
    let mirror = reflect(-view_dir, n);
    let horizon = smoothstep(-0.10, 0.12, mirror.z) * (1.0 - 0.65 * smoothstep(0.12, 0.85, mirror.z));
    let reflection = mix(surface, vec3<f32>(0.72, 0.80, 0.90), 0.45) * horizon * gloss * 0.20 * ao;
    let rim = pow(1.0 - clamp(dot(n, view_dir), 0.0, 1.0), 2.6);
    let edge = vec3<f32>(0.60, 0.74, 0.95) * rim * (0.05 + 0.24 * back_ndl) * ao;

    let base_light = mix(0.66, 1.0, smoothstep(0.0, 0.22, in.local_height));
    var lit = surface * lighting * base_light + reflection + edge
        + vec3<f32>(1.0, 0.92, 0.78) * specular + glow;
    lit = mix(lit, FOG_COLOR, fog_amount(in.world_pos) * 0.72);
    lit = apply_fog_of_war(lit, fow_vis);
    return vec4<f32>(lit, 1.0);
}

// Small models on software GL cover very few pixels per triangle. Shade the
// shared corners once and interpolate light across each visible face.
struct CompactMesh {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) lit: vec3<f32>,
    @location(1) world_xy: vec2<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) @interpolate(flat) accent: vec4<f32>,
};

@vertex
fn vs_compact(model: VertexInput, inst: InstanceInput) -> CompactMesh {
    let v = place(model, inst);
    let owned = v.accent.w > 0.5;
    let side = clamp(i32(v.accent.w + 0.5) - 1, 0, 2);
    let hull = globals.livery[side * 2].rgb;
    let trim = globals.livery[side * 2 + 1].rgb;
    let team = v.accent.rgb * 0.8;
    var surface = select(v.color * 0.86, hull * hull, owned);
    var glow = 0.0;
    switch u32(model.material + 0.5) {
        case 1u: { surface = vec3<f32>(0.090, 0.104, 0.130); }
        case 2u: { surface = select(v.color, trim * trim, owned); }
        case 3u: { surface = mix(select(v.color, v.accent.rgb, owned), vec3<f32>(1.0), 0.30); glow = 0.42; }
        case 4u: { surface = select(v.color, team, owned); glow = 0.12; }
        case 5u: { surface = vec3<f32>(0.86, 0.80, 0.67); }
        case 6u: { surface = vec3<f32>(0.035, 0.060, 0.090); }
        case 8u: { surface = vec3<f32>(0.40, 0.37, 0.34); }
        case 9u: { surface = vec3<f32>(0.36, 0.25, 0.16); }
        case 10u: { surface = vec3<f32>(1.0, 0.84, 0.50); glow = 0.45; }
        case 11u: { surface = vec3<f32>(1.0, 0.42, 0.10); glow = 0.55; }
        default: {}
    }
    let sun = smoothstep(0.02, 0.92, dot(v.normal, LIGHT_DIR));
    let sky = vec3<f32>(0.26, 0.30, 0.36) + 0.12 * v.normal.z;
    let light = (sky + vec3<f32>(1.10, 0.97, 0.78) * sun) * mix(0.30, 1.0, model.ao)
        * mix(0.66, 1.0, smoothstep(0.0, 0.22, model.position.z));
    var out: CompactMesh;
    out.clip_position = v.clip_position;
    out.lit = mix(surface * (light + glow), FOG_COLOR, fog_amount(v.world_pos) * 0.72);
    out.world_xy = v.world_pos.xy;
    out.uv = model.tex_coords;
    out.accent = vec4<f32>(team * light, select(0.0, 1.0, owned && model.material == 0.0));
    return out;
}

@fragment
fn fs_compact(in: CompactMesh) -> @location(0) vec4<f32> {
    let uv_dx = dpdx(in.uv);
    let uv_dy = dpdy(in.uv);
    var col = in.lit;
    if (in.accent.w > 0.0) {
        let texel = textureSampleGrad(skin_atlas, skin_sampler, in.uv, uv_dx, uv_dy);
        let paint = mix(in.lit * (0.4 + 0.75 * texel.rgb), in.accent.rgb, smoothstep(0.28, 0.64, texel.a));
        col = mix(in.lit, paint, in.accent.w);
    }
    return vec4<f32>(apply_fog_of_war(col, fog_of_war_sample(in.world_xy)), 1.0);
}
