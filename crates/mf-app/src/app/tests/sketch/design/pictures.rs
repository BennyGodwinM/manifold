//! Writes the pictures of the Sketcher and Part Design guide pages into
//! `docs/assets/guide/`. The tests are ignored; run them with
//! `cargo test -p mf-app pictures -- --ignored --test-threads=1`.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use eframe::egui_wgpu;
use egui::{Event, Key, Modifiers, RawInput, Rect, TextureId};
use image::ImageEncoder;

use super::super::{at, screen};

use super::*;
use crate::test_dir::TestDir;
use crate::viewport::gpu::{Gpu, TextureHost};

struct Egui(Rc<RefCell<egui_wgpu::Renderer>>);

impl TextureHost for Egui {
    fn register(&mut self, device: &wgpu::Device, view: &wgpu::TextureView) -> TextureId {
        self.0
            .borrow_mut()
            .register_native_texture(device, view, wgpu::FilterMode::Linear)
    }
    fn update(&mut self, device: &wgpu::Device, view: &wgpu::TextureView, id: TextureId) {
        self.0.borrow_mut().update_egui_texture_from_wgpu_texture(
            device,
            view,
            wgpu::FilterMode::Linear,
            id,
        );
    }
    fn free(&mut self, id: TextureId) {
        self.0.borrow_mut().free_texture(&id);
    }
}

struct Studio {
    h: Harness,
    renderer: Rc<RefCell<egui_wgpu::Renderer>>,
    device: wgpu::Device,
    queue: wgpu::Queue,
}

const SIZE: [u32; 2] = [1600, 900];
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

impl Studio {
    fn new() -> Self {
        let turn = crate::app::tests::gpu_support::test_gpu().unwrap();
        let (device, queue) = (turn.device.clone(), turn.queue.clone());
        let renderer = egui_wgpu::Renderer::new(&device, FORMAT, Default::default());
        let renderer = Rc::new(RefCell::new(renderer));
        let host = Box::new(Egui(renderer.clone()));
        let gpu = Gpu::new(device.clone(), queue.clone(), host);
        let mut h = Harness::in_dir(TestDir::new(), Some(gpu));
        h.turn = Some(turn);
        Self {
            h,
            renderer,
            device,
            queue,
        }
    }

    /// Draws the window as it stands and saves the part `crop`
    /// (left, top, width, height) of it.
    fn save(&mut self, name: &str, crop: Option<[u32; 4]>) {
        // Fresh fonts, so that the whole glyph atlas is sent to the renderer.
        self.h.ctx.set_fonts(egui::FontDefinitions::default());
        self.h.app.font = None;
        let mut output = None;
        for _ in 0..16 {
            self.h.time += 0.05;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1600.0, 900.0))),
                time: Some(self.h.time),
                ..Default::default()
            };
            let app = &mut self.h.app;
            let mut frame = self.h.ctx.run_ui(input, |ui| app.draw(ui, None));
            let mut renderer = self.renderer.borrow_mut();
            for (id, delta) in &frame.textures_delta.set {
                for delta in delta {
                    renderer.update_texture(&self.device, &self.queue, *id, delta);
                }
            }
            frame.textures_delta.clear();
            drop(renderer);
            output = Some(frame);
        }
        let mut output = output.unwrap();
        let shapes = std::mem::take(&mut output.shapes);
        let jobs = self.h.ctx.tessellate(shapes, output.pixels_per_point);
        let pixels = self.render(&jobs, output.pixels_per_point);

        let full = image::RgbaImage::from_raw(SIZE[0], SIZE[1], pixels).unwrap();
        let [x, y, w, h] = crop.unwrap_or([0, 0, SIZE[0], SIZE[1]]);
        let part = image::imageops::crop_imm(&full, x, y, w, h).to_image();
        let rgb = image::DynamicImage::ImageRgba8(part).to_rgb8();
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/assets/guide");
        std::fs::create_dir_all(&dir).unwrap();
        let file = std::fs::File::create(dir.join(format!("{name}.png"))).unwrap();
        let encoder = image::codecs::png::PngEncoder::new_with_quality(
            file,
            image::codecs::png::CompressionType::Best,
            image::codecs::png::FilterType::Adaptive,
        );
        encoder
            .write_image(
                rgb.as_raw(),
                rgb.width(),
                rgb.height(),
                image::ExtendedColorType::Rgb8,
            )
            .unwrap();
    }

    fn render(&mut self, jobs: &[egui::ClippedPrimitive], pixels_per_point: f32) -> Vec<u8> {
        let [width, height] = SIZE;
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(width) * u64::from(height) * 4,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: SIZE,
            pixels_per_point,
        };
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let mut renderer = self.renderer.borrow_mut();
        renderer.update_buffers(&self.device, &self.queue, &mut encoder, jobs, &screen);
        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            renderer.render(&mut pass.forget_lifetime(), jobs, &screen);
        }
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: None,
                },
            },
            size,
        );
        self.queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        slice.get_mapped_range().unwrap().to_vec()
    }
}

