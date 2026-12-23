use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat4, Vec3};
use rayon::prelude::*;
use wgpu::util::DeviceExt;

use crate::camera::{Camera, Projection};
use crate::cull::{Frustum, visible_lod};
use crate::error::RenderError;
use crate::mesh::{Bounds, MeshData};
use crate::quads::{QuadPass, QuadTargets};
use crate::scene::{Instance, Scene, ShapeId};
use crate::settings::{Background, RenderSettings};

const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const GAMMA_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const PICK_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Uint;

/// What the last [`Renderer::render`] did.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FrameStats {
    /// Instances in the scene.
    pub instances_total: usize,
    /// Instances that survived visibility tests.
    pub instances_drawn: usize,
    /// Triangles submitted.
    pub triangles_drawn: u64,
    /// Draw calls submitted, background, edges and grid included.
    pub draw_calls: u32,
    /// CPU time of culling, upload and command recording.
    pub cpu_ms: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    view_proj: [[f32; 4]; 4],
    light0: [f32; 4],
    light1: [f32; 4],
    forward: [f32; 4],
    params: [f32; 4],
    selection: [f32; 4],
    highlight: [f32; 4],
    edge: [f32; 4],
    background_top: [f32; 4],
    background_bottom: [f32; 4],
    extra: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuInstance {
    rows: [[f32; 4]; 3],
    color: [f32; 4],
    ids: [u32; 2],
}

/// A position plus a normal (mesh vertex) or a colour (grid vertex).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    position: [f32; 3],
    extra: [f32; 3],
}

struct GpuLod {
    vertices: Option<wgpu::Buffer>,
    indices: Option<wgpu::Buffer>,
    index_count: u32,
    edges: Option<wgpu::Buffer>,
    edge_points: u32,
}

struct Draw {
    lods: Arc<Vec<GpuLod>>,
    lod: usize,
    instances: Range<u32>,
}

struct Pipelines {
    background: wgpu::RenderPipeline,
    face: wgpu::RenderPipeline,
    edge: wgpu::RenderPipeline,
    grid: wgpu::RenderPipeline,
    pick: wgpu::RenderPipeline,
}

struct Targets {
    size: [u32; 2],
    color: wgpu::Texture,
    color_view: wgpu::TextureView,
    gamma_view: wgpu::TextureView,
    msaa_view: Option<wgpu::TextureView>,
    depth_view: wgpu::TextureView,
    pick: wgpu::Texture,
    pick_view: wgpu::TextureView,
    pick_depth_view: wgpu::TextureView,
}

/// Draws scenes into an offscreen texture.
pub struct Renderer {
    settings: RenderSettings,
    sample_count: u32,
    shader: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    pipelines: Pipelines,
    targets: Targets,
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    instance_buffer: wgpu::Buffer,
    grid_buffer: wgpu::Buffer,
    quads: QuadPass,
    meshes: HashMap<ShapeId, Arc<Vec<GpuLod>>>,
    draws: Vec<Draw>,
    stats: FrameStats,
}

