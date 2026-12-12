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

/// Visual surface material style for procedural atlas generation.
///
/// All styles emit neutral grayscale texels (`r == g == b`) so faction colors
/// tint cleanly without muddying hue, while giving Vanguard armor, Swarm chitin,
/// Obsidian crystals, industrial structures, and mineral deposits unmistakable
/// tactile texture.
#[derive(Clone, Copy)]
enum MaterialStyle {
    ArmorPlate,
    Industrial,
    Chitin,
    Crystal,
    MineralRock,
    Foliage,
}

/// Per-kind shading rules for one atlas cell.
struct Skin {
    base: u8,
    contrast: u8,
    seam: u8,
    rim: u8,
    style: MaterialStyle,
    blank: bool,
}

impl Skin {
    /// Per-kind parameters, in `MeshKind::all()` order (quad excluded -- the quad
    /// is terrain, rings and dots, none of which are skinned).
    fn for_index(kind: usize) -> Self {
        use MaterialStyle::*;
        match kind {
            0 => Skin {
                base: 0,
                contrast: 0,
                seam: 0,
                rim: 0,
                style: ArmorPlate,
                blank: true,
            },
            1 => Skin {
                base: 206,
                contrast: 74,
                seam: 54,
                rim: 46,
                style: Industrial,
                blank: false,
            }, // worker
            2 => Skin {
                base: 202,
                contrast: 82,
                seam: 58,
                rim: 54,
                style: ArmorPlate,
                blank: false,
            }, // infantry
            3 => Skin {
                base: 186,
                contrast: 78,
                seam: 62,
                rim: 48,
                style: ArmorPlate,
                blank: false,
            }, // tank
            4 => Skin {
                base: 224,
                contrast: 82,
                seam: 54,
                rim: 64,
                style: ArmorPlate,
                blank: false,
            }, // commander
            5 => Skin {
                base: 190,
                contrast: 70,
                seam: 52,
                rim: 44,
                style: Industrial,
                blank: false,
            }, // convoy
            6 => Skin {
                base: 178,
                contrast: 68,
                seam: 48,
                rim: 56,
                style: MineralRock,
                blank: false,
            }, // resource node
            7 => Skin {
                base: 178,
                contrast: 66,
                seam: 52,
                rim: 40,
                style: Industrial,
                blank: false,
            }, // supply depot
            8 => Skin {
                base: 196,
                contrast: 80,
                seam: 60,
                rim: 52,
                style: ArmorPlate,
                blank: false,
            }, // headquarters
            9 => Skin {
                base: 188,
                contrast: 78,
                seam: 58,
                rim: 46,
                style: Industrial,
                blank: false,
            }, // refinery
            10 => Skin {
                base: 188,
                contrast: 76,
                seam: 58,
                rim: 46,
                style: ArmorPlate,
                blank: false,
            }, // barracks
            11 => Skin {
                base: 202,
                contrast: 82,
                seam: 64,
                rim: 56,
                style: ArmorPlate,
                blank: false,
            }, // tower
            12 => Skin {
                base: 176,
                contrast: 88,
                seam: 60,
                rim: 54,
                style: Chitin,
                blank: false,
            }, // swarm
            13 => Skin {
                base: 216,
                contrast: 74,
                seam: 48,
                rim: 68,
                style: Crystal,
                blank: false,
            }, // aether rift
            14 => Skin {
                base: 182,
                contrast: 74,
                seam: 56,
                rim: 44,
                style: Industrial,
                blank: false,
            }, // structure
            15 => Skin {
                base: 170,
                contrast: 92,
                seam: 64,
                rim: 58,
                style: Chitin,
                blank: false,
            }, // swarm ravager
            16 => Skin {
                base: 164,
                contrast: 90,
                seam: 62,
                rim: 50,
                style: Chitin,
                blank: false,
            }, // swarm hive
            17 => Skin {
                base: 210,
                contrast: 78,
                seam: 54,
                rim: 66,
                style: Crystal,
                blank: false,
            }, // obsidian construct
            18 => Skin {
                base: 200,
                contrast: 84,
                seam: 58,
                rim: 64,
                style: Crystal,
                blank: false,
            }, // obsidian monolith
            19 => Skin {
                base: 196,
                contrast: 84,
                seam: 58,
                rim: 66,
                style: Crystal,
                blank: false,
            }, // obsidian colossus
            20 => Skin {
                base: 186,
                contrast: 84,
                seam: 54,
                rim: 48,
                style: Foliage,
                blank: false,
            }, // pine tree
            21 => Skin {
                base: 168,
                contrast: 78,
                seam: 58,
                rim: 44,
                style: MineralRock,
                blank: false,
            }, // boulder
            _ => Skin {
                base: 0,
                contrast: 0,
                seam: 0,
                rim: 0,
                style: ArmorPlate,
                blank: true,
            },
        }
    }

