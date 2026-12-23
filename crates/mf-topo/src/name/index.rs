//! Derived edge and vertex names, and lookup by name.

use std::collections::BTreeMap;

use mf_math::Tol;

use super::pieces::{Adjacency, edge_key, number, vertex_key};
use super::{EdgeName, FaceName, Origin, Role, SubShapeName, VertexName};
use crate::body::Body;
use crate::ids::{EdgeId, FaceId, VertexId};

/// The id of any sub-shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SubShapeId {
    /// A face.
    Face(FaceId),
    /// An edge.
    Edge(EdgeId),
    /// A vertex.
    Vertex(VertexId),
}

/// What became of a stored reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    /// The name exists.
    Exact(SubShapeId),
    /// The name is gone but sub-shapes of the same origins exist, listed in
    /// name order. The caller should report the changed reference.
    Moved(Vec<SubShapeId>),
    /// Nothing of the same origins is left.
    Lost,
}

/// The names of one body, built once. A sub-shape has no name if a face that
/// names it has none.
#[derive(Debug, Clone)]
pub struct NameIndex {
    faces: Table<FaceId, FaceName>,
    edges: Table<EdgeId, EdgeName>,
    vertices: Table<VertexId, VertexName>,
}

#[derive(Debug, Clone)]
struct Table<I, N> {
    names: Vec<Option<N>>,
    ids: BTreeMap<N, I>,
}

impl<I: Copy, N: Ord + Clone> Table<I, N> {
    fn new(names: Vec<Option<N>>, id: fn(usize) -> I) -> Self {
        let mut ids = BTreeMap::new();
        for (i, n) in names.iter().enumerate() {
            if let Some(n) = n {
                ids.entry(n.clone()).or_insert_with(|| id(i));
            }
        }
        Table { names, ids }
    }

    fn name(&self, i: usize) -> Option<&N> {
        self.names.get(i)?.as_ref()
    }

    fn resolve(
        &self,
        name: &N,
        origins: impl Fn(&N) -> Vec<Origin>,
        // Whether the stored name numbers one face of several.
        grouped: impl Fn(&N) -> bool,
        wrap: fn(I) -> SubShapeId,
    ) -> Resolution {
        if let Some(&id) = self.ids.get(name) {
            return Resolution::Exact(wrap(id));
        }
        let matching = |same: &dyn Fn(&N) -> bool| -> Vec<SubShapeId> {
            self.ids
                .iter()
                .filter(|(n, _)| same(n))
                .map(|(_, &id)| wrap(id))
                .collect()
        };
        let wanted = origins(name);
        let mut found = matching(&|n| origins(n) == wanted);
        // A shell wall asked for by the plain element of its outer face also
        // answers to the marked elements that share its low half.
        let plain = wanted.iter().all(|&o| low_half(o) == o);
        if plain && (found.is_empty() || grouped(name)) {
            found = matching(&|n| {
                let mut o: Vec<Origin> = origins(n).into_iter().map(low_half).collect();
                o.sort_unstable();
                o.dedup();
                o == wanted
            });
        }
        if found.is_empty() {
            Resolution::Lost
        } else {
            Resolution::Moved(found)
        }
    }
}

/// An origin with a shell wall's element cut to its low half.
fn low_half(mut o: Origin) -> Origin {
    if o.role == Role::SHELL {
        o.element &= 0xFFFF_FFFF;
    }
    o
}

/// The distinct origins of `faces`: splitting a face changes how many of its
/// pieces meet at an edge or vertex, not this.
fn sorted_origins(faces: &[FaceName]) -> Vec<Origin> {
    let mut out: Vec<Origin> = faces.iter().map(|f| f.origin).collect();
    out.sort_unstable();
    out.dedup();
    out
}

