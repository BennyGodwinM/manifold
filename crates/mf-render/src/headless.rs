use crate::error::RenderError;

/// A device without any window, on whatever adapter exists, software included.
pub fn headless_device() -> Result<(wgpu::Device, wgpu::Queue), RenderError> {
    headless_device_with_info().map(|(device, queue, _)| (device, queue))
}

/// [`headless_device`] that also says which adapter was chosen.
pub fn headless_device_with_info()
-> Result<(wgpu::Device, wgpu::Queue, wgpu::AdapterInfo), RenderError> {
    pollster::block_on(async {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let mut options = wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        };
        let adapter = match instance.request_adapter(&options).await {
            Ok(adapter) => adapter,
            Err(_) => {
                options.force_fallback_adapter = true;
                instance
                    .request_adapter(&options)
                    .await
                    .map_err(RenderError::NoAdapter)?
            }
        };
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("mf-render headless"),
                required_limits: adapter.limits(),
                ..Default::default()
            })
            .await?;
        Ok((device, queue, adapter.get_info()))
    })
}