fn iso(h: &mut Harness) {
    h.run("view.iso", json!({}));
    h.run("view.fit_all", json!({}));
    h.wait();
}

fn view(h: &mut Harness, name: &str) {
    h.run(&format!("view.{name}"), json!({}));
    h.wait();
}

fn click_model(h: &mut Harness, p: [f64; 3]) {
    let target = seen(h, p);
    h.time += 1.0;
    h.click(target);
    h.wait();
}

fn open(h: &mut Harness, section: &str, name: &str) {
    h.click_on(section);
    h.click_on(name);
    h.wait();
}

fn ok(h: &mut Harness) {
    h.wait();
    assert_eq!(panel_error(h), None);
    h.click_on("OK");
    h.wait();
    assert!(h.app.state.panel.is_none(), "{:?}", panel_error(h));
}

fn hover(h: &mut Harness, at: Pos2) {
    h.time += 1.0;
    h.frame(vec![Event::PointerMoved(at)]);
    h.settle();
}

/// Moves the pointer out of the way of the next picture.
fn park(h: &mut Harness) {
    hover(h, Pos2::new(1300.0, 200.0));
}

/// Lets the passing messages disappear.
fn expire_notices(h: &mut Harness) {
    h.time += 120.0;
    h.wait();
}

fn enter(h: &mut Harness) {
    h.key(Key::Enter, Modifiers::NONE);
    h.wait();
}

#[test]
#[ignore = "writes guide pictures"]
fn tutorial() {
    let mut s = Studio::new();
    s.h.run("doc.new_part", json!({"name": "Flange"}));
    s.h.wait();
    s.save("tutorial-01-new-part", None);

    s.h.click_on("xy plane");
    s.h.click_on("Sketch");
    s.h.wait();
    s.h.click_on("Centred Rectangle");
    s.h.text("0");
    s.h.key(Key::Tab, Modifiers::NONE);
    s.h.text("0");
    enter(&mut s.h);
    let p = screen(&s.h, 30.0, 20.0);
    hover(&mut s.h, p);
    s.save("tutorial-02-rectangle-typing", None);
    s.h.retype("Width", "80");
    s.h.retype("Height", "50");
    enter(&mut s.h);
    s.h.run("view.fit_all", json!({}));
    s.h.wait();
    park(&mut s.h);
    s.save("tutorial-03-rectangle", None);
    s.h.click_on("Sketch");
    s.h.click_on("Exit Workbench");
    s.h.wait();

    iso(&mut s.h);
    open(&mut s.h, "Model", "Pad");
    if s.h.app.state.panel.as_ref().unwrap().error.is_some() {
        s.h.click_on("Sketch.1");
    }
    s.h.retype("Length", "10");
    s.h.wait();
    park(&mut s.h);
    s.save("tutorial-04-pad-panel", None);
    ok(&mut s.h);
    iso(&mut s.h);
    s.save("tutorial-05-pad", None);
    eprintln!("pad {}", volume(&mut s.h));

    click_model(&mut s.h, [20.0, 10.0, 10.0]);
    s.h.click_on("Sketch");
    s.h.wait();
    s.h.click_on("Circle");
    s.h.text("0");
    s.h.key(Key::Tab, Modifiers::NONE);
    s.h.text("0");
    enter(&mut s.h);
    let p = screen(&s.h, 8.0, 6.0);
    hover(&mut s.h, p);
    s.h.retype("Radius", "10");
    enter(&mut s.h);
    park(&mut s.h);
    s.save("tutorial-06-circle-on-face", None);
    s.h.click_on("Exit Workbench");
    s.h.wait();
    iso(&mut s.h);
    open(&mut s.h, "Model", "Pocket");
    if s.h.app.state.panel.as_ref().unwrap().error.is_some() {
        s.h.click_on("Sketch.2");
    }
    s.h.retype("Length", "5");
    s.h.wait();
    park(&mut s.h);
    s.save("tutorial-07-pocket-panel", None);
    ok(&mut s.h);
    eprintln!("pocket {}", volume(&mut s.h));

    open(&mut s.h, "Dress-Up", "Edge Fillet");
    iso(&mut s.h);
    click_model(&mut s.h, [40.0, -25.0, 5.0]);
    click_model(&mut s.h, [40.0, 25.0, 5.0]);
    click_model(&mut s.h, [-40.0, -25.0, 5.0]);
    for _ in 0..8 {
        view(&mut s.h, "rotate_left");
    }
    click_model(&mut s.h, [-40.0, 25.0, 5.0]);
    iso(&mut s.h);
    assert!(s.h.find("Edges: 4 picked").is_some());
    s.h.retype("Radius", "8");
    s.h.wait();
    park(&mut s.h);
    s.save("tutorial-08-fillet-panel", None);
    ok(&mut s.h);
    eprintln!("fillet {}", volume(&mut s.h));

    s.h.key(Key::Escape, Modifiers::NONE);
    open(&mut s.h, "Model", "Hole");
    click_model(&mut s.h, [-30.0, -15.0, 10.0]);
    s.h.click_on("Type: Simple");
    s.h.click_on("Counterbored");
    s.h.click_on("Extent: Blind");
    s.h.click_on("Through all");
    s.h.retype("Position U", "-30");
    s.h.retype("Position V", "-15");
    s.h.retype("Diameter", "6");
    s.h.retype("Counterbore diameter", "11");
    s.h.retype("Counterbore depth", "3");
    s.h.wait();
    park(&mut s.h);
    s.save("tutorial-09-hole-panel", None);
    ok(&mut s.h);
    eprintln!("hole {}", volume(&mut s.h));

    s.h.key(Key::Escape, Modifiers::NONE);
    s.h.click_on("Hole.1");
    open(&mut s.h, "Transform", "Rectangular Pattern");
    s.h.click_on("First direction: Pick in view or tree");
    s.h.click_on("yz plane");
    s.h.retype("Instances in first direction", "2");
    s.h.retype("Spacing in first direction", "60");
    s.h.click_on("Second direction: Pick in view or tree");
    s.h.click_on("zx plane");
    s.h.retype("Instances in second direction", "2");
    s.h.retype("Spacing in second direction", "30");
    s.h.wait();
    expire_notices(&mut s.h);
    park(&mut s.h);
    s.save("tutorial-10-pattern-panel", None);
    ok(&mut s.h);
    s.h.key(Key::Escape, Modifiers::NONE);
    iso(&mut s.h);
    s.save("tutorial-11-finished", None);
    eprintln!("pattern {}", volume(&mut s.h));
    open(&mut s.h, "Review", "Mass Properties");
    s.save("tutorial-12-mass", None);
}
fn doc(h: &mut Harness, name: &str) {
    h.run("doc.new_part", json!({"name": name}));
    h.wait();
}