impl Renderer {
    /// Creates pipelines and targets on the device.
    pub fn new(device: &wgpu::Device, _queue: &wgpu::Queue, settings: RenderSettings) -> Self {
        let sample_count = supported_samples(settings.sample_count);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("mf-render"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mf-render uniforms"),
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
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("mf-render"),
            bind_group_layouts: &[Some(&bind_layout)],
            immediate_size: 0,
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mf-render uniforms"),
            size: size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mf-render uniforms"),
            layout: &bind_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        let pipelines = create_pipelines(device, &shader, &layout, sample_count);
        let targets = create_targets(device, settings.size, sample_count);
        let quads = quad_pass(device, &shader, &layout, sample_count);
        Self {
            quads,
            instance_buffer: vertex_buffer(device, "mf-render instances", 4096),
            grid_buffer: vertex_buffer(device, "mf-render grid", 4096),
            settings,
            sample_count,
            shader,
            layout,
            pipelines,
            targets,
            uniforms,
            bind_group,
            meshes: HashMap::new(),
            draws: Vec::new(),
            stats: FrameStats::default(),
        }
    }

    /// Current settings.
    pub fn settings(&self) -> &RenderSettings {
        &self.settings
    }

    /// Replaces the settings. The target keeps its current size.
    pub fn set_settings(&mut self, device: &wgpu::Device, settings: RenderSettings) {
        let sample_count = supported_samples(settings.sample_count);
        if sample_count != self.sample_count {
            self.sample_count = sample_count;
            self.pipelines = create_pipelines(device, &self.shader, &self.layout, sample_count);
            self.targets = create_targets(device, self.targets.size, sample_count);
            self.quads = quad_pass(device, &self.shader, &self.layout, sample_count);
        }
        self.settings = settings;
    }

    /// Changes the target size; previously returned views become stale.
    pub fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let max = device.limits().max_texture_dimension_2d;
        let size = [width.clamp(1, max), height.clamp(1, max)];
        if size != self.targets.size {
            self.targets = create_targets(device, size, self.sample_count);
        }
    }

    /// Target size in pixels.
    pub fn size(&self) -> [u32; 2] {
        self.targets.size
    }

    /// The colour target.
    pub fn color_view(&self) -> &wgpu::TextureView {
        &self.targets.color_view
    }

    /// The colour target read without sRGB decoding (`Rgba8Unorm`), for
    /// compositors such as egui that blend in gamma space. Stale after
    /// [`Renderer::resize`], like [`Renderer::color_view`].
    pub fn gamma_view(&self) -> &wgpu::TextureView {
        &self.targets.gamma_view
    }

    /// Statistics of the last frame.
    pub fn stats(&self) -> FrameStats {
        self.stats
    }

