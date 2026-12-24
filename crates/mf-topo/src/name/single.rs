//! The names of single edges and vertices, as the whole index would give them.

use std::collections::BTreeSet;

use mf_geom::ParamCurve;
use mf_math::Tol;

use super::pieces::{Adjacency, edge_key, number, vertex_key};
use super::{EdgeName, FaceName, VertexName};
use crate::body::{Body, BodyData};
use crate::ids::{EdgeId, FaceId, VertexId};

/// The piece numbers of the edges in `group`, those between the faces named
/// `faces`.
pub(super) fn edge_pieces(
    data: &BodyData,
    adjacency: &Adjacency,
    faces: [FaceName; 2],
    group: &[usize],
    tol: &Tol,
) -> Vec<(usize, u32)> {
    let name = |f: &FaceId| data.faces[f.index()].name;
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
    let key = |e: usize| edge_key(data, adjacency, EdgeId::from_index(e), &faces, tol);
    number(group, others, key)
}

/// The adjacency of the edges and vertices marked only; the rest stay empty.
fn adjacency_of(d: &BodyData, edges: &[bool], vertices: &[bool]) -> Adjacency {
    let mut a = Adjacency {
        edge_faces: vec![Vec::new(); d.edges.len()],
        edge_uv: vec![Vec::new(); d.edges.len()],
        vertex_faces: vec![BTreeSet::new(); d.vertices.len()],
        vertex_uv: vec![Vec::new(); d.vertices.len()],
    };
    for c in &d.coedges {
        let face = d.loops[c.loop_.index()].face;
        let at = |s: f64| (face, c.pcurve.eval(s));
        if let Some(e) = c.edge {
            if edges[e.index()] {
                a.edge_faces[e.index()].push(face);
                a.edge_uv[e.index()].push(at(c.pcurve_range.mid()));
            }
            let e = &d.edges[e.index()];
            for v in [e.start, e.end] {
                if vertices[v.index()] {
                    a.vertex_faces[v.index()].insert(face);
                }
            }
            let start = if c.reversed { e.end } else { e.start };
            if vertices[start.index()] {
                a.vertex_uv[start.index()].push(at(c.pcurve_range.lo));
            }
        }
        if let Some(v) = c.vertex
            && vertices[v.index()]
        {
            a.vertex_faces[v.index()].insert(face);
            a.vertex_uv[v.index()].push(at(c.pcurve_range.mid()));
        }
    }
    a
}

/// The name [`NameIndex`](super::NameIndex) gives one edge, without naming the
/// whole body.
pub(super) fn one_edge_name(body: &Body, edge: EdgeId, tol: &Tol) -> Option<EdgeName> {
    let data = &body.data;
    data.edges.get(edge.index())?;
    let name = |f: FaceId| data.faces[f.index()].name;
    // The first two faces on each edge, and how many there are.
    let mut uses: Vec<([FaceId; 2], usize)> = vec![([FaceId(0); 2], 0); data.edges.len()];
    for c in &data.coedges {
        if let Some(e) = c.edge {
            let u = &mut uses[e.index()];
            if u.1 < 2 {
                u.0[u.1] = data.loops[c.loop_.index()].face;
            }
            u.1 += 1;
        }
    }
    let pair = |(f, n): ([FaceId; 2], usize)| match n {
        1 => name(f[0]).map(|a| [a, a]),
        2 => name(f[0])
            .zip(name(f[1]))
            .map(|(a, b)| [a.min(b), a.max(b)]),
        _ => None,
    };
    let faces = pair(uses[edge.index()])?;
    let group: Vec<usize> = (0..uses.len())
        .filter(|&e| pair(uses[e]) == Some(faces))
        .collect();
    let mut edges = vec![false; data.edges.len()];
    let mut vertices = vec![false; data.vertices.len()];
    for &e in &group {
        edges[e] = true;
        vertices[data.edges[e].start.index()] = true;
        vertices[data.edges[e].end.index()] = true;
    }
    let adjacency = adjacency_of(data, &edges, &vertices);
    let piece = edge_pieces(data, &adjacency, faces, &group, tol)
        .into_iter()
        .find(|p| p.0 == edge.index())?
        .1;
    Some(EdgeName { faces, piece })
}

/// The same for one vertex.
pub(super) fn one_vertex_name(body: &Body, vertex: VertexId, tol: &Tol) -> Option<VertexName> {
    let data = &body.data;
    data.vertices.get(vertex.index())?;
    let all = vec![false; data.edges.len()];
    let every = vec![true; data.vertices.len()];
    let round = adjacency_of(data, &all, &every);
    let names_at = |v: usize| -> Option<Vec<FaceName>> {
        let names: Option<Vec<FaceName>> = round.vertex_faces[v]
            .iter()
            .map(|f| data.faces[f.index()].name)
            .collect();
        names
            .filter(|n| !n.is_empty())
            .map(|n| VertexName::new(n, 0).faces)
    };
    let faces = names_at(vertex.index())?;
    let group: Vec<usize> = (0..data.vertices.len())
        .filter(|&v| names_at(v).as_ref() == Some(&faces))
        .collect();
    let key = |v: usize| vertex_key(data, &round, VertexId::from_index(v), &faces, tol);
    let piece = number(&group, |_| (), key)
        .into_iter()
        .find(|p| p.0 == vertex.index())?
        .1;
    Some(VertexName { faces, piece })
}
