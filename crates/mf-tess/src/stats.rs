//! Mesh measurements and integrity checks.

use std::collections::BTreeMap;

use crate::mesh::Mesh;
use crate::to_dvec;

/// Result of [`mesh_stats`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshStats {
    /// Number of triangles.
    pub triangles: usize,
    /// Distinct vertex positions.
    pub welded_vertices: usize,
    /// Welded edges used by exactly one triangle.
    pub boundary_edges: usize,
    /// Welded edges used by more than two triangles.
    pub non_manifold_edges: usize,
    /// Welded edges whose two triangles run the same way along them.
    pub misoriented_edges: usize,
    /// Triangles with coincident corners or zero area.
    pub degenerate_triangles: usize,
    /// Enclosed volume, positive for outward triangles (meaningful only when
    /// watertight).
    pub volume: f64,
    /// Total triangle area.
    pub area: f64,
    /// Worst `4√3 area / (a² + b² + c²)`: 1 is equilateral, 0 degenerate.
    pub min_quality: f64,
}

impl MeshStats {
    /// Every welded edge is shared by exactly two triangles.
    pub fn is_watertight(&self) -> bool {
        self.triangles > 0 && self.boundary_edges == 0 && self.non_manifold_edges == 0
    }

    /// Neighbouring triangles agree on which side is outside.
    pub fn is_oriented(&self) -> bool {
        self.misoriented_edges == 0
    }
}

/// Measures a mesh, welding vertices with identical positions. Triangles with
/// an index out of range are counted as degenerate and otherwise ignored.
pub fn mesh_stats(mesh: &Mesh) -> MeshStats {
    let mut ids: BTreeMap<[u32; 3], u32> = BTreeMap::new();
    let weld: Vec<u32> = mesh
        .positions
        .iter()
        .map(|p| {
            let next = ids.len() as u32;
            *ids.entry(p.map(|x| (x + 0.0).to_bits())).or_insert(next)
        })
        .collect();
    let centre = mesh.bounds.center();
    // Per undirected edge: uses in the two directions.
    let mut edges: BTreeMap<(u32, u32), [u32; 2]> = BTreeMap::new();
    let mut s = MeshStats {
        triangles: mesh.triangle_count(),
        welded_vertices: ids.len(),
        boundary_edges: 0,
        non_manifold_edges: 0,
        misoriented_edges: 0,
        degenerate_triangles: 0,
        volume: 0.0,
        area: 0.0,
        min_quality: 1.0,
    };
    for t in mesh.indices.as_chunks::<3>().0 {
        let mut p = [centre; 3];
        let mut w = [0; 3];
        let mut valid = true;
        for k in 0..3 {
            match (mesh.positions.get(t[k] as usize), weld.get(t[k] as usize)) {
                (Some(&q), Some(&id)) => (p[k], w[k]) = (to_dvec(q) - centre, id),
                _ => valid = false,
            }
        }
        if !valid {
            s.degenerate_triangles += 1;
            continue;
        }
        let area = 0.5 * (p[1] - p[0]).cross(p[2] - p[0]).length();
        let sides =
            p[0].distance_squared(p[1]) + p[1].distance_squared(p[2]) + p[2].distance_squared(p[0]);
        s.area += area;
        s.volume += p[0].dot(p[1].cross(p[2])) / 6.0;
        let collapsed = w[0] == w[1] || w[1] == w[2] || w[2] == w[0];
        if collapsed || area <= 0.0 {
            s.degenerate_triangles += 1;
            s.min_quality = 0.0;
        } else {
            s.min_quality = s.min_quality.min(4.0 * 3f64.sqrt() * area / sides);
        }
        for k in 0..3 {
            let (a, b) = (w[k], w[(k + 1) % 3]);
            edges.entry((a.min(b), a.max(b))).or_default()[usize::from(a > b)] += 1;
        }
    }
    for [f, b] in edges.into_values() {
        match f + b {
            1 => s.boundary_edges += 1,
            2 if f != 1 => s.misoriented_edges += 1,
            2 => {}
            _ => s.non_manifold_edges += 1,
        }
    }
    s
}