    /// Draws a frame and returns the colour target.
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &Scene,
        camera: &Camera,
    ) -> &wgpu::TextureView {
        let start = Instant::now();
        let [width, height] = self.targets.size;
        let aspect = f64::from(width) / f64::from(height);

        let (instances, depth_range) = self.prepare_draws(device, scene, camera, aspect);
        write_growing(
            device,
            queue,
            &mut self.instance_buffer,
            "mf-render instances",
            bytemuck::cast_slice(&instances),
        );
        let (grid, grid_depth) = self.grid_vertices(camera);
        write_growing(
            device,
            queue,
            &mut self.grid_buffer,
            "mf-render grid",
            bytemuck::cast_slice(&grid),
        );
        let mut depth_range = merge_range(depth_range, grid_depth);
        self.quads.prepare(device, &scene.quads, camera.eye);
        if camera.projection == Projection::Parallel
            && let Some(area) = Bounds::from_points(scene.quads.iter().flat_map(|q| q.corners))
        {
            depth_range = merge_range(
                depth_range,
                Some(self::depth_range(area, camera.eye, camera.forward())),
            );
        }
        queue.write_buffer(
            &self.uniforms,
            0,
            bytemuck::bytes_of(&self.uniform_data(camera, aspect, depth_range)),
        );

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("mf-render frame"),
        });
        let mut draw_calls = 0;
        let mut triangles = 0u64;
        {
            let clear = match self.settings.background {
                Background::Solid(c) | Background::Gradient { bottom: c, .. } => {
                    let [r, g, b, _] = linear(c);
                    wgpu::Color {
                        r: r.into(),
                        g: g.into(),
                        b: b.into(),
                        a: 1.0,
                    }
                }
            };
            let t = &self.targets;
            let (view, resolve_target) = match &t.msaa_view {
                Some(msaa) => (msaa, Some(&t.color_view)),
                None => (&t.color_view, None),
            };
            let mut pass = begin_pass(&mut encoder, view, resolve_target, clear, &t.depth_view);
            pass.set_bind_group(0, &self.bind_group, &[]);
            if matches!(self.settings.background, Background::Gradient { .. }) {
                pass.set_pipeline(&self.pipelines.background);
                pass.draw(0..3, 0..1);
                draw_calls += 1;
            }

            // Under the solids, which then cover the fill completely.
            if !self.settings.quads_tint_solids {
                draw_calls += self.quads.draw_fill(&mut pass);
            }

            pass.set_pipeline(&self.pipelines.face);
            let (calls, drawn) = self.draw_faces(&mut pass);
            draw_calls += calls;
            triangles += drawn;

            if self.settings.show_edges {
                pass.set_pipeline(&self.pipelines.edge);
                for draw in &self.draws {
                    let lod = &draw.lods[draw.lod];
                    let Some(edges) = &lod.edges else { continue };
                    pass.set_vertex_buffer(0, edges.slice(..));
                    pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
                    pass.draw(0..lod.edge_points, draw.instances.clone());
                    draw_calls += 1;
                }
            }

            if !grid.is_empty() {
                pass.set_pipeline(&self.pipelines.grid);
                pass.set_vertex_buffer(0, self.grid_buffer.slice(..));
                pass.draw(0..grid.len() as u32, 0..1);
                draw_calls += 1;
            }
            // Last, so that they blend over what is behind them.
            if self.settings.quads_tint_solids {
                draw_calls += self.quads.draw_fill(&mut pass);
            }
            draw_calls += self.quads.draw_outline(&mut pass);
        }
        queue.submit([encoder.finish()]);

        self.stats = FrameStats {
            instances_total: scene.instances.len(),
            instances_drawn: instances.len(),
            triangles_drawn: triangles,
            draw_calls,
            cpu_ms: start.elapsed().as_secs_f64() * 1e3,
        };
        &self.targets.color_view
    }

    /// The `pick_id` under a pixel of the last rendered frame, or `None` for
    /// empty space (id 0) and positions outside the target.
    pub fn pick(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        x: u32,
        y: u32,
    ) -> Result<Option<u32>, RenderError> {
        let [width, height] = self.targets.size;
        if x >= width || y >= height {
            return Ok(None);
        }
        let t = &self.targets;
        let buffer = readback_buffer(device, u64::from(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT));
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("mf-render pick"),
        });
        {
            let mut pass = begin_pass(
                &mut encoder,
                &t.pick_view,
                None,
                wgpu::Color::TRANSPARENT,
                &t.pick_depth_view,
            );
            // Only the pixel that is read back needs to be shaded.
            pass.set_scissor_rect(x, y, 1, 1);
            pass.set_bind_group(0, &self.bind_group, &[]);
            self.quads.pick(&mut pass);
            pass.set_pipeline(&self.pipelines.pick);
            self.draw_faces(&mut pass);
        }
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &t.pick,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: None,
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        queue.submit([encoder.finish()]);
        let data = read_buffer(device, &buffer)?;
        let id = data
            .first_chunk::<4>()
            .map_or(0, |b| u32::from_le_bytes(*b));
        Ok((id != 0).then_some(id))
    }

    /// Copies the colour target to memory: tightly packed RGBA rows, top first.
    pub fn read_rgba(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<Vec<u8>, RenderError> {
        let [width, height] = self.targets.size;
        let row = width * 4;
        let padded = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = readback_buffer(device, u64::from(padded) * u64::from(height));
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("mf-render readback"),
        });
        encoder.copy_texture_to_buffer(
            self.targets.color.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: None,
                },
            },
            self.targets.color.size(),
        );
        queue.submit([encoder.finish()]);
        let data = read_buffer(device, &buffer)?;
        Ok(data
            .chunks_exact(padded as usize)
            .flat_map(|r| &r[..row as usize])
            .copied()
            .collect())
    }

    fn draw_faces(&self, pass: &mut wgpu::RenderPass<'_>) -> (u32, u64) {
        let (mut calls, mut triangles) = (0, 0);
        for draw in &self.draws {
            let lod = &draw.lods[draw.lod];
            let (Some(vertices), Some(indices)) = (&lod.vertices, &lod.indices) else {
                continue;
            };
            pass.set_vertex_buffer(0, vertices.slice(..));
            pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
            pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..lod.index_count, 0, draw.instances.clone());
            calls += 1;
            triangles += u64::from(lod.index_count / 3) * draw.instances.len() as u64;
        }
        (calls, triangles)
    }

    /// Culls, chooses levels of detail, uploads missing meshes, fills the draw
    /// list and returns the instance data grouped by (shape, level) together
    /// with the depth range of what is visible.
    fn prepare_draws(
        &mut self,
        device: &wgpu::Device,
        scene: &Scene,
        camera: &Camera,
        aspect: f64,
    ) -> (Vec<GpuInstance>, Option<(f64, f64)>) {
        self.meshes.retain(|&id, _| scene.contains_shape(id));

        let frustum = Frustum::new(camera, aspect);
        let height = f64::from(self.targets.size[1]);
        let settings = &self.settings;
        let classify = |instance: &Instance| -> Option<usize> {
            if !instance.style.visible {
                return None;
            }
            let shape = scene.slots[instance.slot as usize].as_ref()?;
            visible_lod(
                camera,
                &frustum,
                instance.world.center() - camera.eye,
                instance.world.half_extent(),
                height,
                settings.min_pixel_size,
                &settings.lod_pixel_thresholds,
                shape.lods.len(),
            )
        };
        let levels: Vec<Option<usize>> =
            if scene.instances.len() >= settings.parallel_cull_threshold {
                scene.instances.par_iter().map(classify).collect()
            } else {
                scene.instances.iter().map(classify).collect()
            };

        // Counting sort by (shape, level).
        let mut base = Vec::with_capacity(scene.slots.len());
        let mut groups = 0;
        for slot in &scene.slots {
            base.push(groups);
            groups += slot.as_ref().map_or(0, |s| s.lods.len());
        }
        let mut counts = vec![0u32; groups];
        for (instance, level) in scene.instances.iter().zip(&levels) {
            if let Some(level) = level {
                counts[base[instance.slot as usize] + level] += 1;
            }
        }
        let mut next = Vec::with_capacity(groups);
        let mut total = 0;
        for &count in &counts {
            next.push(total);
            total += count;
        }

        self.draws.clear();
        let mut group = 0;
        for shape in scene.slots.iter().flatten() {
            for lod in 0..shape.lods.len() {
                if counts[group] > 0 {
                    let lods = self
                        .meshes
                        .entry(shape.id)
                        .or_insert_with(|| Arc::new(upload(device, &shape.lods)));
                    self.draws.push(Draw {
                        lods: Arc::clone(lods),
                        lod,
                        instances: next[group]..next[group] + counts[group],
                    });
                }
                group += 1;
            }
        }

        let forward = camera.forward();
        let mut out = vec![GpuInstance::zeroed(); total as usize];
        let mut range = None;
        for (instance, level) in scene.instances.iter().zip(&levels) {
            let Some(level) = level else { continue };
            let slot = &mut next[base[instance.slot as usize] + level];
            out[*slot as usize] = gpu_instance(instance, camera.eye);
            *slot += 1;
            if camera.projection == Projection::Parallel {
                range = merge_range(
                    range,
                    Some(depth_range(instance.world, camera.eye, forward)),
                );
            }
        }
        (out, range)
    }

    fn uniform_data(
        &self,
        camera: &Camera,
        aspect: f64,
        depth_range: Option<(f64, f64)>,
    ) -> Uniforms {
        let s = &self.settings;
        let (near, far) = depth_range.unwrap_or((0.0, camera.distance * 2.0));
        // A little slack so biased edges and flat scenes are not clipped.
        let slack = (far - near) * 0.01 + camera.view_height() * 0.01;
        let projection = camera.projection_matrix_clipped(aspect, near - slack, far + slack);
        let view_proj = Mat4::from_cols_array_2d(
            &(projection * camera.view_rotation())
                .to_cols_array_2d()
                .map(|c| c.map(|v| v as f32)),
        );
        let [light0, light1] = s.lights.map(|l| {
            let d = (camera.orientation * l.direction).normalize_or_zero();
            [d.x as f32, d.y as f32, d.z as f32, l.intensity]
        });
        let f = camera.forward().as_vec3();
        let parallel = match camera.projection {
            Projection::Perspective => 0.0,
            Projection::Parallel => 1.0,
        };
        let (top, bottom) = match s.background {
            Background::Solid(c) => (c, c),
            Background::Gradient { top, bottom } => (top, bottom),
        };
        Uniforms {
            view_proj: view_proj.to_cols_array_2d(),
            light0,
            light1,
            forward: [f.x, f.y, f.z, parallel],
            params: [
                s.ambient,
                s.selection_tint,
                s.highlight_tint,
                s.edge_depth_bias,
            ],
            selection: linear(s.selection_color),
            highlight: linear(s.highlight_color),
            edge: linear(s.edge_color),
            background_top: linear(top),
            background_bottom: linear(bottom),
            extra: [camera.view_height() as f32, 0.0, 0.0, 0.0],
        }
    }

    fn grid_vertices(&self, camera: &Camera) -> (Vec<Vertex>, Option<(f64, f64)>) {
        let g = &self.settings.grid;
        if !g.visible || g.half_lines == 0 {
            return (Vec::new(), None);
        }
        let half = i64::from(g.half_lines.min(10_000));
        let extent = half as f64 * g.spacing;
        let rel = |x: f64, y: f64| (DVec3::new(x, y, g.height) - camera.eye).as_vec3();
        let mut out = Vec::new();
        for i in -half..=half {
            let offset = i as f64 * g.spacing;
            let major = g.major_every != 0 && i % i64::from(g.major_every) == 0;
            let plain = if major { g.major_color } else { g.color };
            let ends = [
                // Parallel to X; the middle one is the X axis.
                (rel(-extent, offset), rel(extent, offset), g.x_axis_color),
                (rel(offset, -extent), rel(offset, extent), g.y_axis_color),
            ];
            for (a, b, axis) in ends {
                let [r, gr, bl, _] = linear(if i == 0 { axis } else { plain });
                out.extend([a, b].map(|p: Vec3| Vertex {
                    position: p.to_array(),
                    extra: [r, gr, bl],
                }));
            }
        }
        let area = Bounds::new(
            DVec3::new(-extent, -extent, g.height),
            DVec3::new(extent, extent, g.height),
        );
        (out, Some(depth_range(area, camera.eye, camera.forward())))
    }
}

