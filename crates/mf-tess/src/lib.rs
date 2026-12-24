//! Display meshes for Manifold bodies.
//!
//! [`tessellate`] turns a [`mf_topo::Body`] into a [`Mesh`]:
//!
//! 1. Every edge is sampled once, to the chord and angle limits of
//!    [`TessOptions`] and to the grid density of the faces using it.
//! 2. Every face is triangulated in its parameter space with a constrained
//!    Delaunay triangulation ([`cdt`]); boundary points reuse the edge
//!    samples, so neighbouring faces share bit-identical positions and the
//!    mesh has no cracks.
//! 3. The per-face results are concatenated in face-id order, so the output
//!    does not depend on the number of threads.
//!
//! The chord limit is a target met by sampling density, not a proven bound for
//! arbitrary NURBS geometry. It is not met where
//! [`TessOptions::max_points_per_face`] caps the density.

pub mod cdt;
mod edges;
mod error;
mod face;
mod mesh;
mod options;
pub mod stats;

pub use error::TessError;
pub use mesh::{FORMAT_VERSION, Mesh};
pub use options::{DEFAULT_REFERENCE_SIZE, LodSet, TessOptions};
pub use stats::{MeshStats, mesh_stats};

use mf_math::{Aabb3, DVec3};
use mf_topo::Body;
use rayon::prelude::*;

/// Meshes a body.
pub fn tessellate(body: &Body, options: &TessOptions) -> Result<Mesh, TessError> {
    options.validate()?;
    let diagonal = body.bounding_box().diagonal().length();
    let options = &options.scaled_to(diagonal);
    let plans = body
        .face_ids()
        .map(|f| face::plan(body, f, options))
        .collect::<Result<Vec<_>, _>>()?;
    let ids: Vec<_> = body.edge_ids().collect();
    let uses = edges::edge_uses(body);
    let samples: Vec<Result<edges::EdgeSamples, TessError>> = ids
        .par_iter()
        .map(|&e| edges::sample_edge(body, e, &uses[e.index()], &plans, options))
        .collect();
    // Collected first so that the reported error is always the first one.
    let samples = samples.into_iter().collect::<Result<Vec<_>, _>>()?;
    let faces: Vec<_> = body.face_ids().collect();
    let parts: Vec<Result<face::FaceMesh, TessError>> = faces
        .par_iter()
        .map(|&f| face::mesh_face(body, f, &plans[f.index()], &samples, options))
        .collect();
    let mut mesh = Mesh::default();
    for (&id, part) in faces.iter().zip(parts) {
        let part = part?;
        let base = mesh.positions.len();
        let start = mesh.indices.len();
        let total = base + part.positions.len();
        if u32::try_from(total).is_err() || u32::try_from(start + 3 * part.triangles.len()).is_err()
        {
            return Err(TessError::TooLarge);
        }
        mesh.positions.extend(part.positions);
        mesh.normals.extend(part.normals);
        let base = base as u32;
        mesh.indices
            .extend(part.triangles.iter().flatten().map(|&i| i + base));
        mesh.face_ranges
            .push((id, start as u32..mesh.indices.len() as u32));
    }
    for (&id, s) in ids.iter().zip(&samples) {
        let start = mesh.edge_lines.len();
        for w in s.points.windows(2) {
            mesh.edge_lines.push(w[0]);
            mesh.edge_lines.push(w[1]);
        }
        let end = u32::try_from(mesh.edge_lines.len()).map_err(|_| TessError::TooLarge)?;
        mesh.edge_ranges.push((id, start as u32..end));
    }
    mesh.bounds = bounds_of(&mesh.positions, &mesh.edge_lines);
    Ok(mesh)
}

/// Meshes a body at every level of the set, in the set's order.
pub fn tessellate_lods(body: &Body, lods: &LodSet) -> Result<Vec<Mesh>, TessError> {
    lods.levels().iter().map(|o| tessellate(body, o)).collect()
}

pub(crate) fn bounds_of(a: &[[f32; 3]], b: &[[f32; 3]]) -> Aabb3 {
    Aabb3::from_points(a.iter().chain(b).map(|p| to_dvec(*p)))
}

pub(crate) fn to_dvec(p: [f32; 3]) -> DVec3 {
    DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))
}

/// Rounds to `f32`, folding `-0.0` into `0.0` so equal points have equal bits.
pub(crate) fn to_f32(p: DVec3) -> [f32; 3] {
    [p.x as f32 + 0.0, p.y as f32 + 0.0, p.z as f32 + 0.0]
}
