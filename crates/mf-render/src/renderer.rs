use gpu::*;
use math::*;
use pipelines::*;
mod frame;
mod gpu;
mod math;
mod pipelines;
mod prepare;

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
}