fn quad_pass(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    samples: u32,
) -> QuadPass {
    let targets = QuadTargets {
        color: COLOR_FORMAT,
        pick: PICK_FORMAT,
        depth: DEPTH_FORMAT,
        samples,
    };
    QuadPass::new(device, shader, layout, &targets)
}

fn depth_range(bounds: Bounds, eye: DVec3, forward: DVec3) -> (f64, f64) {
    let center = (bounds.center() - eye).dot(forward);
    let radius = bounds.half_extent().dot(forward.abs());
    (center - radius, center + radius)
}

fn merge_range(a: Option<(f64, f64)>, b: Option<(f64, f64)>) -> Option<(f64, f64)> {
    match (a, b) {
        (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.max(b.1))),
        (a, b) => a.or(b),
    }
}

fn gpu_instance(instance: &Instance, eye: DVec3) -> GpuInstance {
    let m = instance.transform;
    let t = m.w_axis.truncate() - eye;
    let style = instance.style;
    GpuInstance {
        rows: std::array::from_fn(|i| {
            [
                m.x_axis[i] as f32,
                m.y_axis[i] as f32,
                m.z_axis[i] as f32,
                t[i] as f32,
            ]
        }),
        color: style.color,
        ids: [
            style.pick_id,
            u32::from(style.selected) | (u32::from(style.highlighted) << 1),
        ],
    }
}