/// A sketch on `support` holding `ops`; its node.
fn sketch(h: &mut Harness, support: u64, ops: serde_json::Value) -> u64 {
    h.run("part.sketch", json!({"support": support}));
    h.wait();
    let node = h.app.state.sketch.as_ref().unwrap().node.0;
    h.run("sketch.edit", json!({"node": node, "ops": ops}));
    h.run("sketch.exit", json!({}));
    h.wait();
    node
}

/// Points and the closed loop of lines through them, then `more`.
fn polygon(points: &[[f64; 2]], more: &[serde_json::Value]) -> serde_json::Value {
    let n = points.len();
    let mut ops: Vec<_> = points
        .iter()
        .map(|p| json!({"op": "add_point", "at": p}))
        .collect();
    ops.extend((0..n).map(|i| json!({"op": "add_line", "start": i, "end": (i + 1) % n})));
    ops.extend_from_slice(more);
    ops.into()
}

fn rect(w: f64, h: f64) -> serde_json::Value {
    polygon(
        &[
            [-w / 2.0, -h / 2.0],
            [w / 2.0, -h / 2.0],
            [w / 2.0, h / 2.0],
            [-w / 2.0, h / 2.0],
        ],
        &[],
    )
}

fn circle_at(x: f64, y: f64, r: f64) -> serde_json::Value {
    json!([
        {"op": "add_point", "at": [x, y]},
        {"op": "add_circle", "center": 0, "radius": r},
    ])
}

/// Adds a feature and returns its node.
fn feature(h: &mut Harness, kind: &str, params: serde_json::Value) -> u64 {
    h.run("feature.insert", json!({"kind": kind, "params": params}));
    h.wait();
    h.app.state.tree.nodes().map(|n| n.id.0).max().unwrap()
}

/// A pad of a `w` x `d` rectangle, `t` thick, centred on the origin.
fn plate(h: &mut Harness, w: f64, d: f64, t: f64) -> u64 {
    let profile = sketch(h, 2, rect(w, d));
    feature(h, "part.pad", json!({"profile": profile, "length": t}))
}

fn side(node: u64, element: u64) -> serde_json::Value {
    json!({"node": node, "face": {"role": "side", "element": element}})
}

fn end(node: u64) -> serde_json::Value {
    json!({"node": node, "face": {"role": "end_cap"}})
}

fn corner(node: u64, a: u64, b: u64) -> serde_json::Value {
    json!({"node": node, "edge": {"faces": [
        {"role": "side", "element": a},
        {"role": "side", "element": b},
    ]}})
}

/// Opens the definition panel of a feature and saves the window.
fn panel_picture(s: &mut Studio, row: &str, name: &str) {
    iso(&mut s.h);
    double_click_row(&mut s.h, row);
    assert!(s.h.app.state.panel.is_some(), "no panel for {row}");
    expire_notices(&mut s.h);
    assert_eq!(panel_error(&s.h), None);
    park(&mut s.h);
    s.save(name, None);
    s.h.click_on("Cancel");
    s.h.wait();
}

