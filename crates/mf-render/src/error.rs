/// Errors reported by the renderer.
#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    /// Neither a hardware nor a software adapter is available.
    #[error("no graphics adapter is available: {0}")]
    NoAdapter(#[source] wgpu::RequestAdapterError),
    /// The adapter refused to create a device.
    #[error("could not create a graphics device: {0}")]
    Device(#[from] wgpu::RequestDeviceError),
    /// Waiting for the GPU failed.
    #[error("waiting for the GPU failed: {0}")]
    Poll(#[from] wgpu::PollError),
    /// Mapping a readback buffer failed.
    #[error("could not map a readback buffer: {0}")]
    Map(#[from] wgpu::BufferAsyncError),
    /// A mapped range could not be accessed.
    #[error("could not access a mapped buffer: {0}")]
    MapRange(#[from] wgpu::MapRangeError),
    /// The GPU finished without reporting the result of a buffer mapping.
    #[error("the GPU did not report the result of a readback")]
    ReadbackLost,
}
