//! Translucent outlined quadrilaterals, such as reference planes: depth-tested
//! against the model, optionally never tinting it (see
//! [`crate::RenderSettings::quads_tint_solids`]), and picked only where no
//! solid is under the pointer.

use bytemuck::{Pod, Zeroable};
use glam::DVec3;

/// One quadrilateral in world coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quad {
    /// Corners in order around the outline.
    pub corners: [DVec3; 4],
    /// sRGB colour and opacity of the inside.
    pub fill: [f32; 4],
    /// sRGB colour of the outline.
    pub line: [f32; 3],
    /// Value reported by picking; 0 means "not pickable".
    pub pick_id: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct QuadVertex {
    position: [f32; 3],
    color: [f32; 4],
    id: u32,
}

/// Pipelines and the vertex buffer of the quads of the last frame.
pub(crate) struct QuadPass {
    fill: wgpu::RenderPipeline,
    line: wgpu::RenderPipeline,
    pick: wgpu::RenderPipeline,
    buffer: Option<wgpu::Buffer>,
    /// Fill vertices; the outline vertices follow them.
    filled: u32,
    total: u32,
}

/// What the pipelines must agree with.
pub(crate) struct QuadTargets {
    pub color: wgpu::TextureFormat,
    pub pick: wgpu::TextureFormat,
    pub depth: wgpu::TextureFormat,
    pub samples: u32,
}

fn to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// Fill vertices followed by outline vertices, relative to the eye.
fn vertices(quads: &[Quad], eye: DVec3) -> (Vec<QuadVertex>, u32) {
    let vertex = |quad: &Quad, corner: usize, color: [f32; 4]| QuadVertex {
        position: (quad.corners[corner] - eye).as_vec3().to_array(),
        color,
        id: quad.pick_id,
    };
    let mut out = Vec::with_capacity(quads.len() * 14);
    for quad in quads {
        let [r, g, b] = [quad.fill[0], quad.fill[1], quad.fill[2]].map(to_linear);
        let color = [r, g, b, quad.fill[3]];
        out.extend([0, 1, 2, 0, 2, 3].map(|c| vertex(quad, c, color)));
    }
    let filled = out.len() as u32;
    for quad in quads {
        let [r, g, b] = quad.line.map(to_linear);
        out.extend([0, 1, 1, 2, 2, 3, 3, 0].map(|c| vertex(quad, c, [r, g, b, 1.0])));
    }
    (out, filled)
}

impl QuadPass {
    pub(crate) fn new(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        layout: &wgpu::PipelineLayout,
        targets: &QuadTargets,
    ) -> Self {
        const ATTRIBUTES: [wgpu::VertexAttribute; 3] =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4, 2 => Uint32];
        let pipeline = |label, vs, fs, topology, format, samples, blend, compare| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<QuadVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &ATTRIBUTES,
                    })],
                },
                primitive: wgpu::PrimitiveState {
                    topology,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: targets.depth,
                    depth_write_enabled: Some(false),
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
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        use wgpu::CompareFunction::{Always, Greater, GreaterEqual};
        use wgpu::PrimitiveTopology::{LineList, TriangleList};
        let blend = Some(wgpu::BlendState::ALPHA_BLENDING);
        Self {
            fill: pipeline(
                "mf-render quads",
                "vs_quad",
                "fs_quad",
                TriangleList,
                targets.color,
                targets.samples,
                blend,
                Greater,
            ),
            line: pipeline(
                "mf-render quad outlines",
                "vs_quad",
                "fs_quad",
                LineList,
                targets.color,
                targets.samples,
                blend,
                GreaterEqual,
            ),
            pick: pipeline(
                "mf-render quad pick",
                "vs_quad",
                "fs_quad_pick",
                TriangleList,
                targets.pick,
                1,
                None,
                Always,
            ),
            buffer: None,
            filled: 0,
            total: 0,
        }
    }

    pub(crate) fn prepare(&mut self, device: &wgpu::Device, quads: &[Quad], eye: DVec3) {
        use wgpu::util::DeviceExt;
        let (data, filled) = vertices(quads, eye);
        self.filled = filled;
        self.total = data.len() as u32;
        self.buffer = (!data.is_empty()).then(|| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("mf-render quads"),
                contents: bytemuck::cast_slice(&data),
                usage: wgpu::BufferUsages::VERTEX,
            })
        });
    }

    /// Draws the insides into the colour pass; returns the number of draw
    /// calls.
    pub(crate) fn draw_fill(&self, pass: &mut wgpu::RenderPass<'_>) -> u32 {
        let Some(buffer) = &self.buffer else { return 0 };
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.set_pipeline(&self.fill);
        pass.draw(0..self.filled, 0..1);
        1
    }

    /// Draws the outlines into the colour pass; returns the number of draw
    /// calls.
    pub(crate) fn draw_outline(&self, pass: &mut wgpu::RenderPass<'_>) -> u32 {
        let Some(buffer) = &self.buffer else { return 0 };
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.set_pipeline(&self.line);
        pass.draw(self.filled..self.total, 0..1);
        1
    }

    /// Draws into the pick pass. Call before the solids, which then win.
    pub(crate) fn pick(&self, pass: &mut wgpu::RenderPass<'_>) {
        let Some(buffer) = &self.buffer else { return };
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.set_pipeline(&self.pick);
        pass.draw(0..self.filled, 0..1);
    }
}