#[test]
#[ignore = "writes guide pictures"]
fn features() {
    let mut s = Studio::new();

    doc(&mut s.h, "Bush");
    let axis = [
        json!({"op": "add_point", "at": [0, 0]}),
        json!({"op": "add_point", "at": [40, 0]}),
        json!({"op": "add_line", "start": 12, "end": 13}),
        json!({"op": "set_construction", "entity": 14, "on": true}),
    ];
    let section = polygon(
        &[
            [0., 10.],
            [0., 25.],
            [10., 25.],
            [10., 18.],
            [35., 18.],
            [35., 10.],
        ],
        &axis,
    );
    let profile = sketch(&mut s.h, 4, section);
    feature(
        &mut s.h,
        "part.shaft",
        json!({"profile": profile, "axis": 14}),
    );
    panel_picture(&mut s, "Shaft.1", "feature-shaft");
    let axis = [
        json!({"op": "add_point", "at": [0, 0]}),
        json!({"op": "add_point", "at": [40, 0]}),
        json!({"op": "add_line", "start": 8, "end": 9}),
        json!({"op": "set_construction", "entity": 10, "on": true}),
    ];
    let cut = polygon(&[[20., 14.], [20., 30.], [27., 30.], [27., 14.]], &axis);
    let profile = sketch(&mut s.h, 4, cut);
    feature(
        &mut s.h,
        "part.groove",
        json!({"profile": profile, "axis": 10}),
    );
    panel_picture(&mut s, "Groove.1", "feature-groove");

    doc(&mut s.h, "Holes");
    let pad = plate(&mut s.h, 90., 40., 14.);
    for (x, kind) in [(-28., "simple"), (0., "counterbored"), (28., "countersunk")] {
        s.h.run(
            "hole.create",
            json!({"support": end(pad), "at": [x, 0], "type": kind, "diameter": 8,
                   "counterbore_diameter": 15, "counterbore_depth": 4,
                   "countersink_diameter": 16, "extent": "through_all"}),
        );
        s.h.wait();
    }
    panel_picture(&mut s, "Hole.3", "feature-hole");

    doc(&mut s.h, "Fillet");
    let pad = plate(&mut s.h, 60., 40., 20.);
    let edges = json!([corner(pad, 4, 5), corner(pad, 5, 6), corner(pad, 4, 7)]);
    feature(
        &mut s.h,
        "part.fillet",
        json!({"edges": edges, "radius": 8}),
    );
    panel_picture(&mut s, "Edge Fillet.1", "feature-fillet");

    doc(&mut s.h, "Chamfer");
    let pad = plate(&mut s.h, 60., 40., 20.);
    let edges = json!([
        {"node": pad, "edge": {"faces": [{"role": "end_cap"}, {"role": "side", "element": 4}]}},
        {"node": pad, "edge": {"faces": [{"role": "end_cap"}, {"role": "side", "element": 5}]}},
    ]);
    feature(
        &mut s.h,
        "part.chamfer",
        json!({"edges": edges, "distance": 5, "mode": "distance_angle", "angle": std::f64::consts::FRAC_PI_6}),
    );
    panel_picture(&mut s, "Chamfer.1", "feature-chamfer");

    doc(&mut s.h, "Draft");
    let pad = plate(&mut s.h, 60., 40., 25.);
    let faces = json!([side(pad, 4), side(pad, 5), side(pad, 6), side(pad, 7)]);
    feature(
        &mut s.h,
        "part.draft",
        json!({"faces": faces, "neutral": 2, "angle": 0.17453292519943295}),
    );
    panel_picture(&mut s, "Draft Angle.1", "feature-draft");

    doc(&mut s.h, "Shell");
    let pad = plate(&mut s.h, 60., 40., 20.);
    feature(
        &mut s.h,
        "part.shell",
        json!({"thickness": 3, "faces_to_remove": [end(pad)]}),
    );
    panel_picture(&mut s, "Shell.1", "feature-shell");

    doc(&mut s.h, "Thickness");
    let pad = plate(&mut s.h, 60., 40., 20.);
    feature(
        &mut s.h,
        "part.thickness",
        json!({"thickness": 6, "faces": [end(pad)],
               "other_thickness": [{"faces": [side(pad, 5)], "thickness": 12}]}),
    );
    panel_picture(&mut s, "Thickness.1", "feature-thickness");

    doc(&mut s.h, "Grid");
    let pad = plate(&mut s.h, 100., 60., 8.);
    s.h.run(
        "hole.create",
        json!({"support": end(pad), "at": [-40, -20], "diameter": 7, "extent": "through_all"}),
    );
    s.h.wait();
    let hole = s.h.id_of("Hole.1");
    feature(
        &mut s.h,
        "part.rect_pattern",
        json!({"object": hole, "direction_1": 3, "instances_1": 5, "spacing_1": 20,
               "direction_2": 4, "instances_2": 3, "spacing_2": 20, "skip": [[3, 2]]}),
    );
    panel_picture(&mut s, "Rectangular Pattern.1", "feature-rect-pattern");

    doc(&mut s.h, "Disc");
    let profile = sketch(&mut s.h, 2, circle_at(0., 0., 40.));
    let pad = feature(
        &mut s.h,
        "part.pad",
        json!({"profile": profile, "length": 10}),
    );
    s.h.run(
        "hole.create",
        json!({"support": end(pad), "at": [28, 0], "diameter": 9, "extent": "through_all"}),
    );
    s.h.wait();
    let hole = s.h.id_of("Hole.1");
    feature(
        &mut s.h,
        "part.circ_pattern",
        json!({"object": hole, "axis": 2, "instances": 6, "definition": "complete_crown"}),
    );
    panel_picture(&mut s, "Circular Pattern.1", "feature-circ-pattern");

    doc(&mut s.h, "Bracket");
    let l = polygon(
        &[
            [0., 0.],
            [30., 0.],
            [30., 10.],
            [10., 10.],
            [10., 30.],
            [0., 30.],
        ],
        &[],
    );
    let profile = sketch(&mut s.h, 2, l);
    let pad = feature(
        &mut s.h,
        "part.pad",
        json!({"profile": profile, "length": 8}),
    );
    feature(&mut s.h, "part.mirror", json!({"object": pad, "plane": 3}));
    panel_picture(&mut s, "Mirror.1", "feature-mirror");
}

