//! What the viewport draws: shared shapes, their placements and translucent
//! quads. [`crate::doc::scene::SceneView`] provides it from the session.

use std::sync::Arc;

use glam::DMat4;
use mf_render::{Bounds, MeshData, Quad};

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
    /// Reference planes.
    fn quads(&self) -> &[Quad];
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