/// sRGB to linear, as an opaque RGBA value.
fn linear(c: [f32; 3]) -> [f32; 4] {
    let [r, g, b] = c.map(|v| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    [r, g, b, 1.0]
}

fn supported_samples(requested: u32) -> u32 {
    let used = if requested <= 1 { 1 } else { 4 };
    if requested != used {
        log::warn!("sample count {requested} is not supported, using {used}");
    }
    used
}

fn upload(device: &wgpu::Device, lods: &[MeshData]) -> Vec<GpuLod> {
    let max = device.limits().max_buffer_size;
    let buffer = |contents: &[u8], usage| {
        if contents.len() as u64 > max {
            log::warn!(
                "mesh buffer of {} bytes exceeds the device limit of {max}; not drawn",
                contents.len()
            );
            return None;
        }
        (!contents.is_empty()).then(|| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("mf-render mesh"),
                contents,
                usage,
            })
        })
    };
    lods.iter()
        .map(|mesh| {
            let vertices: Vec<Vertex> = mesh
                .positions
                .iter()
                .zip(&mesh.normals)
                .map(|(&position, &extra)| Vertex { position, extra })
                .collect();
            GpuLod {
                vertices: buffer(bytemuck::cast_slice(&vertices), wgpu::BufferUsages::VERTEX),
                indices: buffer(
                    bytemuck::cast_slice(&mesh.indices),
                    wgpu::BufferUsages::INDEX,
                ),
                index_count: mesh.indices.len() as u32,
                edges: buffer(
                    bytemuck::cast_slice(&mesh.edge_lines),
                    wgpu::BufferUsages::VERTEX,
                ),
                edge_points: mesh.edge_lines.len() as u32,
            }
        })
        .collect()
}