fn line(a: [f64; 2], b: [f64; 2], first: u64) -> [serde_json::Value; 3] {
    [
        json!({"op": "add_point", "at": a}),
        json!({"op": "add_point", "at": b}),
        json!({"op": "add_line", "start": first, "end": first + 1}),
    ]
}

/// A new part in the Sketcher on the xy plane, holding `ops`.
fn sketching_with(h: &mut Harness, name: &str, ops: Vec<serde_json::Value>) {
    doc(h, name);
    h.run("part.sketch", json!({"support": 2}));
    h.wait();
    if !ops.is_empty() {
        let node = h.app.state.sketch.as_ref().unwrap().node.0;
        h.run("sketch.edit", json!({"node": node, "ops": ops}));
    }
    expire_notices(h);
}

const SKETCH_CROP: Option<[u32; 4]> = Some([250, 76, 1100, 650]);

#[test]
#[ignore = "writes guide pictures"]
fn sketcher() {
    let mut s = Studio::new();

    // Snapping: a second line starting from the end of the first.
    sketching_with(&mut s.h, "Snap", line([-60., -30.], [20., 10.], 0).into());
    s.h.click_on("Line");
    let p = screen(&s.h, 20.3, 10.2);
    hover(&mut s.h, p);
    s.save("sketch-snap-endpoint", SKETCH_CROP);
    let p = screen(&s.h, -19.7, -9.8);
    hover(&mut s.h, p);
    s.save("sketch-snap-midpoint", SKETCH_CROP);
    at(&mut s.h, -50., 30.);
    let p = screen(&s.h, 30., 30.3);
    hover(&mut s.h, p);
    s.save("sketch-snap-horizontal", SKETCH_CROP);

    // The four states, each on its own line.
    let mut ops = Vec::new();
    for (i, y) in [30., 10., -10., -30.].into_iter().enumerate() {
        ops.extend(line([-40., y], [40., y], 3 * i as u64));
    }
    let fix =
        |e: u64| json!({"op": "add_constraint", "kind": {"Fix": {"entity": e, "values": []}}});
    let length = |l: u64, v: f64| json!({"op": "add_constraint", "kind": {"Length": {"line": l, "value": v}}});
    let level = |l: u64| json!({"op": "add_constraint", "kind": {"Horizontal": {"line": l}}});
    ops.extend([fix(3), level(5), length(5, 80.)]);
    ops.extend([fix(6), level(8), level(8), length(8, 80.)]);
    ops.extend([fix(9), level(11), length(11, 80.), length(11, 60.)]);
    sketching_with(&mut s.h, "Colours", ops);
    park(&mut s.h);
    s.save("sketch-colours", SKETCH_CROP);

    // A dimension that over-constrains.
    let mut ops: Vec<_> = line([-40., 0.], [40., 0.], 0).into();
    ops.extend([length(2, 80.), fix(0), level(2)]);
    sketching_with(&mut s.h, "Offer", ops);
    s.h.click_on("Constraint");
    at(&mut s.h, 10., 0.);
    at(&mut s.h, 10., 25.);
    park(&mut s.h);
    s.save("sketch-over-constrain-offer", None);

    // The dialog of geometric constraints, on two selected lines.
    let mut ops: Vec<_> = line([-50., -20.], [30., 10.], 0).into();
    ops.extend(line([-40., 25.], [40., 30.], 3));
    sketching_with(&mut s.h, "Dialog", ops);
    at(&mut s.h, -10., -5.);
    let second = screen(&s.h, 0., 27.5);
    click_with(&mut s.h, second, Modifiers::COMMAND);
    s.h.click_on("Constraints Defined in Dialog Box");
    park(&mut s.h);
    s.save("sketch-constraint-dialog", None);

    // Analysis of a sketch with an open profile and a lone point.
    let mut ops: Vec<_> = line([-40., -20.], [40., -20.], 0).into();
    ops.extend([
        json!({"op": "add_point", "at": [40, 20]}),
        json!({"op": "add_line", "start": 1, "end": 3}),
        json!({"op": "add_point", "at": [-20, 20]}),
    ]);
    sketching_with(&mut s.h, "Analysis", ops);
    s.h.click_on("Constraints");
    s.h.click_on("Sketch Analysis");
    s.h.wait();
    park(&mut s.h);
    s.save("sketch-analysis", None);

    // Quick trim over two crossing lines and a circle.
    let mut ops: Vec<_> = line([-60., 0.], [60., 0.], 0).into();
    ops.extend([
        json!({"op": "add_point", "at": [0, 0]}),
        json!({"op": "add_circle", "center": 3, "radius": 30}),
    ]);
    sketching_with(&mut s.h, "Trim", ops);
    s.h.click_on("Operations");
    s.h.click_on("Quick Trim");
    let p = screen(&s.h, 12., 0.);
    hover(&mut s.h, p);
    s.save("sketch-quick-trim", None);
    at(&mut s.h, 12., 0.);
    park(&mut s.h);
    s.save("sketch-quick-trim-done", SKETCH_CROP);
}

