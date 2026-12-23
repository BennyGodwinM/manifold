//! Headless GPU tests. They skip when the machine has no adapter at all, or
//! when the environment variable `MF_GPU_TESTS` is `off` (for machines whose
//! driver crashes the process, which no test can catch).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../examples/shared/boxes.rs"]
mod boxes;

use glam::{DMat4, DVec3};
use mf_render::{
    Background, Bounds, Camera, InstanceStyle, Projection, RenderError, RenderSettings, Renderer,
    Scene,
};

const W: u32 = 200;
const H: u32 = 160;

fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
    if std::env::var_os("MF_GPU_TESTS").is_some_and(|v| v.eq_ignore_ascii_case("off")) {
        println!("SKIPPED GPU test: MF_GPU_TESTS=off");
        return None;
    }
    match mf_render::headless_device_with_info() {
        Ok((device, queue, info)) => {
            println!(
                "adapter: {} ({:?}, {:?})",
                info.name, info.device_type, info.backend
            );
            Some((device, queue))
        }
        Err(e @ RenderError::NoAdapter(_)) => {
            println!("SKIPPED GPU test: {e}");
            None
        }
        Err(e) => panic!("device creation failed: {e}"),
    }
}

fn cube_scene(offset: DVec3) -> (Scene, Camera) {
    let mut scene = Scene::new();
    let (mesh, bounds) = boxes::box_mesh([-10.0; 3], [10.0; 3]);
    let shape = scene.add_shape(vec![mesh], bounds);
    scene.add_instance(
        shape,
        DMat4::from_translation(offset),
        InstanceStyle {
            pick_id: 42,
            ..InstanceStyle::default()
        },
    );
    let mut camera = Camera {
        fit_margin: 1.6,
        ..Camera::default()
    };
    camera.fit(
        Bounds::new(offset - DVec3::splat(10.0), offset + DVec3::splat(10.0)),
        f64::from(W) / f64::from(H),
    );
    (scene, camera)
}

fn renderer(device: &wgpu::Device, queue: &wgpu::Queue) -> Renderer {
    let settings = RenderSettings {
        size: [W, H],
        ..RenderSettings::default()
    };
    Renderer::new(device, queue, settings)
}

fn pixel(image: &[u8], x: u32, y: u32) -> [u8; 3] {
    let i = ((y * W + x) * 4) as usize;
    [image[i], image[i + 1], image[i + 2]]
}

#[test]
fn cube_is_drawn_and_picked() {
    let Some((device, queue)) = device() else {
        return;
    };
    let mut renderer = renderer(&device, &queue);
    let (scene, mut camera) = cube_scene(DVec3::ZERO);
    assert_eq!(renderer.pick(&device, &queue, W / 2, H / 2).unwrap(), None);
    for projection in [Projection::Perspective, Projection::Parallel] {
        camera.projection = projection;
        renderer.render(&device, &queue, &scene, &camera);
        let image = renderer.read_rgba(&device, &queue).unwrap();
        assert_eq!(image.len(), (W * H * 4) as usize);
        assert_ne!(
            pixel(&image, W / 2 + 7, H / 2 + 5),
            [0; 3],
            "{projection:?}"
        );
        assert_eq!(pixel(&image, 0, 0), [0; 3]);
        assert_eq!(
            renderer.pick(&device, &queue, W / 2, H / 2).unwrap(),
            Some(42)
        );
        assert_eq!(renderer.pick(&device, &queue, 1, 1).unwrap(), None);
        assert_eq!(renderer.pick(&device, &queue, W, H).unwrap(), None);
        let stats = renderer.stats();
        assert_eq!((stats.instances_drawn, stats.triangles_drawn), (1, 12));
        assert_eq!(stats.draw_calls, 2);
    }
}

#[test]
fn far_from_origin_looks_the_same() {
    let Some((device, queue)) = device() else {
        return;
    };
    let mut renderer = renderer(&device, &queue);
    let mut images = Vec::new();
    for offset in [DVec3::ZERO, DVec3::new(1e7, -1e7, 1e7)] {
        let (scene, camera) = cube_scene(offset);
        renderer.render(&device, &queue, &scene, &camera);
        images.push(renderer.read_rgba(&device, &queue).unwrap());
    }
    let different = images[0]
        .iter()
        .zip(&images[1])
        .filter(|(a, b)| a.abs_diff(**b) > 3)
        .count();
    assert!(
        different < images[0].len() / 1000,
        "{different} bytes differ"
    );
}

#[test]
fn styles_grid_gradient_and_hiding() {
    let Some((device, queue)) = device() else {
        return;
    };
    let mut renderer = renderer(&device, &queue);
    let (mut scene, camera) = cube_scene(DVec3::ZERO);
    let mut settings = renderer.settings().clone();
    settings.sample_count = 1;
    settings.background = Background::Gradient {
        top: [0.0, 0.0, 0.4],
        bottom: [0.0; 3],
    };
    settings.grid.visible = true;
    renderer.set_settings(&device, settings);
    renderer.render(&device, &queue, &scene, &camera);
    let image = renderer.read_rgba(&device, &queue).unwrap();
    assert!(pixel(&image, 0, 0)[2] > pixel(&image, 0, H - 1)[2]);

    // Hidden instances are neither drawn nor picked.
    let shape_bounds = scene.bounds().unwrap();
    let (mesh, bounds) = boxes::box_mesh([-1.0; 3], [1.0; 3]);
    let extra = scene.add_shape(vec![mesh], bounds);
    let hidden = InstanceStyle {
        visible: false,
        ..InstanceStyle::default()
    };
    scene.add_instance(extra, DMat4::IDENTITY, hidden);
    assert_eq!(scene.bounds(), Some(shape_bounds));
    renderer.render(&device, &queue, &scene, &camera);
    assert_eq!(renderer.stats().instances_drawn, 1);

    scene.clear();
    renderer.resize(&device, 64, 64);
    renderer.render(&device, &queue, &scene, &camera);
    assert_eq!(renderer.stats().instances_total, 0);
    assert_eq!(renderer.pick(&device, &queue, 32, 32).unwrap(), None);
}