fn vertex_buffer(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn write_growing(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    buffer: &mut wgpu::Buffer,
    label: &str,
    data: &[u8],
) {
    let needed = data.len() as u64;
    if needed > buffer.size() {
        let size = needed
            .next_power_of_two()
            .min(device.limits().max_buffer_size)
            .max(needed);
        *buffer = vertex_buffer(device, label, size);
    }
    if needed > 0 {
        queue.write_buffer(buffer, 0, data);
    }
}

fn readback_buffer(device: &wgpu::Device, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("mf-render readback"),
        size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    })
}

fn read_buffer(device: &wgpu::Device, buffer: &wgpu::Buffer) -> Result<Vec<u8>, RenderError> {
    let (sender, receiver) = mpsc::channel();
    buffer.map_async(wgpu::MapMode::Read, .., move |result| {
        // The receiver only disappears if this function has already returned.
        let _ = sender.send(result);
    });
    device.poll(wgpu::PollType::wait_indefinitely())?;
    receiver.recv().map_err(|_| RenderError::ReadbackLost)??;
    let data = buffer.get_mapped_range(..)?.to_vec();
    buffer.unmap();
    Ok(data)
}

fn begin_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    resolve_target: Option<&wgpu::TextureView>,
    clear: wgpu::Color,
    depth: &wgpu::TextureView,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("mf-render"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(clear),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: depth,
            depth_ops: Some(wgpu::Operations {
                // Reversed depth: 0 is farthest.
                load: wgpu::LoadOp::Clear(0.0),
                store: wgpu::StoreOp::Discard,
            }),
            stencil_ops: None,
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

fn create_targets(device: &wgpu::Device, size: [u32; 2], sample_count: u32) -> Targets {
    let max = device.limits().max_texture_dimension_2d;
    let size = [size[0].clamp(1, max), size[1].clamp(1, max)];
    let texture = |label, format, samples, usage, view_formats: &[wgpu::TextureFormat]| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats,
        })
    };
    let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
    let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
    let color = texture(
        "mf-render color",
        COLOR_FORMAT,
        1,
        attachment | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        &[GAMMA_FORMAT],
    );
    let pick = texture(
        "mf-render pick",
        PICK_FORMAT,
        1,
        attachment | wgpu::TextureUsages::COPY_SRC,
        &[],
    );
    let msaa_view = (sample_count > 1).then(|| {
        view(&texture(
            "mf-render msaa",
            COLOR_FORMAT,
            sample_count,
            attachment,
            &[],
        ))
    });
    Targets {
        size,
        color_view: view(&color),
        msaa_view,
        depth_view: view(&texture(
            "mf-render depth",
            DEPTH_FORMAT,
            sample_count,
            attachment,
            &[],
        )),
        pick_view: view(&pick),
        pick_depth_view: view(&texture(
            "mf-render pick depth",
            DEPTH_FORMAT,
            1,
            attachment,
            &[],
        )),
        gamma_view: color.create_view(&wgpu::TextureViewDescriptor {
            format: Some(GAMMA_FORMAT),
            ..Default::default()
        }),
        color,
        pick,
    }
}

