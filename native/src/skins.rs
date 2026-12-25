//! The unit skin atlas.
//!
//! One texture, one sampler, one bind group for the whole battlefield. Every
//! unit kind owns a rectangular cell in it, and each mesh's UVs address that
//! cell -- so switching meshes never switches bind groups, which is what makes a
//! single instanced draw per mesh possible.
//!
//! The atlas is generated in code rather than loaded from a PNG so the build has
//! no binary art dependency and CI needs no asset pipeline. An authored atlas can
//! replace it later without touching the shader or the pipeline: the contract is
//! only that cell (row, col) of a `cols x rows` grid belongs to a given mesh.
//!
//! Sampled with nearest-neighbour magnification on purpose. A unit is ~30 px tall
//! at the framing zoom and ~13 px at whole-map zoom; interpolating a pixel-art
//! skin between those makes it shimmer on every camera move. Mips handle the
//! minification case instead -- see [crate::renderer] for how they are built.

/// Cells across and down. `MeshKind::all()` must not exceed `COLS * ROWS`.
///
/// 8x8 = 64 cells at 256px each gives a power-of-two 2048x2048 mip-mapped atlas
/// with crisp high-resolution material textures for every faction, unit,
/// building, and environmental prop.
pub const COLS: u32 = 8;
pub const ROWS: u32 = 8;

/// Keep panel and insignia proportions in design coordinates. Grain,
/// chamfers and engraved edges are sampled at the full texture resolution.
const DESIGN_PX: u32 = 128;
pub const CELL_PX: u32 = DESIGN_PX * 2;

/// Texture edge length in texels.
pub const ATLAS_PX: u32 = COLS * CELL_PX;

/// rgba8, so `row * width * 4 + col * 4` is the offset of a cell's first texel.
const CHANNELS: usize = 4;

/// UV rect for a mesh's cell, as `(u0, v0, du, dv)`.
///
/// WGPU's `write_texture` places row 0 at `v = 0.0` (top-left origin), which
/// matches [build]'s row-major layout directly. Flipping `v0` maps bottom-row
/// meshes onto the blank quad cell and turns them black.
pub fn cell_uv(index: usize) -> (f32, f32, f32, f32) {
    let col = (index as u32) % COLS;
    let row = (index as u32) / COLS;
    let du = 1.0 / COLS as f32;
    let dv = 1.0 / ROWS as f32;
    (col as f32 * du, row as f32 * dv, du, dv)
}

/// The atlas as rgba8 texels, row-major from the top-left.
///
/// Procedural, and deliberately opinionated: a skin has to survive being tinted
/// by team colour and lit by a single directional term, so the important content
/// is *value* structure -- a lit top, shaded sides, dark recesses -- not hue. Hue
/// comes from the instance colour, which is what keeps one skin readable for
/// both factions.
pub fn build() -> Vec<u8> {
    let mut px = vec![0u8; (ATLAS_PX * ATLAS_PX) as usize * CHANNELS];

    for kind in 0..(COLS * ROWS) as usize {
        let skin = Skin::for_index(kind);
        let col = (kind as u32) % COLS;
        let row = (kind as u32) / COLS;
        let ox = col * CELL_PX;
        let oy = row * CELL_PX;
        for y in 0..CELL_PX {
            for x in 0..CELL_PX {
                let (r, g, b, a) = skin.shade(x, y);
                let o = ((oy + y) * ATLAS_PX + (ox + x)) as usize * CHANNELS;
                px[o] = r;
                px[o + 1] = g;
                px[o + 2] = b;
                px[o + 3] = a;
            }
        }
    }
    px
}

