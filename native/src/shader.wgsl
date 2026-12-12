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
};

// Layout must match `InstanceData` in renderer.rs (64 bytes, stride 64).
struct InstanceInput {
    @location(3) pos_scale: vec4<f32>,
    @location(4) color_type: vec4<f32>,
    @location(5) normal_walk: vec4<f32>,
    // Team accent: `xyz` colour, `w` = 1 when the skin's accent mask applies.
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
    @location(7) @interpolate(flat) accent: vec4<f32>,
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

const LIGHT_DIR: vec3<f32> = vec3<f32>(-0.4099, 0.5009, 0.7627);
const BACK_LIGHT_DIR: vec3<f32> = vec3<f32>(0.5944, -0.5944, 0.5416);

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

@vertex
fn vs_main(model: VertexInput, inst: InstanceInput) -> VertexOutput {
    let inst_pos = inst.pos_scale.xyz;
    let inst_scale = inst.pos_scale.w;
    let inst_color = inst.color_type.xyz;
    let inst_render_type = inst.color_type.w;
    let inst_normal = inst.normal_walk.xyz;
    let inst_walkable = inst.normal_walk.w;
    var out: VertexOutput;

    var world_pos: vec3<f32>;
    var world_normal: vec3<f32> = model.normal;
    if (inst_render_type == RT_TRACER) {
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
        let rx = model.position.x * cf - model.position.y * sf;
        let ry = model.position.x * sf + model.position.y * cf;
        world_pos = vec3<f32>(
            rx * inst_scale + inst_pos.x,
            ry * inst_scale + inst_pos.y,
            model.position.z * inst_scale + inst_pos.z
        );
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
    out.local_xy = model.position.xy;
    out.uv = model.tex_coords;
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
};

struct TerrainVertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) world_pos: vec3<f32>,
    @location(3) is_water: f32,
};