fn create_pipelines(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    sample_count: u32,
) -> Pipelines {
    const VERTEX: [wgpu::VertexAttribute; 2] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];
    const POSITION: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![0 => Float32x3];
    const INSTANCE: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
        2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Uint32x2
    ];
    fn buffer<T>(
        step_mode: wgpu::VertexStepMode,
        attributes: &[wgpu::VertexAttribute],
    ) -> Option<wgpu::VertexBufferLayout<'_>> {
        Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<T>() as u64,
            step_mode,
            attributes,
        })
    }
    use wgpu::VertexStepMode::{Instance as PerInstance, Vertex as PerVertex};
    let mesh = [
        buffer::<Vertex>(PerVertex, &VERTEX),
        buffer::<GpuInstance>(PerInstance, &INSTANCE),
    ];
    let edge = [
        buffer::<[f32; 3]>(PerVertex, &POSITION),
        buffer::<GpuInstance>(PerInstance, &INSTANCE),
    ];
    let grid = [buffer::<Vertex>(PerVertex, &VERTEX)];

    let pipeline = |label: &str,
                    vs: &str,
                    fs: &str,
                    buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
                    topology,
                    format: wgpu::TextureFormat,
                    samples: u32,
                    depth_write: bool,
                    compare| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some(vs),
                compilation_options: Default::default(),
                buffers,
            },
            // No back-face culling: open shells must be visible from both sides.
            primitive: wgpu::PrimitiveState {
                topology,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(depth_write),
                depth_compare: Some(compare),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: samples,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some(fs),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    use wgpu::CompareFunction::{Always, Greater, GreaterEqual};
    use wgpu::PrimitiveTopology::{LineList, TriangleList};
    Pipelines {
        background: pipeline(
            "mf-render background",
            "vs_background",
            "fs_background",
            &[],
            TriangleList,
            COLOR_FORMAT,
            sample_count,
            false,
            Always,
        ),
        face: pipeline(
            "mf-render faces",
            "vs_face",
            "fs_face",
            &mesh,
            TriangleList,
            COLOR_FORMAT,
            sample_count,
            true,
            Greater,
        ),
        edge: pipeline(
            "mf-render edges",
            "vs_edge",
            "fs_line",
            &edge,
            LineList,
            COLOR_FORMAT,
            sample_count,
            false,
            GreaterEqual,
        ),
        grid: pipeline(
            "mf-render grid",
            "vs_grid",
            "fs_line",
            &grid,
            LineList,
            COLOR_FORMAT,
            sample_count,
            false,
            Greater,
        ),
        pick: pipeline(
            "mf-render pick",
            "vs_face",
            "fs_pick",
            &mesh,
            TriangleList,
            PICK_FORMAT,
            1,
            true,
            Greater,
        ),
    }
}
