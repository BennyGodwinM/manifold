use crate::error::RenderError;

/// A device without any window. A hardware adapter is preferred; a software one
/// is used only when there is no other.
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
        let preferred = instance.request_adapter(&options).await.ok();
        // The driver's own choice can be a software one while another backend
        // offers hardware, so look through all of them before settling.
        let hardware = match preferred {
            Some(adapter) if is_hardware(&adapter) => Some(adapter),
            other => instance
                .enumerate_adapters(wgpu::Backends::all())
                .await
                .into_iter()
                .find(is_hardware)
                .or(other),
        };
        let adapter = match hardware {
            Some(adapter) => adapter,
            None => {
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

fn is_hardware(adapter: &wgpu::Adapter) -> bool {
    adapter.get_info().device_type != wgpu::DeviceType::Cpu
}