@vertex
fn vs_terrain(v: TerrainVertexInput) -> TerrainVertexOutput {
    var out: TerrainVertexOutput;
    out.clip_position = globals.view_proj * vec4<f32>(v.position, 1.0);
    out.color = v.color;
    out.normal = v.normal;
    out.world_pos = v.position;
    out.is_water = v.is_water;
    return out;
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
    let detail = ground_detail(wp);
    let tint = ground_tint(wp);
    let tufts = value_noise(wp * 38.0) * 0.55 + value_noise(wp * 82.0) * 0.45;
    let fine_grit = value_noise(wp * 155.0);

    // Finite-difference micro-normal perturbation for tactile sunlit soil & stone.
    let eps = 0.0045;
    let h0 = value_noise(wp * 46.0) * 0.7 + value_noise(wp * 96.0) * 0.3;
    let hx = value_noise((wp + vec2<f32>(eps, 0.0)) * 46.0) * 0.7
           + value_noise((wp + vec2<f32>(eps, 0.0)) * 96.0) * 0.3;
    let hy = value_noise((wp + vec2<f32>(0.0, eps)) * 46.0) * 0.7
           + value_noise((wp + vec2<f32>(0.0, eps)) * 96.0) * 0.3;
    let land_n = normalize(n + vec3<f32>((h0 - hx) * 0.52, (h0 - hy) * 0.52, 0.0));

    let land_ndl = max(dot(land_n, LIGHT_DIR), 0.0);
    let land_back = max(dot(land_n, BACK_LIGHT_DIR), 0.0);
    let hemi = mix(
        vec3<f32>(0.18, 0.22, 0.30),
        vec3<f32>(0.34, 0.40, 0.48),
        clamp(land_n.z * 0.5 + 0.5, 0.0, 1.0)
    );
    let land_light = hemi
        + vec3<f32>(1.08, 1.02, 0.90) * (land_ndl * 0.78)
        + vec3<f32>(0.52, 0.64, 0.78) * (land_back * 0.14);

    // Subtle elevation-based valley darkening so ridges pop cleanly from lowlands.
    let elev_ao = clamp(0.84 + in.world_pos.z * 0.65, 0.80, 1.12);

    var land = in.color;
    land *= (0.74 + detail * 0.36 + (tufts - 0.5) * 0.28 + (fine_grit - 0.5) * 0.12) * elev_ao;
    land *= mix(
        vec3<f32>(1.08, 0.99, 0.86),
        vec3<f32>(0.88, 1.01, 1.08),
        tint
    );

    // Stratified cliff faces & fracture seams on steep slopes, harmonised with
    // each biome's regional geology (red sandstone, dark basalt, glacial slate).
    let slope = clamp(1.0 - max(n.z, 0.0), 0.0, 1.0);
    let strata = 0.5 + 0.5 * sin(in.world_pos.z * 115.0 + detail * 5.5 + tufts * 2.4);
    let crack = smoothstep(
        0.16,
        0.56,
        value_noise(vec2<f32>(wp.x * 46.0 + wp.y * 28.0, in.world_pos.z * 60.0))
    );
    let cliff_tint = mix(in.color * 0.80, vec3<f32>(0.36, 0.34, 0.33), 0.38);
    let cliff_col = cliff_tint * (0.72 + strata * 0.32) * (0.76 + crack * 0.30);
    land = mix(land, cliff_col, smoothstep(0.16, 0.54, slope));

    // Damp shoreline sand / scorched caldera rim right along the waterline.
    let wet_shore = smoothstep(0.02, 0.34, in.is_water) * (1.0 - smoothstep(0.36, 0.50, in.is_water));
    land = mix(land, land * vec3<f32>(0.68, 0.66, 0.60), wet_shore * 0.70);

    // Alpine peak highlight — bright snow on cool/temperate peaks, warm sunlit
    // rim on arid/volcanic peaks so desert mesas don't turn winter-white.
    let warm_biome = smoothstep(0.08, 0.25, in.color.r - in.color.b);
    let peak_tint = mix(vec3<f32>(0.90, 0.94, 0.98), in.color * 1.32, warm_biome);
    let snow_cap = smoothstep(0.18, 0.24, in.world_pos.z) * smoothstep(0.55, 0.85, land_n.z);
    land = mix(land, peak_tint * (0.93 + tufts * 0.12), snow_cap * 0.68);
    land *= land_light;

    // -----------------------------------------------------------------------
    // Flat theme-aware liquid surface: alpine turquoise->sapphire, emerald bog,
    // glacial ice-cyan, arcane amethyst, or glowing molten volcanic lava!
    // -----------------------------------------------------------------------
    let depth = smoothstep(0.36, 0.86, in.is_water);
    let is_lava = smoothstep(0.18, 0.32, in.color.r - in.color.b);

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

    let water_mix = smoothstep(0.33, 0.43, in.is_water);
    var final_col = mix(land, water, water_mix);
    final_col = mix(final_col, FOG_COLOR, fog_amount(in.world_pos));
    final_col = apply_fog_of_war(final_col, fow_vis);
    return vec4<f32>(final_col, 1.0);
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    // Sample textures in uniform control flow at the top of the fragment shader
    // so WebGPU validation stays satisfied across every render_type branch.
    let skin_texel = textureSampleBias(skin_atlas, skin_sampler, in.uv, -0.45);
    let skin = skin_texel.rgb;
    // Alpha channel = team accent mask (0 body material, 1 accent trim).
    // Distance boost: view_extent.x is the visible half-extent (1.0 = whole map,
    // ~0.1 = close-up). Zoomed out, grow the mask (lower threshold) and brighten
    // the accent so a ~13px unit still reads its team.
    let far = smoothstep(0.12, 0.7, globals.view_extent.x);
    let accent_mask = smoothstep(0.32 - 0.12 * far, 0.68 - 0.12 * far, skin_texel.a);
    let fow_vis = fog_of_war_sample(in.world_pos.xy);

    // Selection ring: an annulus, so the selected unit stays visible inside it.
    // Quad vertices span `[-0.5, 0.5]`, so `* 2.0` maps the circle to `[0, 1]`.
    if (in.render_type == RT_RING) {
        let r = length(in.local_xy) * 2.0;
        if (r > 1.0 || r < 0.72) {
            discard;
        }
        return vec4<f32>(in.color, 1.0);
    }

    // Waypoint marker: a filled disc rather than a square.
    if (in.render_type == RT_DOT) {
        if (length(in.local_xy) * 2.0 > 1.0) {
            discard;
        }
        return vec4<f32>(in.color, 1.0);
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
    if (in.render_type == RT_SHADOW) {
        let r = length(in.local_xy);
        if (r > 1.0) {
            discard;
        }
        let alpha = exp(-r * r * 3.0) * (1.0 - smoothstep(0.65, 1.0, r)) * 0.44;
        if (alpha < 0.02) {
            discard;
        }
        return vec4<f32>(0.03, 0.04, 0.07, alpha);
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

    if (in.render_type == RT_MESH) {
        let n = normalize(in.normal);
        let ndl = max(dot(n, LIGHT_DIR), 0.0);
        let back_ndl = max(dot(n, BACK_LIGHT_DIR), 0.0);

        // 3-point studio lighting: warm sun key + neutral-cool hemisphere + crisp back fill.
        // Keep the fill near-neutral so authored faction hues (emerald, crimson,
        // obsidian) stay faithful without drifting toward blue.
        let hemi = mix(
            vec3<f32>(0.26, 0.28, 0.30),
            vec3<f32>(0.44, 0.46, 0.48),
            clamp(n.z * 0.5 + 0.5, 0.0, 1.0)
        );
        let lighting = hemi
            + vec3<f32>(1.06, 1.02, 0.94) * (ndl * 0.70)
            + vec3<f32>(0.74, 0.76, 0.80) * (back_ndl * 0.16);

        let view_dir = normalize(globals.camera.xyz - in.world_pos + vec3<f32>(0.0, -0.45, 0.85));
        let half_dir = normalize(LIGHT_DIR + view_dir);
        let specular = pow(max(dot(n, half_dir), 0.0), 28.0) * 0.36;
        let rim = pow(1.0 - max(dot(n, view_dir), 0.0), 2.2) * 0.36;

        // Modulate faction albedo by the 256x256 neutral-grey material skin atlas so
        // armor seams, chitin scales, crystal facets, pine boughs, and rock cracks stay sharp.
        //
        // Body is a desaturated, slightly darkened version of the faction tone;
        // the accent mask repaints trim/banners/cores in the team colour. Instances
        // with accent.w == 0 (resources, props) keep the plain single-tint look.
        var surface = in.color * skin;
        var glow = vec3<f32>(0.0);
        if (in.accent.w > 0.5) {
            let lum = dot(in.color, vec3<f32>(0.299, 0.587, 0.114));
            let body = mix(vec3<f32>(lum), in.color, 0.48) * 1.14 * skin;
            let trim = in.accent.xyz * (0.30 + skin * 1.05) * (1.0 + 0.20 * far);
            surface = mix(body, trim, accent_mask);
            // Slight self-illumination so the team colour reads at whole-map zoom.
            glow = in.accent.xyz * (0.14 + 0.26 * far) * accent_mask;
        }

        var lit = surface * lighting + vec3<f32>(0.98, 0.97, 0.94) * specular + surface * rim + glow;
        lit = mix(lit, FOG_COLOR, fog_amount(in.world_pos) * 0.72);
        lit = apply_fog_of_war(lit, fow_vis);
        return vec4<f32>(lit, 1.0);
    }

    return vec4<f32>(in.color, 1.0);
}