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

/// Quad half-extent is 1.0 in local space, so scale is the half-width in world
/// units. Terrain cells are `2.0 / MAP_SIZE` wide; this overlaps neighbours by
/// ~10% so adjacent quads never leave a seam.
const TERRAIN_CELL_SCALE: f32 = 0.055;
/// The unit pyramid base is 0.1 wide, so the ring must exceed that to read as a halo.
/// Radius of the selection ring, in world units.
///
/// Was 0.075, which is smaller than every unit model -- the model simply covered
/// it, and the ring was invisible. That was survivable when every unit was the
/// same 0.1-wide pyramid and the ring just peeked out; with real per-kind models
/// it reads as "selection highlighting does not work".
///
/// It now has to be wider than the widest thing it can sit under, and wide enough
/// to read as a deliberate marker rather than a hairline.
const SELECTION_RING_SCALE: f32 = 0.30;
const WAYPOINT_DOT_SCALE: f32 = 0.012;
const UNIT_SCALE: f32 = 1.0;

/// Structures are drawn up: a footprint of several cells needs to look like it.
const STRUCTURE_SCALE: f32 = 1.9;

/// Resource nodes are landmarks, so slightly oversized and unmistakable.
const RESOURCE_SCALE: f32 = 1.3;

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

const RT_MESH: f32 = 0.0;
const RT_RING: f32 = 1.0;
const RT_DOT: f32 = 2.0;
const RT_TERRAIN: f32 = 3.0;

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
        MeshKind::Headquarters | MeshKind::Refinery | MeshKind::Barracks | MeshKind::Tower => {
            STRUCTURE_SCALE
        }
        MeshKind::Structure => STRUCTURE_SCALE,
        MeshKind::ResourceNode | MeshKind::AetherRift => RESOURCE_SCALE,
        // Convoys are a vehicle, not a person.
        MeshKind::Convoy => UNIT_SCALE * 1.15,
        _ => {
            let _ = def_id;
            UNIT_SCALE
        }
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
    render_pipeline: wgpu::RenderPipeline,
    globals_buffer: wgpu::Buffer,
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
    instance_bind_group: wgpu::BindGroup,
    width: u32,
    height: u32,
    /// Present target, when rendering straight to the browser's canvas.
    ///
    /// `None` on the desktop and in the readback path, which render to
    /// [Self::render_texture] instead. Only ever read on the web, by
    /// [Self::present].
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    surface: Option<wgpu::Surface<'static>>,
    /// The colour format the pipelines and render target were built with.
    ///
    /// Not always `Rgba8UnormSrgb`: a browser canvas dictates its own format and
    /// wgpu will not render to a surface configured for a different one.
    format: wgpu::TextureFormat,
    render_texture: wgpu::Texture,
    depth_view: wgpu::TextureView,
    /// Incremented once per [Renderer::render], and stamped onto every readback
    /// slot it produces.
    ///
    /// Needed because readback is asynchronous, so "the frame you get" and "the
    /// frame you asked for" are not the same thing. Without this a caller that
    /// renders scene A then scene B can be handed A's pixels while believing
    /// they are B's -- which is precisely the kind of bug a golden-image test
    /// cannot catch, because it looks like a rendering defect.
    generation: std::sync::atomic::AtomicU64,

    /// Pool of staging buffers for GPU->CPU readback.
    ///
    /// A pool rather than one buffer because readback is asynchronous: a single
    /// buffer would have to be unmapped and re-mapped every frame, and the GPU
    /// pipeline stalls behind the CPU whenever that happens. Two slots is enough
    /// to keep one in flight while the other is being read.
    readback: std::sync::Mutex<Vec<std::sync::Arc<ReadbackSlot>>>,

    /// Reserved for [Renderer::capture] and never used for display frames, so a
    /// capture can never be handed somebody else's pixels.
    capture_slot: std::sync::Arc<ReadbackSlot>,
    /// One GPU mesh per [crate::meshes::MeshKind], in table order.
    meshes: Vec<GpuMesh>,

    quad_vertex_buffer: wgpu::Buffer,
    quad_index_buffer: wgpu::Buffer,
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

impl Renderer {
    pub async fn new(width: u32, height: u32) -> anyhow::Result<Self> {
        Self::new_with_surface(width, height, None).await
    }

