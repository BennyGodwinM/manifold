//! The renderer and the egui texture that shows its picture.

use egui::TextureId;
use mf_render::{Camera, FrameStats, RenderSettings, Renderer, Scene};

/// Where egui keeps textures; implemented by egui-wgpu, and by tests.
pub trait TextureHost {
    fn register(&mut self, device: &wgpu::Device, view: &wgpu::TextureView) -> TextureId;
    fn update(&mut self, device: &wgpu::Device, view: &wgpu::TextureView, id: TextureId);
    fn free(&mut self, id: TextureId);
}

impl TextureHost for eframe::egui_wgpu::RenderState {
    fn register(&mut self, device: &wgpu::Device, view: &wgpu::TextureView) -> TextureId {
        self.renderer
            .write()
            .register_native_texture(device, view, wgpu::FilterMode::Linear)
    }

    fn update(&mut self, device: &wgpu::Device, view: &wgpu::TextureView, id: TextureId) {
        self.renderer.write().update_egui_texture_from_wgpu_texture(
            device,
            view,
            wgpu::FilterMode::Linear,
            id,
        );
    }

    fn free(&mut self, id: TextureId) {
        self.renderer.write().free_texture(&id);
    }
}

pub struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    host: Box<dyn TextureHost>,
    renderer: Renderer,
    /// The texture id and the size it was registered with.
    texture: Option<(TextureId, [u32; 2])>,
}

impl Gpu {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, host: Box<dyn TextureHost>) -> Self {
        let renderer = Renderer::new(&device, &queue, RenderSettings::default());
        Self {
            device,
            queue,
            host,
            renderer,
            texture: None,
        }
    }

    pub fn from_render_state(state: &eframe::egui_wgpu::RenderState) -> Self {
        Self::new(
            state.device.clone(),
            state.queue.clone(),
            Box::new(state.clone()),
        )
    }

    /// Draw the scene at the size of `settings` and make egui see the result.
    pub fn render(&mut self, settings: RenderSettings, scene: &Scene, camera: &Camera) {
        let [width, height] = settings.size;
        self.renderer.set_settings(&self.device, settings);
        self.renderer.resize(&self.device, width, height);
        self.renderer
            .render(&self.device, &self.queue, scene, camera);
        let size = self.renderer.size();
        let view = self.renderer.gamma_view();
        // The target is a new texture after a resize or a change of samples.
        match &mut self.texture {
            Some((id, held)) => {
                self.host.update(&self.device, view, *id);
                *held = size;
            }
            None => {
                let id = self.host.register(&self.device, view);
                self.texture = Some((id, size));
            }
        }
    }

    pub fn texture(&self) -> Option<TextureId> {
        self.texture.map(|t| t.0)
    }

    pub fn stats(&self) -> FrameStats {
        self.renderer.stats()
    }

    /// A PNG of the last picture scaled to `width` pixels.
    pub fn capture(&self, width: u32) -> Option<Vec<u8>> {
        let [w, h] = self.renderer.size();
        if width == 0 || self.texture.is_none() {
            return None;
        }
        let pixels = self
            .renderer
            .read_rgba(&self.device, &self.queue)
            .map_err(|e| log::warn!("thumbnail: {e}"))
            .ok()?;
        let full = image::RgbaImage::from_raw(w, h, pixels)?;
        let width = width.min(w);
        let height = (u64::from(h) * u64::from(width) / u64::from(w.max(1))).max(1) as u32;
        let small = image::imageops::thumbnail(&full, width, height);
        let mut png = std::io::Cursor::new(Vec::new());
        small
            .write_to(&mut png, image::ImageFormat::Png)
            .map_err(|e| log::warn!("thumbnail: {e}"))
            .ok()?;
        Some(png.into_inner())
    }

    /// The pick id under a pixel of the last picture.
    pub fn pick(&self, pixel: [u32; 2]) -> Option<u32> {
        self.renderer
            .pick(&self.device, &self.queue, pixel[0], pixel[1])
            .unwrap_or_else(|e| {
                log::warn!("pick: {e}");
                None
            })
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        if let Some((id, _)) = self.texture.take() {
            self.host.free(id);
        }
    }
}