/// Uploads the atlas as an rgba8 texture with a full mip chain.
///
/// A mip chain has to be rendered on the GPU, not in Rust: each level halves in
/// each axis, and generating them by averaging texels on the CPU would mean
/// hand-rolling box filters and getting the row stride subtly wrong. The blit
/// shader below does it correctly and cheaply.
pub fn upload_atlas(device: &wgpu::Device, queue: &wgpu::Queue, size: u32) -> wgpu::TextureView {
    let mip_count = size.ilog2() + 1;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Unit Skin Atlas"),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        mip_level_count: mip_count,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });

    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &build(),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size * CHANNELS as u32),
            rows_per_image: Some(size),
        },
        wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
    );

    generate_mips(device, queue, &texture, size, mip_count);
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// Builds every mip level below 0 by successive downsampling.
///
/// One pipeline, one bind group per level, all levels encoded up front and
/// submitted in one encoder. Doing them as separate submits would stall the
/// queue on the render pass between each, which is why this builds the encoder
/// outside the loop.
fn generate_mips(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    _size: u32,
    mip_count: u32,
) {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Mip Blit"),
        source: wgpu::ShaderSource::Wgsl(
            r#"
@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VsOut {
    // A single oversized triangle covering the target, with top-left UV origin
    // matching WGPU's texture space.
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    var out: VsOut;
    out.pos = vec4(x, y, 0.0, 1.0);
    out.uv = vec2(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return out;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    // Linear sampler averages the 2x2 source block cleanly into each mip texel.
    return textureSample(src, samp, in.uv);
}
"#
            .into(),
        ),
    });

    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Mip Blit Layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });

    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Mip Blit"),
        layout: Some(
            &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Mip Blit Layout"),
                bind_group_layouts: &[&bgl],
                push_constant_ranges: &[],
            }),
        ),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs"),
            targets: &[Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    });

    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("Mip Blit Sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("Mip Chain"),
    });

    for level in 1..mip_count {
        let src_view = texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("Mip Source"),
            base_mip_level: level - 1,
            mip_level_count: Some(1),
            ..Default::default()
        });
        let dst_view = texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("Mip Target"),
            base_mip_level: level,
            mip_level_count: Some(1),
            ..Default::default()
        });
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Mip Blit Bind Group"),
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&src_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Mip Blit"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &dst_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.draw(0..3, 0..1);
    }

    queue.submit(std::iter::once(encoder.finish()));
}

/// Surface treatment for one atlas cell.
///
/// Every style is neutral grey (`r == g == b`), because the shader multiplies it by
/// a faction colour, and every style is *calm*. A model is at most a hundred
/// pixels across in play: panel lines, rivets and vents at that size are not
/// detail, they are noise that hides the silhouette. Shape comes from the model
/// and the lighting; a skin only stops a face looking like plastic.
#[derive(Clone, Copy, PartialEq)]
enum MaterialStyle {
    /// Painted metal: a soft bevel and one panel seam.
    Plate,
    /// Overlapping soft plates.
    Chitin,
    /// Two-value facets with a bright edge.
    Crystal,
    Rock,
    Foliage,
}

/// Per-kind shading rules for one atlas cell.
struct Skin {
    base: f32,
    style: MaterialStyle,
    /// Carries a stripe of team colour. Scenery and ore do not.
    accent: bool,
    blank: bool,
}

impl Skin {
    /// Per-kind parameters, in `MeshKind::all()` order (quad excluded -- the quad
    /// is terrain, rings and dots, none of which are skinned).
    fn for_index(index: usize) -> Self {
        use crate::meshes::MeshKind::*;
        use MaterialStyle::*;
        let kinds = crate::meshes::MeshKind::all();
        let (base, style, accent) = match kinds.get(index) {
            None | Some(Quad) => {
                return Skin {
                    base: 0.0,
                    style: Plate,
                    accent: false,
                    blank: true,
                };
            }
            Some(ResourceNode | Boulder) => (200.0, Rock, false),
            Some(PineTree | LeafTree | Shrub) => (205.0, Foliage, false),
            Some(Swarm | Mite | Broodling | SwarmRavager | SwarmHive) => (200.0, Chitin, true),
            Some(AetherRift | ObsidianConstruct | ObsidianMonolith | ObsidianColossus | Warden) => {
                (205.0, Crystal, true)
            }
            Some(_) => (214.0, Plate, true),
        };
        Skin {
            base,
            style,
            accent,
            blank: false,
        }
    }

    /// Texel colour at a cell-local coordinate.
    fn shade(&self, x: u32, y: u32) -> (u8, u8, u8, u8) {
        if self.blank {
            return (0, 0, 0, 0);
        }
        let fx = (x as f32 + 0.5) / CELL_PX as f32;
        let fy = (y as f32 + 0.5) / CELL_PX as f32;
        let edge = fx.min(1.0 - fx).min(fy.min(1.0 - fy));

        let hash = ((x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263))
            .wrapping_mul(1_274_126_177))
            >> 24;
        let grain = hash as f32 / 255.0 - 0.5;

