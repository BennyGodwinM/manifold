//! Render targets and pipelines.

use super::*;

pub(super) fn quad_pass(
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

pub(super) fn create_targets(device: &wgpu::Device, size: [u32; 2], sample_count: u32) -> Targets {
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

pub(super) fn create_pipelines(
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
