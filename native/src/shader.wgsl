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
        let diffuse = max(dot(n, LIGHT_DIR), 0.45);

        // A cheap specular lobe, and a rim term. Between them they stop a unit
        // from looking like a flat-coloured cone: the silhouette catches light and
        // the surface has somewhere for a highlight to go.
        let view_dir = normalize(globals.camera.xyz - in.world_pos);
        let half_dir = normalize(LIGHT_DIR + view_dir);
        let specular = pow(max(dot(n, half_dir), 0.0), 20.0) * 0.34;
        // The rim term is what stops a unit disappearing into the ground. It was
        // 0.22 with a cubic falloff, which on a unit a dozen pixels across is
        // barely a pixel of highlight along one edge -- and a unit you cannot see
        // is a unit you cannot select or order.
        let rim = pow(1.0 - max(dot(n, view_dir), 0.0), 2.0) * 0.42;

        var surface = in.color;

        // Ground-like meshes get the same world-space texture as the terrain
        // grid.
        //
        // The battlefield is not all terrain quads. Large sand and shallows are
        // drawn as flat decorative plates with smooth outlines, and those were
        // falling through to a plain lambert term -- one flat colour each, which
        // is why the map read as big untextured shapes over a textured grid. The
        // test is the surface normal, so it keys on "this is ground" rather than
        // on a list of mesh names that would need editing every time art changes.
        let flatness = clamp(n.z, 0.0, 1.0);
        if (flatness > 0.72) {
            let groundness = smoothstep(0.72, 0.94, flatness);
            let detail = ground_detail(in.world_pos.xy);
            let tint = ground_tint(in.world_pos.xy);
            surface *= mix(1.0, 0.80 + detail * 0.40, groundness);
            surface *= mix(
                vec3<f32>(1.0),
                mix(vec3<f32>(1.07, 0.99, 0.89), vec3<f32>(0.91, 1.00, 1.08), tint),
                groundness
            );
            // Exposed rock on the steep parts of a sloped plate.
            let slope = 1.0 - flatness;
            surface = mix(surface, rock_colour(surface, slope, detail), groundness);
        }

        var lit = surface * diffuse + vec3<f32>(specular) + surface * rim;
        lit = mix(lit, FOG_COLOR, fog_amount(in.world_pos) * 0.75);
        return vec4<f32>(lit, 1.0);
    }

    return vec4<f32>(in.color, 1.0);
}