impl NameIndex {
    /// Derives the names of `body`; `tol` is used to order edges and vertices
    /// that the same faces name.
    pub fn new(body: &Body, tol: &Tol) -> Self {
        let data = &body.data;
        let adjacency = Adjacency::new(data);
        let face_names: Vec<Option<FaceName>> = data.faces.iter().map(|f| f.name).collect();
        let name = |f: &FaceId| face_names[f.index()];

        let mut pairs: BTreeMap<[FaceName; 2], Vec<usize>> = BTreeMap::new();
        for (i, uses) in adjacency.edge_faces.iter().enumerate() {
            let pair = match uses.as_slice() {
                [a] => name(a).map(|a| (a, a)),
                [a, b] => name(a).zip(name(b)),
                _ => None,
            };
            if let Some((a, b)) = pair {
                pairs
                    .entry(EdgeName::new(a, b, 0).faces)
                    .or_default()
                    .push(i);
            }
        }
        let mut edge_names = vec![None; data.edges.len()];
        for (faces, group) in pairs {
            let others = |e: usize| {
                let e = &data.edges[e];
                let mut out: Vec<Option<FaceName>> = [e.start, e.end]
                    .iter()
                    .flat_map(|v| &adjacency.vertex_faces[v.index()])
                    .map(name)
                    .filter(|n| n.is_none_or(|n| !faces.contains(&n)))
                    .collect();
                out.sort_unstable();
                out.dedup();
                out
            };
            let key = |e: usize| edge_key(data, &adjacency, EdgeId::from_index(e), &faces, tol);
            for (e, piece) in number(&group, others, key) {
                edge_names[e] = Some(EdgeName { faces, piece });
            }
        }

        let mut meetings: BTreeMap<Vec<FaceName>, Vec<usize>> = BTreeMap::new();
        for (i, faces) in adjacency.vertex_faces.iter().enumerate() {
            let names: Option<Vec<FaceName>> = faces.iter().map(name).collect();
            if let Some(names) = names.filter(|n| !n.is_empty()) {
                meetings
                    .entry(VertexName::new(names, 0).faces)
                    .or_default()
                    .push(i);
            }
        }
        let mut vertex_names = vec![None; data.vertices.len()];
        for (faces, group) in meetings {
            let key = |v: usize| vertex_key(data, &adjacency, VertexId::from_index(v), &faces, tol);
            for (v, piece) in number(&group, |_| (), key) {
                vertex_names[v] = Some(VertexName {
                    faces: faces.clone(),
                    piece,
                });
            }
        }
        NameIndex {
            faces: Table::new(face_names, FaceId::from_index),
            edges: Table::new(edge_names, EdgeId::from_index),
            vertices: Table::new(vertex_names, VertexId::from_index),
        }
    }

    /// Name of a face.
    pub fn name_of_face(&self, id: FaceId) -> Option<&FaceName> {
        self.faces.name(id.index())
    }

    /// Name of an edge.
    pub fn name_of_edge(&self, id: EdgeId) -> Option<&EdgeName> {
        self.edges.name(id.index())
    }

    /// Name of a vertex.
    pub fn name_of_vertex(&self, id: VertexId) -> Option<&VertexName> {
        self.vertices.name(id.index())
    }

    /// The face with this name.
    pub fn face_by_name(&self, name: &FaceName) -> Option<FaceId> {
        self.faces.ids.get(name).copied()
    }

    /// The edge with this name.
    pub fn edge_by_name(&self, name: &EdgeName) -> Option<EdgeId> {
        self.edges.ids.get(name).copied()
    }

    /// The vertex with this name.
    pub fn vertex_by_name(&self, name: &VertexName) -> Option<VertexId> {
        self.vertices.ids.get(name).copied()
    }

    /// Finds a stored reference. Candidates of a moved face are those of its
    /// origin; of a moved edge or vertex, those whose faces have the same
    /// distinct origins, pieces ignored. Shell walls stored with the plain
    /// element of the outer face also match walls that have it in the low half
    /// of theirs.
    pub fn resolve(&self, name: &SubShapeName) -> Resolution {
        match name {
            SubShapeName::Face(n) => {
                self.faces
                    .resolve(n, |n| vec![n.origin], |n| n.piece != 0, SubShapeId::Face)
            }
            SubShapeName::Edge(n) => {
                self.edges
                    .resolve(n, |n| sorted_origins(&n.faces), |_| false, SubShapeId::Edge)
            }
            SubShapeName::Vertex(n) => self.vertices.resolve(
                n,
                |n| sorted_origins(&n.faces),
                |_| false,
                SubShapeId::Vertex,
            ),
        }
    }
}
