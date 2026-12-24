//! A body's mesh divided by the feature that made each face, so that the
//! viewport can pick and highlight features of one solid. The share of a
//! feature with many faces is cut into several shapes, so that a change to a
//! few of its faces builds and uploads only the shapes holding them.

use std::collections::BTreeMap;

use mf_tess::{FaceMesh, Mesh, Tessellation};
use mf_topo::{Body, EdgeId, FaceId};

use crate::hash::Fnv128;

/// Marker hashed before the meshes, so that the key of a part of a body
/// cannot be mistaken for the key of a whole body.
const SPLIT_KEY_DOMAIN: &[u8] = b"manifold split mesh 2";

/// A feature with more faces than this is shown as several shapes.
const WHOLE_UP_TO: usize = 256;
/// Fewest and most faces of one of those shapes.
const CHUNK: (usize, usize) = (64, 384);
/// One face in about this many ends a shape. Which one depends on the face
/// itself, so that a change moves only the boundaries around it.
const BOUNDARY: u128 = 96;

/// The faces and edges that go to one shape.
struct Group {
    feature: u64,
    faces: Vec<FaceId>,
    edges: Vec<EdgeId>,
}

/// The feature that made a face; 0 for an unnamed face.
fn feature_of(body: &Body, face: FaceId) -> u64 {
    body.face(face)
        .and_then(|f| f.name)
        .map_or(0, |n| n.origin.feature)
}

fn face_hash(face: &FaceMesh) -> u128 {
    *face.tag.get_or_init(|| {
        let mut hash = Fnv128::default();
        hash.update(&(face.positions.len() as u64).to_le_bytes());
        hash.update(&(face.triangles.len() as u64).to_le_bytes());
        for p in face.positions.iter().chain(&face.normals).flatten() {
            hash.update(&p.to_le_bytes());
        }
        for i in face.triangles.iter().flatten() {
            hash.update(&i.to_le_bytes());
        }
        hash.finish()
    })
}

/// The faces of each feature, cut into shapes, and every edge with the shape
/// of the first of its faces.
fn groups(body: &Body, finest: &[std::sync::Arc<FaceMesh>]) -> Vec<Group> {
    let mut by_feature: BTreeMap<u64, Vec<FaceId>> = BTreeMap::new();
    for face in body.face_ids() {
        by_feature
            .entry(feature_of(body, face))
            .or_default()
            .push(face);
    }
    let mut out = Vec::new();
    let mut group_of = vec![0_usize; body.face_ids().len()];
    for (feature, faces) in by_feature {
        let cut = faces.len() > WHOLE_UP_TO;
        let mut held = Vec::new();
        for (at, &face) in faces.iter().enumerate() {
            group_of[face.index()] = out.len();
            held.push(face);
            let ends = cut
                && held.len() >= CHUNK.0
                && (held.len() >= CHUNK.1
                    || finest
                        .get(face.index())
                        .is_some_and(|f| face_hash(f).is_multiple_of(BOUNDARY)));
            if ends || at + 1 == faces.len() {
                out.push(Group {
                    feature,
                    faces: std::mem::take(&mut held),
                    edges: Vec::new(),
                });
            }
        }
    }
    let mut placed = vec![false; body.edge_ids().len()];
    for face in body.face_ids() {
        for edge in body.edges_of_face(face) {
            if let Some(seen) = placed.get_mut(edge.index())
                && !std::mem::replace(seen, true)
                && let Some(group) = out.get_mut(group_of[face.index()])
            {
                group.edges.push(edge);
            }
        }
    }
    for group in &mut out {
        group.edges.sort_unstable();
    }
    out
}

/// The points of an edge in a mesh of the body, whose ranges are in id order.
fn line(mesh: &Mesh, edge: EdgeId) -> Option<&[[f32; 3]]> {
    let (id, range) = mesh.edge_ranges.get(edge.index())?;
    debug_assert_eq!(*id, edge);
    mesh.edge_lines
        .get(range.start as usize..range.end as usize)
}

/// Hash of everything [`extract`] would put in the meshes of a group.
fn key(levels: &[Tessellation], group: &Group) -> u128 {
    let mut hash = Fnv128::default();
    hash.update(SPLIT_KEY_DOMAIN);
    for level in levels {
        hash.update(&(group.faces.len() as u64).to_le_bytes());
        for face in &group.faces {
            if let Some(mesh) = level.faces.get(face.index()) {
                hash.update(&face_hash(mesh).to_le_bytes());
            }
        }
        for &edge in &group.edges {
            let points = line(&level.mesh, edge).unwrap_or_default();
            hash.update(&(points.len() as u64).to_le_bytes());
            for x in points.iter().flatten() {
                hash.update(&x.to_le_bytes());
            }
        }
    }
    hash.finish()
}

fn u32_of(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// The part of a level belonging to a group. Faces and edges are renumbered
/// from 0 in body order, so that equal parts give equal bytes.
fn extract(level: &Tessellation, group: &Group) -> Mesh {
    let mut out = Mesh::default();
    for (local, face) in (0..).zip(&group.faces) {
        let Some(part) = level.faces.get(face.index()) else {
            continue;
        };
        let start = u32_of(out.indices.len());
        let base = u32_of(out.positions.len());
        out.positions.extend_from_slice(&part.positions);
        out.normals.extend_from_slice(&part.normals);
        out.indices
            .extend(part.triangles.iter().flatten().map(|&i| i + base));
        out.face_ranges
            .push((FaceId(local), start..u32_of(out.indices.len())));
    }
    for (local, &edge) in (0..).zip(&group.edges) {
        let Some(points) = line(&level.mesh, edge) else {
            continue;
        };
        let start = u32_of(out.edge_lines.len());
        out.edge_lines.extend_from_slice(points);
        out.edge_ranges
            .push((EdgeId(local), start..u32_of(out.edge_lines.len())));
    }
    out.compute_bounds();
    out
}

/// One shape of a body: the feature it belongs to, the hash of its content
/// and, unless it is `known` already, its meshes.
pub(crate) type Share = (u64, u128, Option<Vec<Mesh>>);

/// The shapes of the levels of detail of `body`, in ascending feature order
/// and body order within a feature.
pub(crate) fn split(
    body: &Body,
    levels: &[Tessellation],
    known: &dyn Fn(u128) -> bool,
) -> Vec<Share> {
    let finest = levels.first().map_or(&[][..], |l| &l.faces);
    groups(body, finest)
        .iter()
        .map(|group| {
            let hash = key(levels, group);
            let meshes = (!known(hash)).then(|| levels.iter().map(|l| extract(l, group)).collect());
            (group.feature, hash, meshes)
        })
        .collect()
}