    /// Texel colour at a cell-local coordinate.
    fn shade(&self, x: u32, y: u32) -> (u8, u8, u8, u8) {
        if self.blank {
            return (0, 0, 0, 0);
        }
        let fx = (x as f32 + 0.5) / CELL_PX as f32;
        let fy = (y as f32 + 0.5) / CELL_PX as f32;

        // Top-lit highlight and bottom contact occlusion shared across materials.
        let lit = smoothstep(0.32, 0.0, fy) * self.rim as f32;
        let shaded = smoothstep(0.62, 1.0, fy) * self.contrast as f32;
        let mut v = self.base as f32 + lit - shaded;

        // Deterministic micro-hash for brushed metal, pores, and mineral flecks.
        let h1 = ((x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263))
            .wrapping_mul(1_274_126_177))
            >> 24;
        let h_norm = (h1 as f32 / 255.0) - 0.5;

        let (u, w) = (x, y);
        let (x, y) = (x * DESIGN_PX / CELL_PX, y * DESIGN_PX / CELL_PX);
        match self.style {
            MaterialStyle::ArmorPlate => {
                // High-res double-beveled sci-fi armor panels (32x64 plates).
                let px = x % 32;
                let py = y % 64;
                if px < 2 || py < 2 {
                    v -= self.seam as f32 * 1.05;
                } else if px == 2 || px == 3 || py == 2 || py == 3 {
                    v += self.rim as f32 * 0.52;
                } else if px == 31 || py == 63 {
                    v -= self.seam as f32 * 0.45;
                }
                // Recessed inner sub-panel bevel.
                if (px == 6 || px == 26) && (8..56).contains(&py)
                    || (py == 8 || py == 56) && (6..26).contains(&px)
                {
                    v -= self.seam as f32 * 0.35;
                }
                // Precision corner rivets with subtle specular glint.
                if (px == 5 || px == 27) && (py == 5 || py == 58) {
                    v += 28.0;
                } else if (px == 6 || px == 28) && (py == 6 || py == 59) {
                    v -= 20.0;
                }
                // Radiator louver vents along lower armor skirt.
                if (84..108).contains(&y)
                    && (y % 5 < 2)
                    && (12..116).contains(&x)
                    && (x % 32 > 4 && x % 32 < 28)
                {
                    v -= self.seam as f32 * 0.65;
                }
                // Subtle horizontal brushed-metal micro-grain.
                let brush =
                    (((w.wrapping_mul(19) ^ (u / 8).wrapping_mul(7)) % 11) as f32 - 5.0) * 1.4;
                v += brush + h_norm * 6.0;
            }
            MaterialStyle::Industrial => {
                // High-contrast diagonal caution chevron trim across upper band.
                if (12..26).contains(&y) {
                    if ((u + w) / 18).is_multiple_of(2) {
                        v -= self.seam as f32 * 0.85;
                    } else {
                        v += self.rim as f32 * 0.45;
                    }
                }
                if y == 11 || y == 26 || (62..66).contains(&y) {
                    v -= self.seam as f32 * 0.95;
                }
                // Corrugated steel ribbing + diamond-plate tread embossing.
                let rib = x % 12;
                if rib < 2 {
                    v -= self.seam as f32 * 0.60;
                } else if rib == 2 || rib == 3 {
                    v += self.rim as f32 * 0.38;
                }
                if (70..118).contains(&y) && (x / 4 + y / 4).is_multiple_of(2) && (x % 4 == 1) {
                    v += 14.0;
                }
                // Subtle oil-streak weathering running downward from mid seam.
                let streak = ((x.wrapping_mul(13) ^ (x / 3).wrapping_mul(29)) % 17) as f32;
                if y > 64 && streak < 4.0 {
                    v -= (1.0 - (y - 64) as f32 / 64.0) * 20.0;
                }
                v += h_norm * 8.0;
            }
            MaterialStyle::Chitin => {
                // Organic overlapping arched carapace plates with glossy ridge crests.
                let arch = ((fx - 0.5) * (fx - 0.5) * 44.0) as i32;
                let wave = ((y as i32 + arch).rem_euclid(20)) as u32;
                if wave < 3 {
                    v -= self.seam as f32 * 1.05; // deep plate overlap crease
                } else if wave < 7 {
                    v += self.rim as f32 * 0.58; // wet glossy chitin lip
                } else if wave > 16 {
                    v -= self.seam as f32 * 0.32;
                }
                // Fine biological fibrous ridges & subtle carapace spotting.
                let ridge = (u as f32 * 0.225 + (fy * 8.0).sin() * 2.0).sin() * 9.0;
                let spot = ((x / 6).wrapping_mul(31) ^ (y / 6).wrapping_mul(17)) % 19;
                if spot == 0 {
                    v -= 22.0;
                } else if spot == 1 {
                    v += 16.0;
                }
                v += ridge + h_norm * 10.0;
            }
            MaterialStyle::Crystal => {
                // Crisp geometric prism facet planes with glowing arcane bevel seams.
                let d1 = ((x as i32 + y as i32).rem_euclid(36)) as u32;
                let d2 = ((x as i32 - y as i32).rem_euclid(36)) as u32;
                let facet = ((x / 24) ^ (y / 24)) & 1;
                let sub = (((x + y) / 36) ^ ((x + 128 - y) / 36)) & 1;
                v += if facet == 0 { 16.0 } else { -14.0 };
                v += if sub == 0 { 8.0 } else { -8.0 };
                if d1 < 2 || d2 < 2 {
                    v += self.rim as f32 * 0.92; // bright prismatic edge glint
                } else if d1 == 2 || d2 == 2 {
                    v -= self.seam as f32 * 0.72; // crisp recessed bevel
                }
                // Radiant geometric core glyph & concentric energy diamond.
                let manhattan = (fx - 0.5).abs() + (fy - 0.5).abs();
                if manhattan < 0.13 {
                    v += 42.0;
                } else if (manhattan - 0.15).abs() < 0.022 || (manhattan - 0.28).abs() < 0.015 {
                    v += 28.0;
                } else if (manhattan - 0.18).abs() < 0.016 {
                    v -= self.seam as f32 * 0.75;
                }
                v += h_norm * 5.0;
            }
            MaterialStyle::MineralRock => {
                // Stratified geological cleavage planes + fractured cracks + ore glints.
                let warp = ((fx * 9.0).sin() * 6.0) as i32;
                let strata = ((y as i32 + (x as i32 / 4) + warp).rem_euclid(18)) as u32;
                if strata < 2 {
                    v -= self.seam as f32 * 0.95;
                } else if strata == 2 || strata == 3 {
                    v += self.rim as f32 * 0.45;
                }
                // Cross-fracture angular rock facets.
                let crack = ((x as i32 * 2 - y as i32 * 3 + warp * 2).rem_euclid(47)) as u32;
                if crack < 2 {
                    v -= self.seam as f32 * 0.85;
                }
                // Sparkling mineral flecks.
                if h1 > 236 {
                    v += self.rim as f32 * 1.15;
                } else if h1 < 24 {
                    v -= 28.0;
                } else {
                    v += h_norm * 16.0;
                }
            }
            MaterialStyle::Foliage => {
                // Layered evergreen pine needle boughs with sunlit needle tips & deep interior shade.
                let bough = ((y as i32 + ((fx - 0.5).abs() * 26.0) as i32).rem_euclid(16)) as u32;
                if bough < 3 {
                    v -= self.seam as f32 * 0.95; // deep bough under-shadow
                } else if bough < 7 {
                    v += self.rim as f32 * 0.62; // sunlit upper needle tips
                }
                // Directional fine needle clusters.
                let needle = (((x.wrapping_mul(5) + y.wrapping_mul(3)) % 7) as f32 - 3.0) * 5.5;
                v += needle + h_norm * 22.0;
            }
        }