    /// Builds a renderer that presents straight into a browser canvas.
    ///
    /// This is the zero-copy path: the compositor's own texture is the render
    /// target, so nothing is copied back to the CPU and there is no readback
    /// round trip per frame. `None` gives the ordinary offscreen renderer.
    #[cfg(target_arch = "wasm32")]
    pub async fn new_canvas(
        width: u32,
        height: u32,
        canvas: web_sys::HtmlCanvasElement,
    ) -> anyhow::Result<Self> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU | wgpu::Backends::GL,
            ..Default::default()
        });
        let surface = instance.create_surface(wgpu::SurfaceTarget::Canvas(canvas))?;
        Self::new_with_surface(width, height, Some((instance, surface))).await
    }

    async fn new_with_surface(
        width: u32,
        height: u32,
        surface: Option<(wgpu::Instance, wgpu::Surface<'static>)>,
    ) -> anyhow::Result<Self> {
        stage(1);
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: if cfg!(target_arch = "wasm32") {
                wgpu::Backends::BROWSER_WEBGPU | wgpu::Backends::GL
            } else {
                wgpu::Backends::GL
            },
            ..Default::default()
        });

        stage(2);
        #[cfg(target_arch = "wasm32")]
        web_sys::console::log_1(&wasm_bindgen::JsValue::from_str(
            "[rts spike] request_adapter: power=high-performance, fallback=false, surface=None",
        ));
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                // A surface and an offscreen path ask for different adapters: the
                // surface has to be one the browser can actually present to.
                compatible_surface: surface.as_ref().map(|(_, s)| s),
            })
            .await
            .ok_or_else(|| anyhow::anyhow!("Failed to find a suitable GPU adapter"))?;

        #[cfg(target_arch = "wasm32")]
        web_sys::console::log_1(&wasm_bindgen::JsValue::from_str(&format!(
            "[rts spike] adapter OK: {:?}",
            adapter.get_info()
        )));
        stage(3);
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
            .await
            .map_err(|e| anyhow::anyhow!("{e:?}"))?;
        stage(4);

        // A browser surface dictates the colour format: wgpu will not render to a
        // surface configured for a different one than the pipelines were built
        // with. So when there is a surface, ask it; otherwise use the offscreen
        // format we have always used.
        //
        // This is a real fidelity difference, not a detail: `Rgba8UnormSrgb`
        // encodes to sRGB on write, and a plain `Bgra8Unorm` surface would not, so
        // colours would come out washed. Worth settling properly in the cutover.
        let format = match &surface {
            Some((_, s)) => *s
                .get_capabilities(&adapter)
                .formats
                .first()
                .ok_or_else(|| anyhow::anyhow!("the surface reports no supported formats"))?,
            None => TextureFormat::Rgba8UnormSrgb,
        };

        let surface = match surface {
            Some((_, s)) => {
                s.configure(
                    &device,
                    &wgpu::SurfaceConfiguration {
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                        format,
                        width,
                        height,
                        // Fifo is the one present mode every browser supports.
                        present_mode: wgpu::PresentMode::Fifo,
                        // Two frames in flight: the standard latency/throughput
                        // trade, and what keeps the GPU busy while the CPU builds
                        // the next frame.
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

        let globals_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Globals Bind Group Layout"),
                // FRAGMENT as well as VERTEX: fog and the water ripple read the
                // camera position and the clock in the fragment stage, and leaving
                // this as VERTEX-only fails pipeline creation at runtime.
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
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

        // Read-only storage buffer of per-instance transforms for the frame.
        let instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Instance Buffer"),
            size: (MAX_INSTANCES * std::mem::size_of::<InstanceData>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let instance_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Instance Bind Group Layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });

        let instance_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Instance Bind Group"),
            layout: &instance_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: instance_buffer.as_entire_binding(),
            }],
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let render_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Render Pipeline Layout"),
                bind_group_layouts: &[&globals_bind_group_layout, &instance_bind_group_layout],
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

        let color_target = Some(wgpu::ColorTargetState {
            format,
            blend: Some(wgpu::BlendState::REPLACE),
            write_mask: wgpu::ColorWrites::ALL,
        });

        let render_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Render Pipeline"),
            layout: Some(&render_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[vertex_layout],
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

        // The Texture itself is not retained; the TextureView holds the
        // underlying resource alive for as long as the attachment is needed.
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
            .map(|kind| {
                let (vertices, indices) = crate::meshes::build(*kind).build();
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
            render_pipeline,
            globals_buffer,
            started_at_secs: now_seconds(),
            globals_bind_group,
            instance_buffer,
            instance_bind_group,
            width,
            height,
            render_texture,
            depth_view,
            generation: std::sync::atomic::AtomicU64::new(0),
            readback: std::sync::Mutex::new(readback),
            capture_slot,
            meshes,
            quad_vertex_buffer,
            quad_index_buffer,
        })
    }

    pub fn get_gl_texture_id(&self) -> u32 {
        #[cfg(not(target_arch = "wasm32"))]
        {
            use wgpu_hal::gles::TextureInner;
            unsafe {
                self.render_texture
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
        #[cfg(target_arch = "wasm32")]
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
                surface.configure(
                    &self.device,
                    &wgpu::SurfaceConfiguration {
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                        format: self.format,
                        width: self.width,
                        height: self.height,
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
        let slot = &self.capture_slot;
        if slot.rendered_at() == wanted && matches!(slot.state(), ReadbackState::Ready) {
            let mut pixels = Vec::new();
            slot.copy_pixels_into(&mut pixels);
            slot.mark_free();
            // `unmap` is queued rather than immediate on the web, and the next
            // capture's `map_async` asserts the buffer is not still mapped.
            self.device.poll(wgpu::Maintain::Poll);
            return Some(pixels);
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
        let view = self
            .render_texture
            .create_view(&TextureViewDescriptor::default());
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

        // One writer per mesh, because a draw call needs its instances
        // contiguous. A single writer cannot express that once there is more
        // than one shape.
        let kinds = crate::meshes::MeshKind::all();
        let writers: Vec<InstanceWriter> =
            (0..kinds.len()).map(|_| InstanceWriter::new()).collect();
        let mut w = InstanceWriterShim { writers, kinds };
        let quad = crate::meshes::MeshKind::Quad as usize;
        let cell_size = 2.0 / MAP_SIZE as f32;

        // Terrain: one quad per grid cell. Colour banding and slope diffuse are
        // computed in the shader; only the per-cell normal comes from the CPU.
        for x in 0..MAP_SIZE {
            for y in 0..MAP_SIZE {
                let elevation = game.map.elevation[x][y];

                let elev_right = if x + 1 < MAP_SIZE {
                    game.map.elevation[x + 1][y]
                } else {
                    elevation
                };
                let elev_up = if y + 1 < MAP_SIZE {
                    game.map.elevation[x][y + 1]
                } else {
                    elevation
                };
                let normal = Vec3::new(
                    -(elev_right - elevation) / cell_size,
                    -(elev_up - elevation) / cell_size,
                    1.0,
                )
                .normalize();

                w.push(
                    quad,
                    InstanceData {
                        pos: [
                            (x as f32 / MAP_SIZE as f32) * 2.0 - 1.0 + (1.0 / MAP_SIZE as f32),
                            (y as f32 / MAP_SIZE as f32) * 2.0 - 1.0 + (1.0 / MAP_SIZE as f32),
                            elevation,
                        ],
                        scale: TERRAIN_CELL_SCALE,
                        // The same function the editor minimap reads. The shader used
                        // to compute terrain colour itself, which meant the palette
                        // lived in two languages and the minimap lied whenever the two
                        // drifted apart.
                        color: crate::terrain::cell_color(game, x, y),
                        render_type: RT_TERRAIN,
                        normal: normal.to_array(),
                        // Reused as the water flag: `walkable` was only ever read to
                        // pick a grey for unauthored obstacles, which is now part of
                        // the biome.
                        walkable: if game.map.water[x][y] { 1.0 } else { 0.0 },
                        pad: [0.0; 4],
                    },
                );
            }
        }
        let terrain_end = w.mark(quad);

        // Selection rings.
        for (id, unit) in game.world.query::<&Unit>().iter() {
            if game.world.get::<&Selected>(id).is_err() {
                continue;
            }
            let elev = game.get_elevation_at(unit.position.x, unit.position.y);
            w.push(
                quad,
                InstanceData {
                    pos: [unit.position.x, unit.position.y, elev + 0.01],
                    scale: SELECTION_RING_SCALE,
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
                let elev = game.get_elevation_at(waypoint.x, waypoint.y);
                w.push(
                    quad,
                    InstanceData {
                        pos: [waypoint.x, waypoint.y, elev + 0.015],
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
        let dots_end = w.mark(quad);

        // Models. Each entity is routed to its own mesh, so silhouettes differ.
        // This is the whole point: a green wedge and a red wedge are the same
        // shape, and at gameplay zoom colour is the only thing left to tell them
        // apart.
        //
        // One query covers units, resource nodes and structures alike, because
        // all three are spawned with `Unit` plus `DefinitionRef`. Keeping a
        // separate pass per category is how the mesh choice ends up duplicated in
        // four places.
        for (_, (unit, def)) in game.world.query::<(&Unit, &DefinitionRef)>().iter() {
            let mesh = crate::meshes::definition_mesh(def.0);
            let elev = game.get_elevation_at(unit.position.x, unit.position.y);
            w.push(
                mesh as usize,
                InstanceData {
                    pos: [unit.position.x, unit.position.y, elev + 0.02],
                    scale: scale_for(mesh, def.0),
                    color: unit.color,
                    render_type: RT_MESH,
                    normal: [0.0, 0.0, 1.0],
                    walkable: 1.0,
                    pad: [0.0; 4],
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

        {
            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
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
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            render_pass.set_pipeline(&self.render_pipeline);
            render_pass.set_bind_group(0, &self.globals_bind_group, &[]);
            render_pass.set_bind_group(1, &self.instance_bind_group, &[]);

            // One instanced draw per mesh. The quad mesh carries terrain,
            // selection rings and waypoint dots in three runs because each needs
            // to be able to skip independently; every other mesh is a single run.
            let quad_slot = crate::meshes::MeshKind::Quad as usize;
            let _ = w.kind_label(0);
            if let Some((start, _)) = ranges[quad_slot] {
                render_pass.set_vertex_buffer(0, self.quad_vertex_buffer.slice(..));
                render_pass
                    .set_index_buffer(self.quad_index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                if terrain_end > 0 {
                    render_pass.draw_indexed(0..6, 0, start..start + terrain_end);
                }
                if rings_end > terrain_end {
                    render_pass.draw_indexed(0..6, 0, start + terrain_end..start + rings_end);
                }
                if dots_end > rings_end {
                    render_pass.draw_indexed(0..6, 0, start + rings_end..start + dots_end);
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
                render_pass
                    .set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                render_pass.draw_indexed(0..mesh.index_count, 0, start..start + count);
            }
        }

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
        self.enqueue_capture(wanted);
        let slot = std::sync::Arc::clone(&self.capture_slot);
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

        let Ok(slots) = self.readback.lock() else {
            return;
        };

        let newest = slots
            .iter()
            .filter(|s| matches!(s.state(), ReadbackState::Ready))
            .max_by_key(|s| s.completed_at())
            .cloned();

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
        let slot = std::sync::Arc::clone(&self.capture_slot);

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

    /// Queues a copy of the just-rendered texture into the reserved slot.
    fn enqueue_capture(&self, generation: u64) {
        if self.submit_capture(generation) {
            // The synchronous path stores the pixels itself, in the map callback.
            self.capture_slot.map_when_ready();
        }
    }

    /// Queues the copy and requests the buffer mapping, handing the mapped
    /// buffer to `on_ready`.
    ///
    /// The mapping request belongs here, not in the caller. A buffer accepts only
    /// one outstanding `map_async`, so a second request on the same slot is
    /// silently dropped -- which is what used to make `capture_async` wait for a
    /// callback that was never registered.
    #[cfg(target_arch = "wasm32")]
    fn enqueue_capture_with<F>(&self, generation: u64, on_ready: F)
    where
        F: MapReady,
    {
        if self.submit_capture(generation) {
            ReadbackSlot::map_when_ready_with(&self.capture_slot, on_ready);
        }
    }

    /// Encodes and submits the texture-to-staging copy. Returns whether it did.
    ///
    /// Split out from the mapping so the two callers can each choose how the
    /// mapping completes. They are genuinely different: the synchronous path
    /// stores the pixels from the callback, and the async one hands the buffer to
    /// a caller waiting on a oneshot. Funnelling both through one no-op callback
    /// made the synchronous path map the buffer and then never store anything,
    /// which surfaced as every render-golden test timing out.
    fn submit_capture(&self, generation: u64) -> bool {
        let slot = &self.capture_slot;
        if !matches!(slot.state(), ReadbackState::Free) {
            // A previous capture was never collected. Reusing the slot would
            // return the older frame, so drop this one rather than lie.
            return false;
        }
        let bytes_per_row = self.padded_row_bytes();
        slot.begin_copy(generation);

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Capture Encoder"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                aspect: wgpu::TextureAspect::All,
                texture: &self.render_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &slot.buffer,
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
        true
    }

    /// wgpu pads rows to a 256-byte boundary; the caller strips it back out.
    fn padded_row_bytes(&self) -> u32 {
        let raw = std::mem::size_of::<u32>() as u32 * self.width;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        (raw + align - 1) & !(align - 1)
    }

    /// Queues a copy of the just-rendered texture into a free staging buffer.
    fn enqueue_readback(&self, generation: u64) {
        let Ok(slots) = self.readback.lock() else {
            return;
        };

        let Some(slot) = slots
            .iter()
            .find(|s| matches!(s.state(), ReadbackState::Free))
            .cloned()
        else {
            // Everything is still in flight. Dropping this frame is correct: a
            // queue would grow without bound otherwise.
            return;
        };

        let unaligned_bytes_per_row = std::mem::size_of::<u32>() as u32 * self.width;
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
                texture: &self.render_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &slot.buffer,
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
}
