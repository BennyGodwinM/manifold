//! Box meshes for the example and the GPU tests.

use glam::DVec3;
use mf_render::{Bounds, MeshData};

/// A flat-shaded box with its twelve edges.
pub fn box_mesh(min: [f32; 3], max: [f32; 3]) -> (MeshData, Bounds) {
    let mut mesh = MeshData::default();
    add_box(&mut mesh, min, max);
    let corner = |c: [f32; 3]| DVec3::new(c[0].into(), c[1].into(), c[2].into());
    (mesh, Bounds::new(corner(min), corner(max)))
}

/// Appends a box to a mesh.
pub fn add_box(mesh: &mut MeshData, min: [f32; 3], max: [f32; 3]) {
    let corner = |i: usize| -> [f32; 3] {
        std::array::from_fn(|axis| {
            if i & (1 << axis) == 0 {
                min[axis]
            } else {
                max[axis]
            }
        })
    };
    for axis in 0..3 {
        for side in 0..2 {
            let (u, v) = (1 << ((axis + 1) % 3), 1 << ((axis + 2) % 3));
            let start = side << axis;
            let base = mesh.positions.len() as u32;
            let mut normal = [0.0; 3];
            normal[axis] = if side == 0 { -1.0 } else { 1.0 };
            for c in [start, start | u, start | u | v, start | v] {
                mesh.positions.push(corner(c));
                mesh.normals.push(normal);
            }
            mesh.indices
                .extend([0, 1, 2, 0, 2, 3].map(|i: u32| base + i));
        }
        for i in (0..8).filter(|i| i & (1 << axis) == 0) {
            mesh.edge_lines.extend([corner(i), corner(i | (1 << axis))]);
        }
    }
}