#[test]
#[ignore = "writes guide pictures"]
fn selection() {
    let mut s = Studio::new();
    doc(&mut s.h, "Picking");
    plate(&mut s.h, 60., 40., 20.);
    iso(&mut s.h);
    s.h.key(Key::Escape, Modifiers::NONE);
    let p = seen(&s.h, [5., 5., 20.]);
    hover(&mut s.h, p);
    s.save("select-hover-face", None);
    view(&mut s.h, "top");
    s.h.run("view.fit_all", json!({}));
    s.h.wait();
    let p = seen(&s.h, [30., 0., 20.]);
    s.h.time += 1.0;
    s.h.click(p);
    let p = seen(&s.h, [0., -20., 20.]);
    click_with(&mut s.h, p, Modifiers::COMMAND);
    assert_eq!(s.h.app.state.picks.selected.len(), 2);
    park(&mut s.h);
    s.save("select-two-edges", None);
    s.h.key(Key::Escape, Modifiers::NONE);
    iso(&mut s.h);
    let area = s.h.app.viewport_rect.unwrap();
    s.h.click(Pos2::new(area.left() + 500.0, area.top() + 100.0));
    for _ in 0..3 {
        s.h.key(Key::CloseBracket, Modifiers::NONE);
    }
    s.save("select-keyboard", None);

    // A fillet whose edge is taken away by a later change of the profile.
    let edges = json!([corner(s.h.id_of("Pad.1"), 4, 5)]);
    feature(
        &mut s.h,
        "part.fillet",
        json!({"edges": edges, "radius": 6}),
    );
    let profile = s.h.id_of("Sketch.1");
    s.h.run(
        "sketch.edit",
        json!({"node": profile, "ops": [
            {"op": "remove", "entity": 4},
            {"op": "add_point", "at": [0, -30]},
            {"op": "add_line", "start": 0, "end": 8},
            {"op": "add_line", "start": 8, "end": 1},
        ]}),
    );
    s.h.wait();
    iso(&mut s.h);
    double_click_row(&mut s.h, "Edge Fillet.1");
    expire_notices(&mut s.h);
    park(&mut s.h);
    s.save("history-lost-reference", None);
}

fn right_click(h: &mut Harness, at: Pos2) {
    h.time += 1.0;
    let button = |pressed| Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Secondary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    h.frame(vec![Event::PointerMoved(at)]);
    h.frame(vec![button(true)]);
    h.frame(vec![button(false)]);
    h.settle();
}

const WINDOW_TOP: Option<[u32; 4]> = Some([0, 0, 1600, 720]);

#[test]
#[ignore = "writes guide pictures"]
fn parameters() {
    let mut s = Studio::new();
    doc(&mut s.h, "Spacer");
    s.h.click_on("New Parameter");
    s.h.retype("Name", "Width");
    s.h.retype("Value or formula", "60");
    park(&mut s.h);
    s.save("param-new", None);
    s.h.key(Key::Enter, Modifiers::NONE);
    s.h.wait();
    new_parameter(&mut s.h, "Depth", "=Width / 2 + 10mm");
    plate(&mut s.h, 60., 40., 10.);
    iso(&mut s.h);
    double_click_row(&mut s.h, "Pad.1");
    s.h.retype("Length", "=Width / 4");
    s.h.wait();
    s.save("param-formula-field", None);
    s.h.click_on("OK");
    s.h.wait();
    s.h.key(Key::Escape, Modifiers::NONE);
    expire_notices(&mut s.h);
    park(&mut s.h);
    s.save("param-tree", None);
}