        // Broad recessed frames survive mip filtering at squad zoom.
        // Use the existing fine grain inside them at inspection zoom.
        let edge = x.min(DESIGN_PX - 1 - x).min(y.min(DESIGN_PX - 1 - y));
        let bevel = u.min(CELL_PX - 1 - u).min(w.min(CELL_PX - 1 - w));
        let dx = x.abs_diff(64);
        let dy = y.abs_diff(64);
        match self.style {
            MaterialStyle::ArmorPlate => {
                if edge < 6 {
                    v *= 0.38;
                } else if edge < 10 {
                    v += 46.0;
                } else if dx < 45 && (48..76).contains(&y) {
                    // Inset visor with bright running lights.
                    v = if (56..64).contains(&y) && dx < 36 && x % 23 > 4 {
                        252.0
                    } else {
                        (v * 0.36).max(48.0)
                    };
                } else if dx > 38 && dy < 45 {
                    v *= 0.70;
                }
            }
            MaterialStyle::Industrial => {
                if edge < 7 || (36..42).contains(&dx) {
                    v *= 0.38;
                } else if edge < 11 {
                    v += 47.0;
                } else if dx < 32 && dy < 27 {
                    // Louvres with a raised leading edge and a deep shadow.
                    v = match y % 13 {
                        0..=6 => (v * 0.32).max(46.0),
                        7..=9 => 248.0,
                        _ => v,
                    };
                }
            }
            MaterialStyle::Chitin => {
                if dx < 6 {
                    v += 38.0;
                } else if (y + dx / 2) % 40 < 7 {
                    v *= 0.45;
                }
            }
            MaterialStyle::Crystal if (25..33).contains(&(dx + dy)) => v *= 0.42,
            _ => {}
        }
        // A one-texel specular lip and shadow on the metal surrounds.
        if matches!(
            self.style,
            MaterialStyle::ArmorPlate | MaterialStyle::Industrial
        ) {
            v += match bevel {
                15 => 32.0,
                19 => -35.0,
                _ => 0.0,
            };
        }
        let l = v.clamp(0.0, 255.0) as u8;
        (l, l, l, self.accent_alpha(u, w))
    }

    /// Team-accent mask, stored in the atlas alpha channel: 255 where the shader
    /// should paint the team colour (trim, shoulder pads, banners, carapace
    /// markings, crystal cores), 0 for body material. Alpha is free for this: the
    /// mesh pipeline never alpha-blends skin texels, the shader reads only
    /// `.rgb` + this mask, and the mip blit copies all four channels.
    /// Terrain-like skins (rock, foliage) have no accent region.
    fn accent_alpha(&self, x: u32, y: u32) -> u8 {
        if self.blank {
            return 0;
        }
        let fx = (x as f32 + 0.5) / CELL_PX as f32;
        let fy = (y as f32 + 0.5) / CELL_PX as f32;
        let (x, y) = (x * DESIGN_PX / CELL_PX, y * DESIGN_PX / CELL_PX);
        let on = match self.style {
            // Shoulder/chest band across the upper plate row plus a vertical stripe.
            MaterialStyle::ArmorPlate => {
                (16..34).contains(&y) || (y > 75 && (77..97).contains(&(y - x.abs_diff(64) / 2)))
            }
            // The caution-chevron band and a lower banner strip.
            MaterialStyle::Industrial => {
                (10..30).contains(&y) || (92..112).contains(&y) && (6..122).contains(&x)
            }
            // A glossy ridge stripe down the carapace plus spotting.
            MaterialStyle::Chitin => {
                let arch = ((fx - 0.5) * (fx - 0.5) * 44.0) as i32;
                let wave = ((y as i32 + arch).rem_euclid(20)) as u32;
                let spot = ((x / 6).wrapping_mul(31) ^ (y / 6).wrapping_mul(17)) % 19;
                (6..12).contains(&wave) && (fy > 0.2) || spot <= 1
            }
            // Glowing core diamond and the outer energy ring.
            MaterialStyle::Crystal => {
                let m = (fx - 0.5).abs() + (fy - 0.5).abs();
                m < 0.15 || (m - 0.30).abs() < 0.03
            }
            MaterialStyle::MineralRock | MaterialStyle::Foliage => false,
        };
        if on { 255 } else { 0 }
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
        // Resource node (6), pine (20) and boulder (21) are not team-coloured.
        for kind in 1..crate::meshes::MeshKind::all().len() {
            let f = accent_fraction(kind);
            if matches!(kind, 6 | 20 | 21) {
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