        // Lighter at the top of a face, darker at its foot.
        let mut v = self.base + 14.0 - 34.0 * smoothstep(0.35, 1.0, fy);
        match self.style {
            MaterialStyle::Plate => {
                v += 26.0 * smoothstep(0.085, 0.055, edge);
                v -= 78.0 * smoothstep(0.045, 0.020, edge);
                v -= 40.0 * smoothstep(0.012, 0.004, (fy - 0.70).abs());
                v += grain * 6.0;
            }
            MaterialStyle::Chitin => {
                let arch = (fx - 0.5) * (fx - 0.5) * 0.55;
                let plate = ((fy + arch) * 3.0).fract();
                v += 24.0 * smoothstep(0.45, 0.10, plate);
                v -= 52.0 * smoothstep(0.84, 1.0, plate);
                v += grain * 8.0;
            }
            MaterialStyle::Crystal => {
                v += if fx + fy * 0.35 < 0.68 { 18.0 } else { -26.0 };
                v += 30.0 * smoothstep(0.060, 0.020, edge);
                v += grain * 4.0;
            }
            MaterialStyle::Rock => {
                let warp = (fx * 9.0).sin() * 0.035;
                let strata = ((fy + warp) * 4.0).fract();
                v -= 26.0 * smoothstep(0.80, 1.0, strata);
                v += grain * 22.0;
            }
            MaterialStyle::Foliage => {
                let leaf = (fx * 37.0 + (fy * 23.0).sin() * 1.7).sin()
                    * (fy * 31.0 + (fx * 19.0).sin() * 1.9).sin();
                v += leaf * 11.0 + grain * 16.0;
            }
        }
        let l = v.clamp(0.0, 255.0) as u8;
        (l, l, l, self.accent_alpha(x, y))
    }

    /// Team-accent mask, stored in the atlas alpha channel: 255 where the shader
    /// should paint the team colour, 0 for body material. One stripe, wide enough
    /// to survive mip filtering. Most of a unit's team colour is on its `Livery`
    /// parts, not here.
    fn accent_alpha(&self, _x: u32, y: u32) -> u8 {
        let fy = (y as f32 + 0.5) / CELL_PX as f32;
        if self.accent && (0.40..0.56).contains(&fy) {
            255
        } else {
            0
        }
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atlas_is_the_declared_size() {
        assert_eq!(ATLAS_PX, COLS * CELL_PX);
        assert_eq!(build().len(), (ATLAS_PX * ATLAS_PX * 4) as usize);
    }

    #[test]
    fn every_mesh_kind_has_a_cell() {
        // The quad is skinned never, so it takes cell 0 and must stay blank; the
        // remaining fifteen kinds need fifteen distinct cells.
        let kinds = crate::meshes::MeshKind::all().len();
        assert!(
            kinds <= (COLS * ROWS) as usize,
            "{} mesh kinds do not fit a {COLS}x{ROWS} atlas",
            kinds
        );
    }

    #[test]
    fn the_quad_cell_is_blank() {
        let (u0, v0, du, dv) = cell_uv(0);
        let px = build();
        let x = ((u0 + du * 0.5) * ATLAS_PX as f32) as u32;
        let y = ((v0 + dv * 0.5) * ATLAS_PX as f32) as u32;
        let o = ((y * ATLAS_PX + x) * 4) as usize;
        assert_eq!(px[o + 3], 0, "the quad cell must be transparent");
    }

    #[test]
    fn every_skinned_mesh_cell_uv_samples_opaque_texels_in_wgpu_space() {
        let px = build();
        for kind in 1..crate::meshes::MeshKind::all().len() {
            let (u0, v0, du, dv) = cell_uv(kind);
            let x = ((u0 + du * 0.5) * ATLAS_PX as f32) as u32;
            let y = ((v0 + dv * 0.5) * ATLAS_PX as f32) as u32;
            let o = ((y * ATLAS_PX + x) * 4) as usize;
            assert!(
                px[o] > 40,
                "cell {kind} UV sampled dark/blank pixel {}",
                px[o]
            );
        }
    }

    #[test]
    fn cells_tile_the_grid_without_overlap() {
        // Neighbouring cells must share an edge exactly, and wrap from the end
        // of one row back to the start of the next. A rect that overlapped its
        // neighbour would bleed one skin into the next under filtering.
        for kind in 0..(COLS * ROWS) as usize - 1 {
            let (u0, v0, du, dv) = cell_uv(kind);
            let (nu0, nv0, ndu, _) = cell_uv(kind + 1);
            if kind % COLS as usize == COLS as usize - 1 {
                // End of a row: the next cell is the first of the row below, so
                // u resets to the left edge and v steps down by exactly one cell.
                assert_eq!(nu0, 0.0, "row wrap should reset u for cell {kind}");
                assert!(
                    (nv0 - (v0 + dv)).abs() < 1e-6,
                    "row wrap left a gap in v at cell {kind}"
                );
            } else {
                assert!(
                    (nu0 - (u0 + du)).abs() < 1e-6,
                    "cell {kind} leaves a gap before cell {} in u",
                    kind + 1
                );
                assert_eq!(nv0, v0, "cells in a row must share v");
                assert_eq!(ndu, du, "cells must be the same size");
            }
        }
    }

    #[test]
    fn cells_stay_in_range() {
        for kind in 0..(COLS * ROWS) as usize {
            let (u0, v0, du, dv) = cell_uv(kind);
            assert!(
                u0 >= 0.0 && u0 + du <= 1.0 + 1e-6,
                "cell {kind} u out of range"
            );
            assert!(
                v0 >= 0.0 && v0 + dv <= 1.0 + 1e-6,
                "cell {kind} v out of range"
            );
        }
    }

    #[test]
    fn skins_have_value_structure_not_flat_fill() {
        // A skin that is one flat value carries no shape information, so a unit
        // reads as a coloured rectangle. This is the property that makes a unit
        // legible, so it is worth asserting.
        for kind in 1..8 {
            let skin = Skin::for_index(kind);
            let mut min = 255u8;
            let mut max = 0u8;
            for y in 0..CELL_PX {
                for x in 0..CELL_PX {
                    let (r, _, _, _) = skin.shade(x, y);
                    min = min.min(r);
                    max = max.max(r);
                }
            }
            assert!(
                max.saturating_sub(min) >= 40,
                "skin {kind} is nearly flat: min {min} max {max}"
            );
        }
    }

    #[test]
    fn skins_are_neutral_so_faction_tint_lands() {
        // Luminance stays neutral grey so team/faction colour is the only hue;
        // alpha is the accent mask, so it must be strictly binary (0 or 255).
        for kind in 1..crate::meshes::MeshKind::all().len() {
            let skin = Skin::for_index(kind);
            for y in (0..CELL_PX).step_by(7) {
                for x in (0..CELL_PX).step_by(5) {
                    let (r, g, b, a) = skin.shade(x, y);
                    assert_eq!(r, g, "skin {kind} is not neutral in red");
                    assert_eq!(g, b, "skin {kind} is not neutral in green");
                    assert!(a == 0 || a == 255, "skin {kind} mask must be binary");
                }
            }
        }
    }

    fn accent_fraction(kind: usize) -> f32 {
        let skin = Skin::for_index(kind);
        let mut n = 0u32;
        for y in 0..CELL_PX {
            for x in 0..CELL_PX {
                if skin.shade(x, y).3 > 127 {
                    n += 1;
                }
            }
        }
        n as f32 / (CELL_PX * CELL_PX) as f32
    }

    #[test]
    fn unit_and_structure_skins_have_a_minority_accent_region() {
        // Scenery and ore are not team-coloured.
        for kind in 1..crate::meshes::MeshKind::all().len() {
            let f = accent_fraction(kind);
            if !Skin::for_index(kind).accent {
                assert_eq!(f, 0.0, "skin {kind} must have no accent region");
            } else {
                assert!(
                    (0.08..=0.40).contains(&f),
                    "skin {kind} accent covers {:.1}% of the cell",
                    f * 100.0
                );
            }
        }
    }
}
