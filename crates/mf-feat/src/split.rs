//! A body's mesh divided by the feature that made each face, so that the
//! viewport can pick and highlight features of one solid.

use std::collections::BTreeMap;

use mf_tess::{Mesh, TessError};
use mf_topo::{Body, EdgeId, FaceId};

use crate::hash::Fnv128;

/// Marker hashed before the meshes, so that the key of a part of a body
/// cannot be mistaken for the key of a whole body.
const SPLIT_KEY_DOMAIN: &[u8] = b"manifold split mesh";

/// The faces and edges that go to one feature.
#[derive(Default)]
struct Group {
    faces: Vec<FaceId>,
    edges: Vec<EdgeId>,
}

/// The feature that made a face; 0 for an unnamed face.
fn feature_of(body: &Body, face: FaceId) -> u64 {
    body.face(face)
        .and_then(|f| f.name)
        .map_or(0, |n| n.origin.feature)
}

/// Faces by feature, and every edge with the first of its faces.
fn groups(body: &Body) -> BTreeMap<u64, Group> {
    let mut out: BTreeMap<u64, Group> = BTreeMap::new();
    let mut placed = vec![false; body.edge_ids().len()];
    for face in body.face_ids() {
        let group = out.entry(feature_of(body, face)).or_default();
        group.faces.push(face);
        for edge in body.edges_of_face(face) {
            if let Some(seen) = placed.get_mut(edge.index())
                && !std::mem::replace(seen, true)
            {
                group.edges.push(edge);
            }
        }
    }
    out
}

fn u32_of(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// The part of `mesh` belonging to a group. Faces and edges are renumbered
/// from 0 in body order, so that equal parts give equal bytes.
fn extract(mesh: &Mesh, group: &Group) -> Result<Mesh, TessError> {
    let faces: BTreeMap<FaceId, std::ops::Range<u32>> = mesh.face_ranges.iter().cloned().collect();
    let edges: BTreeMap<EdgeId, std::ops::Range<u32>> = mesh.edge_ranges.iter().cloned().collect();
    let mut out = Mesh::default();
    let mut vertex = vec![u32::MAX; mesh.positions.len()];
    for (local, face) in (0..).zip(&group.faces) {
        let Some(range) = faces.get(face) else {
            continue;
        };
        let start = u32_of(out.indices.len());
        for &i in &mesh.indices[range.start as usize..range.end as usize] {
            let at = &mut vertex[i as usize];
            if *at == u32::MAX {
                *at = u32_of(out.positions.len());
                out.positions.push(mesh.positions[i as usize]);
                out.normals.push(mesh.normals[i as usize]);
            }
            out.indices.push(*at);
        }
        out.face_ranges
            .push((FaceId(local), start..u32_of(out.indices.len())));
    }
    let mut sorted = group.edges.clone();
    sorted.sort_unstable();
    for (local, edge) in (0..).zip(&sorted) {
        let Some(range) = edges.get(edge) else {
            continue;
        };
        let start = u32_of(out.edge_lines.len());
        out.edge_lines
            .extend_from_slice(&mesh.edge_lines[range.start as usize..range.end as usize]);
        out.edge_ranges
            .push((EdgeId(local), start..u32_of(out.edge_lines.len())));
    }
    // Reading the bytes back computes the bounds the same way a display
    // cache read from a file does.
    Mesh::from_bytes(&out.to_bytes())
}

/// Each feature's share of the levels of detail of `body`, with the content
/// hash of the share, in ascending feature order.
pub(crate) fn split(
    body: &Body,
    levels: &[Mesh],
) -> Result<Vec<(u64, u128, Vec<Mesh>)>, TessError> {
    groups(body)
        .iter()
        .map(|(&feature, group)| {
            let meshes = levels
                .iter()
                .map(|mesh| extract(mesh, group))
                .collect::<Result<Vec<_>, _>>()?;
            let mut hash = Fnv128::default();
            hash.update(SPLIT_KEY_DOMAIN);
            for mesh in &meshes {
                hash.update(&mesh.to_bytes());
            }
            Ok((feature, hash.finish(), meshes))
        })
        .collect()
}
