//! 10,000 instances of 100 shapes rendered headlessly.
//! `cargo run -p mf-render --release --example stress`
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "shared/boxes.rs"]
mod boxes;

use std::time::Instant;

use glam::{DMat4, DVec2, DVec3};
use mf_render::{Camera, InstanceStyle, RenderSettings, Renderer, Scene};

const SHAPES: usize = 100;
const SIDE: usize = 100;
const FRAMES: u32 = 50;
const SIZE: [u32; 2] = [1920, 1080];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (device, queue, info) = mf_render::headless_device_with_info()?;
    let settings = RenderSettings {
        size: SIZE,
        ..RenderSettings::default()
    };
    let mut renderer = Renderer::new(&device, &queue, settings);

    let mut scene = Scene::new();
    let shapes: Vec<_> = (0..SHAPES)
        .map(|n| {
            let (a, b) = (3.0 + (n % 10) as f32 * 0.35, 3.0 + (n / 10) as f32 * 0.35);
            let height = 3.0 + (n % 7) as f32;
            let (coarse, mut bounds) = boxes::box_mesh([-a, -b, 0.0], [a, b, height]);
            // The fine level adds a boss on top.
            let mut fine = coarse.clone();
            boxes::add_box(
                &mut fine,
                [-a * 0.5, -b * 0.5, height],
                [a * 0.5, b * 0.5, height + 2.5],
            );
            bounds.max.z += 2.5;
            scene.add_shape(vec![fine, coarse], bounds)
        })
        .collect();
    for i in 0..SIDE * SIDE {
        let (x, y) = (i % SIDE, i / SIDE);
        let hue = (x / 10 + y / 10) % 5;
        let color = [
            [0.55, 0.62, 0.72, 1.0],
            [0.24, 0.52, 0.95, 1.0],
            [0.30, 0.70, 0.62, 1.0],
            [0.78, 0.62, 0.30, 1.0],
            [0.66, 0.46, 0.76, 1.0],
        ][hue];
        scene.add_instance(
            shapes[(x * 7 + y * 13) % SHAPES],
            DMat4::from_translation(DVec3::new(x as f64 * 18.0, y as f64 * 18.0, 0.0)),
            InstanceStyle {
                color,
                pick_id: i as u32 + 1,
                ..InstanceStyle::default()
            },
        );
    }

    let mut camera = Camera {
        fit_margin: 1.0,
        ..Camera::default()
    };
    let bounds = scene.bounds().ok_or("empty scene")?;
    camera.fit(bounds, f64::from(SIZE[0]) / f64::from(SIZE[1]));

    // Warm-up: the first frame uploads the meshes.
    renderer.render(&device, &queue, &scene, &camera);
    device.poll(wgpu::PollType::wait_indefinitely())?;

    let mut cpu_ms = 0.0;
    let start = Instant::now();
    for _ in 0..FRAMES {
        renderer.render(&device, &queue, &scene, &camera);
        device.poll(wgpu::PollType::wait_indefinitely())?;
        cpu_ms += renderer.stats().cpu_ms;
    }
    let frame_ms = start.elapsed().as_secs_f64() * 1e3 / f64::from(FRAMES);

    let pick_start = Instant::now();
    let picked = renderer.pick(&device, &queue, SIZE[0] / 2, SIZE[1] / 2)?;
    let pick_ms = pick_start.elapsed().as_secs_f64() * 1e3;

    println!(
        "adapter: {} ({:?}, {:?})",
        info.name, info.device_type, info.backend
    );
    println!(
        "average cpu_ms {:.3}, average frame {frame_ms:.3} ms, pick {pick_ms:.3} ms ({picked:?})",
        cpu_ms / f64::from(FRAMES)
    );
    println!("{:?}", renderer.stats());

    // The picture is taken closer in, so single boxes and their edges are legible.
    camera.zoom(0.22, DVec2::new(960.0, 540.0), DVec2::new(1920.0, 1080.0));
    renderer.render(&device, &queue, &scene, &camera);
    println!("close-up {:?}", renderer.stats());
    let pixels = renderer.read_rgba(&device, &queue)?;
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/mf-render-stress.png");
    image::save_buffer(&path, &pixels, SIZE[0], SIZE[1], image::ColorType::Rgba8)?;
    println!("wrote {}", path.display());
    Ok(())
}
