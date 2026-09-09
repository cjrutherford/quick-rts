struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tex_coords: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) normal: vec3<f32>,
};

struct Globals {
    view_proj: mat4x4<f32>,
};

struct UnitData {
    pos: vec3<f32>,
    scale: f32,
    color: vec3<f32>,
    render_type: f32,
};

@group(0) @binding(0)
var<uniform> globals: Globals;

@group(1) @binding(0)
var<uniform> unit: UnitData;

@vertex
fn vs_main(model: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    
    let world_pos = vec3<f32>(
        model.position.x * unit.scale + unit.pos.x,
        model.position.y * unit.scale + unit.pos.y,
        model.position.z * unit.scale + unit.pos.z
    );

    out.clip_position = globals.view_proj * vec4<f32>(world_pos.x, world_pos.y, world_pos.z * 0.1, 1.0);
    out.color = unit.color;
    out.normal = model.normal;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    // Simple directional lighting
    let light_dir = normalize(vec3<f32>(-0.5, 0.5, 1.0));
    let diff = max(dot(normalize(in.normal), light_dir), 0.5);
    return vec4<f32>(in.color * diff, 1.0);
}
