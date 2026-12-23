//! What the viewport draws. The document core implements [`SceneSource`];
//! [`super::demo::DemoScene`] stands in until then.

use std::collections::BTreeSet;
use std::sync::Arc;

use glam::DMat4;
use mf_render::{Bounds, MeshData};

/// Geometry shared by any number of instances.
#[derive(Debug, Clone)]
pub struct SceneShape {
    /// Identifies the shape across revisions.
    pub key: u64,
    /// Levels of detail, finest first. A new `Arc` means new geometry.
    pub lods: Arc<Vec<MeshData>>,
    /// Box around the geometry in shape coordinates.
    pub bounds: Bounds,
}

/// One placement of a shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneInstance {
    /// [`SceneShape::key`] of the geometry.
    pub shape: u64,
    /// Shape to world coordinates, millimetres.
    pub transform: DMat4,
    /// sRGB with alpha.
    pub color: [f32; 4],
    /// Unique, never 0.
    pub pick_id: u32,
    pub visible: bool,
    pub selected: bool,
}

pub trait SceneSource {
    /// Changes whenever anything returned by the other methods changes.
    fn revision(&self) -> u64;
    fn shapes(&self) -> &[SceneShape];
    fn instances(&self) -> &[SceneInstance];
    /// The user picked `hit` (`None`: empty space). `toggle` adds or removes
    /// it instead of replacing the selection; see [`apply_pick`].
    fn report_pick(&mut self, hit: Option<u32>, toggle: bool);

    fn selected_count(&self) -> usize {
        self.instances().iter().filter(|i| i.selected).count()
    }
}

/// The selection rule. A plain pick replaces the selection (empty space clears
/// it); a toggling pick adds or removes one item and ignores empty space.
/// Returns true if `selected` changed.
pub fn apply_pick(selected: &mut BTreeSet<u32>, hit: Option<u32>, toggle: bool) -> bool {
    let before = selected.clone();
    match (hit, toggle) {
        (Some(id), true) => {
            if !selected.remove(&id) {
                selected.insert(id);
            }
        }
        (Some(id), false) => *selected = BTreeSet::from([id]),
        (None, false) => selected.clear(),
        (None, true) => {}
    }
    *selected != before
}

/// The renderer's form of a tessellated mesh.
pub fn mesh_data(mesh: &mf_tess::Mesh) -> MeshData {
    MeshData {
        positions: mesh.positions.clone(),
        normals: mesh.normals.clone(),
        indices: mesh.indices.clone(),
        edge_lines: mesh.edge_lines.clone(),
    }
}