#[test]
#[ignore = "writes guide pictures"]
fn history() {
    let mut s = Studio::new();
    doc(&mut s.h, "Block");
    let pad = plate(&mut s.h, 60., 40., 20.);
    s.h.run(
        "hole.create",
        json!({"support": end(pad), "at": [-15, 0], "diameter": 10, "extent": "through_all"}),
    );
    s.h.wait();
    let edges = json!([corner(pad, 4, 5), corner(pad, 5, 6)]);
    feature(
        &mut s.h,
        "part.fillet",
        json!({"edges": edges, "radius": 8}),
    );
    iso(&mut s.h);
    s.h.key(Key::Escape, Modifiers::NONE);
    let row = s.h.find("Hole.1").unwrap();
    right_click(&mut s.h, row);
    s.save("history-context-menu", WINDOW_TOP);
    s.h.click_on("Define In Work Object");
    s.h.wait();
    s.h.key(Key::Escape, Modifiers::NONE);
    expire_notices(&mut s.h);
    park(&mut s.h);
    s.save("history-in-work", WINDOW_TOP);
    let body = s.h.id_of("PartBody");
    s.h.run("part.define_in_work", json!({"node": body}));
    s.h.run(
        "feature.suppress",
        json!({"node": s.h.id_of("Hole.1"), "suppressed": true}),
    );
    s.h.wait();
    s.h.key(Key::Escape, Modifiers::NONE);
    expire_notices(&mut s.h);
    park(&mut s.h);
    s.save("history-suppressed", WINDOW_TOP);
    s.h.run(
        "feature.suppress",
        json!({"node": s.h.id_of("Hole.1"), "suppressed": false}),
    );
    s.h.wait();
    let row = s.h.find("Hole.1").unwrap();
    right_click(&mut s.h, row);
    s.h.click_on("Move Up");
    s.h.wait();
    park(&mut s.h);
    s.save("history-reorder-refused", WINDOW_TOP);
    s.h.key(Key::Escape, Modifiers::NONE);
    expire_notices(&mut s.h);
    let fillet = s.h.id_of("Edge Fillet.1");
    s.h.run(
        "feature.set_param",
        json!({"node": fillet, "name": "radius", "value": 50}),
    );
    s.h.wait();
    park(&mut s.h);
    s.save("history-failed", WINDOW_TOP);
}
/// The name of the widget that has the keyboard.
fn focused(h: &Harness) -> String {
    let update = h.access.as_ref().unwrap();
    let node = update.nodes.iter().find(|(id, _)| *id == update.focus);
    let name = node.and_then(|(_, n)| n.label().or_else(|| n.value()));
    name.unwrap_or_default().to_owned()
}

/// Presses Tab until the widget whose name starts with `name` has the keyboard.
fn tab_to(h: &mut Harness, name: &str) {
    let mut passed = Vec::new();
    for _ in 0..120 {
        h.key(Key::Tab, Modifiers::NONE);
        if focused(h).starts_with(name) {
            return;
        }
        passed.push(focused(h));
    }
    panic!("Tab never reaches {name}: {passed:?}");
}

fn command(h: &mut Harness, name: &str) {
    h.key(Key::F, Modifiers::COMMAND);
    h.text(name);
    h.key(Key::Enter, Modifiers::NONE);
    h.wait();
}

fn type_value(h: &mut Harness, field: &str, text: &str) {
    tab_to(h, field);
    h.key(Key::A, Modifiers::COMMAND);
    h.text(text);
}

fn press_ok(h: &mut Harness) {
    tab_to(h, "OK");
    h.key(Key::Enter, Modifiers::NONE);
    h.wait();
    assert!(h.app.state.panel.is_none(), "{:?}", panel_error(h));
}

/// Steps the highlight with `]` until `wanted` accepts the prompt.
fn highlight(h: &mut Harness, wanted: impl Fn(&str) -> bool) {
    let mut passed = Vec::new();
    for _ in 0..80 {
        h.key(Key::CloseBracket, Modifiers::NONE);
        if wanted(&h.app.state.prompt) {
            return;
        }
        passed.push(h.app.state.prompt.clone());
    }
    panic!("never highlighted: {passed:#?}");
}

