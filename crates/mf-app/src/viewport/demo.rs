//! A built-in scene of kernel primitives, for use without a document.

use std::collections::BTreeSet;
use std::sync::Arc;

use glam::{DMat4, DVec2, DVec3};
use mf_cmd::Settings;
use mf_math::{Frame, Tol};
use mf_ops::primitives;
use mf_render::{Bounds, MeshData};
use mf_tess::{LodSet, tessellate_lods};

use super::source::{SceneInstance, SceneShape, SceneSource, apply_pick, mesh_data};
use crate::defaults::viewport::{DEMO_COLORS, demo};

#[derive(Debug, thiserror::Error)]
pub enum DemoError {
    #[error("demonstration solid: {0}")]
    Solid(#[from] mf_ops::OpsError),
    #[error("demonstration mesh: {0}")]
    Mesh(#[from] mf_tess::TessError),
}

#[derive(Debug, Default)]
pub struct DemoScene {
    shapes: Vec<SceneShape>,
    instances: Vec<SceneInstance>,
    selected: BTreeSet<u32>,
    revision: u64,
}

impl DemoScene {
    /// One of each solid, or `stress` instances of them in a square grid.
    pub fn new(settings: &Settings, stress: Option<usize>) -> Result<Self, DemoError> {
        let shapes = shapes()?;
        let count = stress.map_or(shapes.len(), |n| n.min(demo::MAX_STRESS));
        let columns = match stress {
            Some(_) => (count as f64).sqrt().ceil() as usize,
            None => demo::COLUMNS,
        }
        .max(1);
        let rows = count.div_ceil(columns);
        let colors: Vec<[f32; 4]> = DEMO_COLORS
            .iter()
            .map(|(shape, _, _)| {
                settings
                    .get_color(&format!("demo.color.{shape}"))
                    .unwrap_or_default()
                    .map(|v| f32::from(v) / 255.0)
            })
            .collect();
        let instances = (0..count)
            .map(|n| {
                // Shift successive rows so that equal shapes do not line up.
                let kind = match stress {
                    Some(_) => (n + n / columns) % shapes.len(),
                    None => n % shapes.len(),
                };
                let column = (n % columns) as f64 - (columns - 1) as f64 / 2.0;
                let row = (rows - 1) as f64 / 2.0 - (n / columns) as f64;
                let at = DVec3::new(column * demo::PITCH, row * demo::PITCH, 0.0);
                SceneInstance {
                    shape: shapes[kind].key,
                    transform: DMat4::from_translation(at),
                    color: colors.get(kind).copied().unwrap_or_default(),
                    pick_id: u32::try_from(n + 1).unwrap_or(u32::MAX),
                    visible: true,
                    selected: false,
                }
            })
            .collect();
        Ok(Self {
            shapes,
            instances,
            selected: BTreeSet::new(),
            revision: 1,
        })
    }
}

impl SceneSource for DemoScene {
    fn revision(&self) -> u64 {
        self.revision
    }

    fn shapes(&self) -> &[SceneShape] {
        &self.shapes
    }

    fn instances(&self) -> &[SceneInstance] {
        &self.instances
    }

    fn report_pick(&mut self, hit: Option<u32>, toggle: bool) {
        if apply_pick(&mut self.selected, hit, toggle) {
            for instance in &mut self.instances {
                instance.selected = self.selected.contains(&instance.pick_id);
            }
            self.revision += 1;
        }
    }

    fn selected_count(&self) -> usize {
        self.selected.len()
    }
}

/// The six solids, each built about the Z axis and standing on Z = 0.
fn shapes() -> Result<Vec<SceneShape>, DemoError> {
    let tol = Tol::default();
    let at = |x: f64, y: f64, z: f64| Frame {
        origin: DVec3::new(x, y, z),
        ..Frame::world()
    };
    let [dx, dy, dz] = demo::BLOCK;
    let [radius, height] = demo::CYLINDER;
    let [bottom, top, tall] = demo::CONE;
    let [ring, tube] = demo::TORUS;
    let outline: Vec<DVec2> = demo::PRISM.iter().map(|&p| DVec2::from(p)).collect();
    let middle = outline.iter().fold(DVec2::ZERO, |acc, p| acc.max(*p)) / 2.0;
    let bodies = [
        primitives::block(at(-dx / 2.0, -dy / 2.0, 0.0), dx, dy, dz, &tol)?,
        primitives::cylinder(Frame::world(), radius, height, &tol)?,
        primitives::cone(Frame::world(), bottom, top, tall, &tol)?,
        primitives::sphere(at(0.0, 0.0, demo::SPHERE), demo::SPHERE, &tol)?,
        primitives::torus(at(0.0, 0.0, tube), ring, tube, &tol)?,
        primitives::prism(
            at(-middle.x, -middle.y, 0.0),
            &outline,
            demo::PRISM_HEIGHT,
            &tol,
        )?,
    ];
    let lods = LodSet::default();
    bodies
        .iter()
        .zip(1..)
        .map(|(body, key)| {
            let meshes = tessellate_lods(body, &lods)?;
            let bounds = meshes.first().map_or_else(
                || Bounds::new(DVec3::ZERO, DVec3::ZERO),
                |m| Bounds::new(m.bounds.min, m.bounds.max),
            );
            Ok(SceneShape {
                key,
                lods: Arc::new(levels(&meshes)),
                bounds,
            })
        })
        .collect()
}

/// The coarsest level goes without edges: on a part a few pixels across they
/// would hide its colour.
fn levels(meshes: &[mf_tess::Mesh]) -> Vec<MeshData> {
    let mut levels: Vec<MeshData> = meshes.iter().map(mesh_data).collect();
    if levels.len() > 1
        && let Some(coarsest) = levels.last_mut()
    {
        coarsest.edge_lines.clear();
    }
    levels
}
