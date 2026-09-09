use crate::game::{GameState, Unit, Selected, MAP_SIZE};
use glam::{Mat4, Vec3};
use wgpu::{util::DeviceExt, Extent3d, TextureDescriptor, TextureFormat, TextureUsages, TextureViewDescriptor};

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    render_pipeline: wgpu::RenderPipeline,
    line_pipeline: wgpu::RenderPipeline,
    globals_buffer: wgpu::Buffer,
    globals_bind_group: wgpu::BindGroup,
    unit_buffer: wgpu::Buffer,
    unit_bind_group: wgpu::BindGroup,
    width: u32,
    height: u32,
    render_texture: wgpu::Texture,
    staging_buffer: wgpu::Buffer,
    quad_vertex_buffer: wgpu::Buffer,
    quad_index_buffer: wgpu::Buffer,
    pyramid_vertex_buffer: wgpu::Buffer,
    pyramid_index_buffer: wgpu::Buffer,
    pyramid_index_count: u32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    view_proj: [f32; 16],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct UnitData {
    pos: [f32; 3],
    scale: f32,
    color: [f32; 3],
    render_type: f32,
}

impl Renderer {
    pub async fn new(width: u32, height: u32) -> anyhow::Result<Self> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: if cfg!(target_arch = "wasm32") {
                wgpu::Backends::BROWSER_WEBGPU | wgpu::Backends::GL
            } else {
                wgpu::Backends::GL
            },
            ..Default::default()
        });
        
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
            })
            .await
            .ok_or_else(|| anyhow::anyhow!("Failed to find a suitable GPU adapter"))?;

        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("Renderer Device"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::default(),
                    memory_hints: wgpu::MemoryHints::default(),
                },
                None,
            )
            .await?;

        let globals = Globals {
            view_proj: Mat4::IDENTITY.to_cols_array(),
        };
        let globals_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Globals Buffer"),
            contents: bytemuck::cast_slice(&[globals]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let globals_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Globals Bind Group Layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });

        let globals_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Globals Bind Group"),
            layout: &globals_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals_buffer.as_entire_binding(),
            }],
        });

        let unit_data = UnitData {
            pos: [0.0; 3],
            scale: 1.0,
            color: [1.0; 3],
            render_type: 0.0,
        };
        let unit_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Unit Buffer"),
            contents: bytemuck::cast_slice(&[unit_data]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let unit_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Unit Bind Group Layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });

        let unit_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Unit Bind Group"),
            layout: &unit_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: unit_buffer.as_entire_binding(),
            }],
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let render_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Render Pipeline Layout"),
            bind_group_layouts: &[&globals_bind_group_layout, &unit_bind_group_layout],
            push_constant_ranges: &[],
        });

        let render_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Render Pipeline"),
            layout: Some(&render_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[
                    wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<crate::assets::Vertex>() as wgpu::BufferAddress,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![
                            0 => Float32x3, // position
                            1 => Float32x3, // normal
                            2 => Float32x2, // tex_coords
                        ],
                    }
                ],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: TextureFormat::Rgba8UnormSrgb,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let line_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Line Pipeline"),
            layout: Some(&render_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[
                    wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<crate::assets::Vertex>() as wgpu::BufferAddress,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![
                            0 => Float32x3, // position
                            1 => Float32x3, // normal
                            2 => Float32x2, // tex_coords
                        ],
                    }
                ],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: TextureFormat::Rgba8UnormSrgb,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let render_texture = device.create_texture(&TextureDescriptor {
            size: Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TextureFormat::Rgba8UnormSrgb,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC | TextureUsages::TEXTURE_BINDING,
            label: Some("Render Texture"),
            view_formats: &[],
        });

        let unaligned_bytes_per_row = std::mem::size_of::<u32>() as u32 * width;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let bytes_per_row = (unaligned_bytes_per_row + align - 1) & !(align - 1);
        let staging_buffer_size = (bytes_per_row * height) as wgpu::BufferAddress;

        let staging_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            size: staging_buffer_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            label: Some("Staging Buffer"),
            mapped_at_creation: false,
        });

        use crate::assets::Vertex;
        let quad_vertices = vec![
            Vertex { position: [-1.0, -1.0, 0.0], normal: [0.0, 0.0, 1.0], tex_coords: [0.0, 0.0] },
            Vertex { position: [ 1.0, -1.0, 0.0], normal: [0.0, 0.0, 1.0], tex_coords: [1.0, 0.0] },
            Vertex { position: [ 1.0,  1.0, 0.0], normal: [0.0, 0.0, 1.0], tex_coords: [1.0, 1.0] },
            Vertex { position: [-1.0,  1.0, 0.0], normal: [0.0, 0.0, 1.0], tex_coords: [0.0, 1.0] },
        ];
        let quad_indices = vec![
            0, 1, 2,
            0, 2, 3,
        ];
        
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

        let pyramid = crate::assets::Mesh::create_pyramid(&device);

        Ok(Self {
            device,
            queue,
            render_pipeline,
            line_pipeline,
            globals_buffer,
            globals_bind_group,
            unit_buffer,
            unit_bind_group,
            width,
            height,
            render_texture,
            staging_buffer,
            quad_vertex_buffer,
            quad_index_buffer,
            pyramid_vertex_buffer: pyramid.vertex_buffer,
            pyramid_index_buffer: pyramid.index_buffer,
            pyramid_index_count: pyramid.index_count,
        })
    }

    pub fn get_gl_texture_id(&self) -> u32 {
        #[cfg(not(target_arch = "wasm32"))]
        {
            use wgpu_hal::gles::TextureInner;
            unsafe {
                self.render_texture.as_hal::<wgpu_hal::api::Gles, _, u32>(|tex| {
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
        #[cfg(target_arch = "wasm32")]
        {
            0
        }
    }

    pub fn render(&self, game: &GameState) {
        let view_mat = Mat4::from_translation(Vec3::new(-game.camera_pos.x, -game.camera_pos.y, 0.0));
        let proj = Mat4::orthographic_rh(-1.0, 1.0, -1.0, 1.0, -10.0, 10.0);
        let globals = Globals {
            view_proj: (proj * view_mat).to_cols_array(),
        };
        self.queue.write_buffer(&self.globals_buffer, 0, bytemuck::cast_slice(&[globals]));

        let view = self.render_texture.create_view(&TextureViewDescriptor::default());

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Render Encoder"),
        });

        {
            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.1,
                            g: 0.1,
                            b: 0.1,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            render_pass.set_pipeline(&self.render_pipeline);
            render_pass.set_bind_group(0, &self.globals_bind_group, &[]);

            // Render Map Grid / Terrain Heightmap
            render_pass.set_vertex_buffer(0, self.quad_vertex_buffer.slice(..));
            render_pass.set_index_buffer(self.quad_index_buffer.slice(..), wgpu::IndexFormat::Uint16);
            for x in 0..MAP_SIZE {
                for y in 0..MAP_SIZE {
                    let elevation = game.map.elevation[x][y];
                    let walkable = game.map.grid[x][y];
                    
                    let base_color = if !walkable {
                        // Obstacle: dark grey/slate
                        [0.25, 0.25, 0.28]
                    } else {
                        // Walkable: Elevation gradient
                        if elevation <= 0.0 {
                            // Valley / Grass: deep green
                            [0.15, 0.45, 0.15]
                        } else if elevation <= 0.7 {
                            // Low hill: olive green
                            [0.35, 0.55, 0.2]
                        } else if elevation <= 1.5 {
                            // Mountain side: brown rock
                            [0.55, 0.45, 0.3]
                        } else {
                            // Snowy peaks: white
                            [0.85, 0.85, 0.85]
                        }
                    };

                    // Slope-based directional shading
                    let elev_right = if x < MAP_SIZE - 1 { game.map.elevation[x+1][y] } else { elevation };
                    let elev_up = if y < MAP_SIZE - 1 { game.map.elevation[x][y+1] } else { elevation };
                    
                    let cell_size = 2.0 / MAP_SIZE as f32; // 0.1
                    let dz_dx = (elev_right - elevation) / cell_size;
                    let dz_dy = (elev_up - elevation) / cell_size;
                    let normal = Vec3::new(-dz_dx, -dz_dy, 1.0).normalize();
                    
                    // Light from top-left-front
                    let light_dir = Vec3::new(-1.0, 1.0, 2.0).normalize();
                    let diffuse = normal.dot(light_dir).clamp(0.4, 1.0);
                    
                    let final_color = [
                        base_color[0] * diffuse,
                        base_color[1] * diffuse,
                        base_color[2] * diffuse,
                    ];

                    let pos = Vec3::new(
                        (x as f32 / MAP_SIZE as f32) * 2.0 - 1.0 + (1.0 / MAP_SIZE as f32),
                        (y as f32 / MAP_SIZE as f32) * 2.0 - 1.0 + (1.0 / MAP_SIZE as f32),
                        elevation
                    );
                    
                    let unit_data = UnitData {
                        pos: pos.to_array(),
                        scale: 0.1, // quad vertices are [-1.0, 1.0], scale 0.1 gives 0.2 cell diameter spanning map grid (-1.0..1.0)
                        color: final_color,
                        render_type: 0.0,
                    };
                    self.queue.write_buffer(&self.unit_buffer, 0, bytemuck::cast_slice(&[unit_data]));
                    render_pass.set_bind_group(1, &self.unit_bind_group, &[]);
                    render_pass.draw_indexed(0..6, 0, 0..1);
                }
            }

            // Render Units riding on top of the terrain elevation
            for (id, unit) in game.world.query::<&Unit>().iter() {
                let is_selected = game.world.get::<&Selected>(id).is_ok();
                let color = unit.color;
                
                let elev = game.get_elevation_at(unit.position.x, unit.position.y);

                // 1. Draw Selection Ring
                if is_selected {
                    let ring_color = [0.55, 0.36, 0.96]; // Neon violet
                    let ring_data = UnitData {
                        pos: [unit.position.x, unit.position.y, elev + 0.01],
                        scale: 0.045, // Slightly larger than unit
                        color: ring_color,
                        render_type: 1.0, // Ring shader
                    };
                    self.queue.write_buffer(&self.unit_buffer, 0, bytemuck::cast_slice(&[ring_data]));
                    render_pass.set_bind_group(1, &self.unit_bind_group, &[]);
                    render_pass.set_vertex_buffer(0, self.quad_vertex_buffer.slice(..));
                    render_pass.set_index_buffer(self.quad_index_buffer.slice(..), wgpu::IndexFormat::Uint16);
                    render_pass.draw_indexed(0..6, 0, 0..1);
                }

                // 2. Draw Unit Model (Pyramid)
                let unit_data = UnitData {
                    pos: [unit.position.x, unit.position.y, elev + 0.02],
                    scale: 1.0, // Pyramid base vertices are 0.05, so scale 1.0 produces 0.1 wide 3D model
                    color,
                    render_type: 0.0,
                };
                self.queue.write_buffer(&self.unit_buffer, 0, bytemuck::cast_slice(&[unit_data]));
                render_pass.set_bind_group(1, &self.unit_bind_group, &[]);
                render_pass.set_vertex_buffer(0, self.pyramid_vertex_buffer.slice(..));
                render_pass.set_index_buffer(self.pyramid_index_buffer.slice(..), wgpu::IndexFormat::Uint16);
                render_pass.draw_indexed(0..self.pyramid_index_count, 0, 0..1);
            }

            // Render selected units movement paths
            for (id, (_, path)) in game.world.query::<(&Unit, &crate::game::Path)>().iter() {
                let is_selected = game.world.get::<&Selected>(id).is_ok();
                if is_selected {
                    for waypoint in &path.0 {
                        let elev = game.get_elevation_at(waypoint.x, waypoint.y);
                        let wp_data = UnitData {
                            pos: [waypoint.x, waypoint.y, elev + 0.015],
                            scale: 0.012,
                            color: [0.0, 0.8, 1.0], // Neon cyan
                            render_type: 1.0, // Circular waypoint dot
                        };
                        self.queue.write_buffer(&self.unit_buffer, 0, bytemuck::cast_slice(&[wp_data]));
                        render_pass.set_bind_group(1, &self.unit_bind_group, &[]);
                        render_pass.set_vertex_buffer(0, self.quad_vertex_buffer.slice(..));
                        render_pass.set_index_buffer(self.quad_index_buffer.slice(..), wgpu::IndexFormat::Uint16);
                        render_pass.draw_indexed(0..6, 0, 0..1);
                    }
                }
            }
        }

        self.queue.submit(std::iter::once(encoder.finish()));
    }

    pub fn render_to_bytes(&self, game: &GameState) -> Vec<u8> {
        self.render(game);
        
        let u32_size = std::mem::size_of::<u32>() as u32;
        let unaligned_bytes_per_row = u32_size * self.width;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let bytes_per_row = (unaligned_bytes_per_row + align - 1) & !(align - 1);

        let copy_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Copy Encoder"),
            });
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    aspect: wgpu::TextureAspect::All,
                    texture: &self.render_texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &self.staging_buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(bytes_per_row),
                        rows_per_image: Some(self.height),
                    },
                },
                wgpu::Extent3d {
                    width: self.width,
                    height: self.height,
                    depth_or_array_layers: 1,
                },
            );

            self.queue.submit(std::iter::once(encoder.finish()));
        }));

        if copy_result.is_err() {
            return vec![];
        }

        let buffer_slice = self.staging_buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer_slice.map_async(wgpu::MapMode::Read, move |v| tx.send(v).unwrap());
        self.device.poll(wgpu::Maintain::Wait);

        if let Ok(Ok(())) = rx.recv() {
            let data = buffer_slice.get_mapped_range();
            let mut result = Vec::with_capacity((unaligned_bytes_per_row * self.height) as usize);
            let row_bytes = unaligned_bytes_per_row as usize;
            let padded_row_bytes = bytes_per_row as usize;

            for row in 0..self.height as usize {
                let start = row * padded_row_bytes;
                let end = start + row_bytes;
                if start < data.len() && end <= data.len() {
                    result.extend_from_slice(&data[start..end]);
                }
            }

            drop(data);
            self.staging_buffer.unmap();
            result
        } else {
            vec![]
        }
    }
}
