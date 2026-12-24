use mf_diag::msg;

/// Errors reported by the renderer.
#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    /// Neither a hardware nor a software adapter is available.
    #[error("{}", msg!("render.no_adapter", reason = .0.to_string()))]
    NoAdapter(#[source] wgpu::RequestAdapterError),
    /// The adapter refused to create a device.
    #[error("{}", msg!("render.device", reason = .0.to_string()))]
    Device(#[from] wgpu::RequestDeviceError),
    /// Waiting for the GPU failed.
    #[error("{}", msg!("render.poll", reason = .0.to_string()))]
    Poll(#[from] wgpu::PollError),
    /// Mapping a readback buffer failed.
    #[error("{}", msg!("render.map", reason = .0.to_string()))]
    Map(#[from] wgpu::BufferAsyncError),
    /// A mapped range could not be accessed.
    #[error("{}", msg!("render.map_range", reason = .0.to_string()))]
    MapRange(#[from] wgpu::MapRangeError),
    /// The GPU finished without reporting the result of a buffer mapping.
    #[error("{}", msg!("render.readback_lost"))]
    ReadbackLost,
}
