//! Buffers, mesh upload, read-back and render passes.

use super::*;

pub(super) fn supported_samples(requested: u32) -> u32 {
    let used = if requested <= 1 { 1 } else { 4 };
    if requested != used {
        log::warn!("sample count {requested} is not supported, using {used}");
    }
    used
}

pub(super) fn upload(device: &wgpu::Device, lods: &[MeshData]) -> Vec<GpuLod> {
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

pub(super) fn vertex_buffer(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

pub(super) fn write_growing(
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

pub(super) fn readback_buffer(device: &wgpu::Device, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("mf-render readback"),
        size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    })
}

pub(super) fn read_buffer(
    device: &wgpu::Device,
    buffer: &wgpu::Buffer,
) -> Result<Vec<u8>, RenderError> {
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

pub(super) fn begin_pass<'a>(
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