fn select_row(h: &mut Harness, label: &str) {
    let id = mf_doc::NodeId(h.id_of(label));
    // Escape takes the keyboard off whatever had it.
    h.key(Key::Escape, Modifiers::NONE);
    // F6 moves the keyboard to the next region, up to the tree. Without it
    // the arrows stay with the view after picking with ] in it.
    for _ in 0..8 {
        let focus = h.ctx.memory(|m| m.focused());
        if focus.is_some_and(|f| h.app.state.focus.in_region(crate::a11y::Region::Tree, f)) {
            break;
        }
        h.key(Key::F6, Modifiers::NONE);
    }
    h.key(Key::Home, Modifiers::NONE);
    for _ in 0..30 {
        if h.app.state.selection() == [id] {
            return;
        }
        h.key(Key::ArrowDown, Modifiers::NONE);
    }
    panic!(
        "arrows never reach {label}: {:?} {:?}",
        h.app.state.selection(),
        focused(h)
    );
}

/// The tutorial part again, without the pointer.
#[test]
#[ignore = "checks the guide tutorial with keys only"]
fn tutorial_by_keyboard() {
    let mut s = Studio::new();
    let h = &mut s.h;
    h.key(Key::N, Modifiers::COMMAND);
    h.wait();
    select_row(h, "xy plane");
    command(h, "Sketch");
    assert!(h.app.state.sketch.is_some(), "{}", h.app.state.prompt);
    command(h, "Centred Rectangle");
    h.text("0");
    h.key(Key::Tab, Modifiers::NONE);
    h.text("0");
    enter(h);
    h.text("80");
    h.key(Key::Tab, Modifiers::NONE);
    h.text("50");
    enter(h);
    h.key(Key::E, Modifiers::COMMAND);
    h.wait();
    assert!(h.app.state.sketch.is_none());
    select_row(h, "Sketch.1");
    command(h, "Pad");
    type_value(h, "Length (", "10");
    press_ok(h);
    eprintln!("RES pad {}", volume(h));

    h.key(Key::Escape, Modifiers::NONE);
    highlight(h, |p| p.starts_with("Pad.1 / end face"));
    h.key(Key::Enter, Modifiers::NONE);
    command(h, "Sketch");
    assert!(h.app.state.sketch.is_some(), "{}", h.app.state.prompt);
    command(h, "Circle");
    h.text("0");
    h.key(Key::Tab, Modifiers::NONE);
    h.text("0");
    enter(h);
    h.text("10");
    enter(h);
    h.key(Key::E, Modifiers::COMMAND);
    h.wait();
    select_row(h, "Sketch.2");
    command(h, "Pocket");
    type_value(h, "Length (", "5");
    press_ok(h);
    eprintln!("RES pocket {}", volume(h));

    h.key(Key::Escape, Modifiers::NONE);
    command(h, "Edge Fillet");
    for (a, b) in [(4, 5), (5, 6), (6, 7), (4, 7)] {
        let name = format!("Pad.1 / edge of side face {a}, side face {b}");
        highlight(h, |p| p.starts_with(&name));
        h.key(Key::Enter, Modifiers::COMMAND);
    }
    assert!(h.find("Edges: 4 picked").is_some());
    type_value(h, "Radius (", "8");
    press_ok(h);
    eprintln!("RES fillet {}", volume(h));

    h.key(Key::Escape, Modifiers::NONE);
    command(h, "Hole");
    highlight(h, |p| p.contains("/ end face"));
    h.key(Key::Enter, Modifiers::COMMAND);
    h.wait();
    type_value(h, "Position U", "-30");
    type_value(h, "Position V", "-15");
    // Space opens a list; Enter would be OK.
    tab_to(h, "Type: Simple");
    h.key(Key::Space, Modifiers::NONE);
    tab_to(h, "Counterbored");
    h.key(Key::Enter, Modifiers::NONE);
    tab_to(h, "Extent: Blind");
    h.key(Key::Space, Modifiers::NONE);
    tab_to(h, "Through all");
    h.key(Key::Enter, Modifiers::NONE);
    type_value(h, "Diameter (", "6");
    type_value(h, "Counterbore diameter (", "11");
    type_value(h, "Counterbore depth (", "3");
    press_ok(h);
    eprintln!("RES hole {}", volume(h));

    h.key(Key::Escape, Modifiers::NONE);
    select_row(h, "Hole.1");
    command(h, "Rectangular Pattern");
    tab_to(h, "First direction");
    h.key(Key::Space, Modifiers::NONE);
    highlight(h, |p| {
        p.starts_with("Pad.1 / edge of end face, side face 4")
    });
    h.key(Key::Enter, Modifiers::COMMAND);
    type_value(h, "Instances in first direction", "2");
    type_value(h, "Spacing in first direction", "60");
    tab_to(h, "Second direction");
    h.key(Key::Space, Modifiers::NONE);
    highlight(h, |p| {
        p.starts_with("Pad.1 / edge of end face, side face 5")
    });
    h.key(Key::Enter, Modifiers::COMMAND);
    type_value(h, "Instances in second direction", "2");
    type_value(h, "Spacing in second direction", "30");
    expire_notices(h);
    press_ok(h);
    eprintln!("RES pattern {}", volume(h));
    assert!((volume(h) - 35947.7435).abs() < 1e-3);
}
