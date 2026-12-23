//! The elements of blend and corner names.

use mf_topo::{Body, EdgeId, FaceId, FaceName, NameIndex, Role, VertexId};

/// FNV-1a, which does not change between builds.
fn hash(words: impl IntoIterator<Item = u64>) -> u64 {
    words
        .into_iter()
        .flat_map(u64::to_le_bytes)
        .fold(0xcbf2_9ce4_8422_2325, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
}

/// What a blend's element is made from, for each face. The instance marker is
/// given only for a copy, so that the blends of originals keep their names.
fn words(n: &FaceName) -> Vec<u64> {
    let role = match n.origin.role {
        Role::Primitive => 0,
        Role::StartCap => 1,
        Role::EndCap => 2,
        Role::Side => 3,
        Role::Blend => 4,
        Role::Other(k) => 0x1_0000 + u64::from(k),
    };
    let mut out = vec![n.origin.feature, role, n.origin.element, u64::from(n.piece)];
    if n.origin.instance != 0 {
        out.push(n.origin.instance);
    }
    out
}

pub(super) fn edge_element(
    names: &NameIndex,
    edge: EdgeId,
    faces: [FaceId; 2],
    body: &Body,
) -> u64 {
    match names.name_of_edge(edge) {
        Some(n) => hash(n.faces.iter().flat_map(words).chain([u64::from(n.piece)])),
        // Unnamed input: the ids are all there is.
        None => hash(
            faces
                .map(|f| u64::from(f.0))
                .into_iter()
                .chain([u64::from(edge.0), body.edge_ids().len() as u64]),
        ),
    }
}

pub(super) fn vertex_element(names: &NameIndex, v: VertexId) -> u64 {
    match names.name_of_vertex(v) {
        Some(n) => hash(
            n.faces
                .iter()
                .flat_map(words)
                .chain([u64::from(n.piece), 1]),
        ),
        None => hash([u64::from(v.0), 1]),
    }
}
