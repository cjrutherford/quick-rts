// Quick-RTS forward renderer.
//
// Primitives are drawn instanced: one storage buffer holds every per-draw
// transform for the frame, and the vertex shader indexes it by
// `instance_index`. Per-draw uniform buffer rewrites are not used, because
// queue writes are ordered ahead of command-buffer submission and would make
// every draw observe only the final value.

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tex_coords: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) local_xy: vec2<f32>,
    @location(3) @interpolate(flat) render_type: f32,
    // World position, needed for distance fog and the water surface ripple.
    // Interpolated rather than recomputed from the instance buffer, because a
    // quad's corners are what carry it across the cell.
    @location(4) world_pos: vec3<f32>,
    // 1.0 on a water cell. Carried through so the fragment stage can animate
    // the surface without knowing anything about terrain.
    @location(5) @interpolate(flat) is_water: f32,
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

// Layout must match `InstanceData` in renderer.rs (64 bytes).
struct InstanceData {
    pos: vec3<f32>,
    scale: f32,
    color: vec3<f32>,
    render_type: f32,
    normal: vec3<f32>,
    walkable: f32,
    _pad: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;

@group(1) @binding(0) var<storage, read> instances: array<InstanceData>;

const RT_MESH: f32 = 0.0;
const RT_RING: f32 = 1.0;
const RT_DOT: f32 = 2.0;
const RT_TERRAIN: f32 = 3.0;

const LIGHT_DIR: vec3<f32> = vec3<f32>(-0.4099, 0.5009, 0.7627);

// Distant terrain fades toward this, matching the editor's background so the
// map edge dissolves into the app rather than stopping at a hard line.
const FOG_COLOR: vec3<f32> = vec3<f32>(0.055, 0.062, 0.086);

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

/// Ground mottling in [0, 1].
fn ground_detail(world: vec2<f32>) -> f32 {
    // Frequencies chosen against the 2x2 world extent of the map: at 6.0 the
    // noise had barely one cell across the whole battlefield and read as large
    // blotches rather than as ground.
    let coarse = value_noise(world * 16.0);
    let fine = value_noise(world * 52.0);
    return clamp(coarse * 0.6 + fine * 0.4, 0.0, 1.0);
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
fn vs_main(model: VertexInput, @builtin(instance_index) index: u32) -> VertexOutput {
    let inst = instances[index];
    var out: VertexOutput;

    let world_pos = vec3<f32>(
        model.position.x * inst.scale + inst.pos.x,
        model.position.y * inst.scale + inst.pos.y,
        model.position.z * inst.scale + inst.pos.z
    );

    out.clip_position = globals.view_proj * vec4<f32>(world_pos, 1.0);
    out.local_xy = model.position.xy;
    out.render_type = inst.render_type;
    out.normal = model.normal;
    out.world_pos = world_pos;
    out.is_water = inst.walkable;

    if (inst.render_type == RT_TERRAIN) {
        // The floor is low on purpose. It was 0.55, which compressed the entire
        // lighting range into the top half and made a snow-capped mountain render
        // as a flat grey blob -- the shading contrast *is* the height cue, and
        // clamping it away costs more legibility than it buys. Still far from
        // black, so a slope facing away does not vanish.
        let diffuse = clamp(dot(normalize(inst.normal), LIGHT_DIR), 0.38, 1.0);
        out.color = inst.color * diffuse;
    } else {
        out.color = inst.color;
    }

    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    // Selection ring: an annulus, so the selected unit stays visible inside it.
    if (in.render_type == RT_RING) {
        let r = length(in.local_xy);
        if (r > 1.0 || r < 0.62) {
            discard;
        }
        return vec4<f32>(in.color, 1.0);
    }

    // Waypoint marker: a filled disc rather than a square.
    if (in.render_type == RT_DOT) {
        if (length(in.local_xy) > 1.0) {
            discard;
        }
        return vec4<f32>(in.color, 1.0);
    }

    if (in.render_type == RT_TERRAIN) {
        var base = in.color;

        // Mottling first, so the water shimmer and the fog operate on the
        // textured surface rather than on a flat wash.
        if (in.is_water < 0.5) {
            let detail = ground_detail(in.world_pos.xy);
            // +/- 12%, enough to break the blocks without looking like noise.
            base *= 0.90 + detail * 0.20;
            // Steep ground gets coarser texture, since scree and exposed stone do
            // not settle the way soil does.
            let steep = 1.0 - clamp(dot(normalize(in.normal), vec3<f32>(0.0, 0.0, 1.0)), 0.0, 1.0);
            if steep > 0.15 {
                base *= 1.0 - steep * 0.10 * detail;
            }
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
        }

        // Distance fog. Ground far from the camera desaturates toward the sky
        // colour, which gives the map depth instead of reading as a flat sheet
        // of colour with no indication of scale.
        base = mix(base, FOG_COLOR, fog_amount(in.world_pos));

        return vec4<f32>(base, 1.0);
    }

    if (in.render_type == RT_MESH) {
        let n = normalize(in.normal);
        let diffuse = max(dot(n, LIGHT_DIR), 0.45);

        // A cheap specular lobe, and a rim term. Between them they stop a unit
        // from looking like a flat-coloured cone: the silhouette catches light and
        // the surface has somewhere for a highlight to go.
        let view_dir = normalize(globals.camera.xyz - in.world_pos);
        let half_dir = normalize(LIGHT_DIR + view_dir);
        let specular = pow(max(dot(n, half_dir), 0.0), 24.0) * 0.28;
        let rim = pow(1.0 - max(dot(n, view_dir), 0.0), 3.0) * 0.22;

        var lit = in.color * diffuse + vec3<f32>(specular) + in.color * rim;
        lit = mix(lit, FOG_COLOR, fog_amount(in.world_pos) * 0.75);
        return vec4<f32>(lit, 1.0);
    }

    return vec4<f32>(in.color, 1.0);
}