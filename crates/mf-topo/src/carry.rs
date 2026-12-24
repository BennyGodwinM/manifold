//! Faces that an operation carries over unchanged. Whether a face passes the
//! checks on its own depends only on its surface, its sense, its loops (the
//! pcurves and their ranges and senses), the curves and ranges of its edges,
//! the points of its vertices and which of its coedges share an edge or a
//! vertex. A face that agrees in all of these with a face of a checked body
//! passes them too, and need not be looked at again.

use std::collections::BTreeMap;

use mf_geom::{ParamCurve, Surface};

use crate::body::Body;
use crate::ids::{EdgeId, FaceId, LoopId, VertexId};

/// Face `face` of the new body claims to be face `from` of source `source`.
#[derive(Debug, Clone, Copy)]
pub struct Carried {
    /// Face of the body being built.
    pub face: FaceId,
    /// Index into the sources.
    pub source: usize,
    /// Face of that source.
    pub from: FaceId,
}

/// A one-to-one pairing of ids built up as they are met.
struct Pairing<I>(BTreeMap<I, I>, BTreeMap<I, I>);

impl<I: Ord + Copy> Pairing<I> {
    fn new() -> Self {
        Pairing(BTreeMap::new(), BTreeMap::new())
    }

    fn pair(&mut self, here: I, there: I) -> bool {
        *self.0.entry(here).or_insert(there) == there
            && *self.1.entry(there).or_insert(here) == here
    }
}

/// Whether `face` of `body` and `from` of `source` are the same in everything
/// the face checks read.
pub(crate) fn same_face(body: &Body, face: FaceId, source: &Body, from: FaceId) -> bool {
    let (Some(a), Some(b)) = (body.face(face), source.face(from)) else {
        return false;
    };
    if a.reversed != b.reversed || a.loops.len() != b.loops.len() || a.surface != b.surface {
        return false;
    }
    let mut edges = Pairing::new();
    let mut vertices: Pairing<VertexId> = Pairing::new();
    let (d, e) = (body.data(), source.data());
    let mut vertex = |x: VertexId, y: VertexId| {
        vertices.pair(x, y) && d.vertices[x.index()].point == e.vertices[y.index()].point
    };
    for (&l, &m) in a.loops.iter().zip(&b.loops) {
        let mut others = source.coedges_of_loop(m);
        for c in body.coedges_of_loop(l) {
            let Some(o) = others.next() else {
                return false;
            };
            let (c, o) = (&d.coedges[c.index()], &e.coedges[o.index()]);
            if c.reversed != o.reversed || c.pcurve_range != o.pcurve_range || c.pcurve != o.pcurve
            {
                return false;
            }
            match (c.edge, o.edge) {
                (Some(x), Some(y)) => {
                    let (p, q) = (&d.edges[x.index()], &e.edges[y.index()]);
                    let met = edges.0.contains_key(&x);
                    if !edges.pair(x, y)
                        || p.range != q.range
                        || (!met && p.curve != q.curve)
                        || !vertex(p.start, q.start)
                        || !vertex(p.end, q.end)
                    {
                        return false;
                    }
                }
                (None, None) => {
                    if !matches!((c.vertex, o.vertex), (Some(x), Some(y)) if vertex(x, y)) {
                        return false;
                    }
                }
                _ => return false,
            }
        }
        if others.next().is_some() {
            return false;
        }
    }
    true
}

/// A pairing that can be taken back to an earlier state.
#[derive(Default)]
struct Trial {
    edges: (BTreeMap<EdgeId, EdgeId>, BTreeMap<EdgeId, EdgeId>),
    vertices: (BTreeMap<VertexId, VertexId>, BTreeMap<VertexId, VertexId>),
    added_edges: Vec<(EdgeId, EdgeId)>,
    added_vertices: Vec<(VertexId, VertexId)>,
}

impl Trial {
    fn pair<I: Ord + Copy>(
        maps: &mut (BTreeMap<I, I>, BTreeMap<I, I>),
        added: &mut Vec<(I, I)>,
        here: I,
        there: I,
    ) -> bool {
        match (maps.0.get(&here), maps.1.get(&there)) {
            (None, None) => {
                maps.0.insert(here, there);
                maps.1.insert(there, here);
                added.push((here, there));
                true
            }
            (a, b) => a == Some(&there) && b == Some(&here),
        }
    }

    fn keep(&mut self) {
        self.added_edges.clear();
        self.added_vertices.clear();
    }

    fn take_back(&mut self) {
        for (a, b) in self.added_edges.drain(..) {
            self.edges.0.remove(&a);
            self.edges.1.remove(&b);
        }
        for (a, b) in self.added_vertices.drain(..) {
            self.vertices.0.remove(&a);
            self.vertices.1.remove(&b);
        }
    }

    /// Whether loop `l` of `body` is loop `m` of `source`, coedge for coedge
    /// from the first.
    fn same(&mut self, body: &Body, l: LoopId, source: &Body, m: LoopId) -> bool {
        let (d, e) = (body.data(), source.data());
        let mut others = source.coedges_of_loop(m);
        for c in body.coedges_of_loop(l) {
            let Some(o) = others.next() else {
                return false;
            };
            let (c, o) = (&d.coedges[c.index()], &e.coedges[o.index()]);
            if c.reversed != o.reversed || c.pcurve_range != o.pcurve_range || c.pcurve != o.pcurve
            {
                return false;
            }
            let mut vertex = |x: VertexId, y: VertexId| {
                d.vertices[x.index()].point == e.vertices[y.index()].point
                    && Self::pair(&mut self.vertices, &mut self.added_vertices, x, y)
            };
            let agrees = match (c.edge, o.edge) {
                (Some(x), Some(y)) => {
                    let (p, q) = (&d.edges[x.index()], &e.edges[y.index()]);
                    p.range == q.range
                        && vertex(p.start, q.start)
                        && vertex(p.end, q.end)
                        && p.curve == q.curve
                        && Self::pair(&mut self.edges, &mut self.added_edges, x, y)
                }
                (None, None) => matches!((c.vertex, o.vertex), (Some(x), Some(y)) if vertex(x, y)),
                _ => false,
            };
            if !agrees {
                return false;
            }
        }
        others.next().is_none()
    }
}

/// Where the first pcurve of a loop starts, and whether the loop is the outer
/// one.
fn start(body: &Body, l: LoopId, rank: usize) -> Option<(u64, u64, bool)> {
    let c = body.coedge(body.loop_(l)?.first_coedge)?;
    let p = c.pcurve.eval(c.pcurve_range.lo);
    Some((p.x.to_bits(), p.y.to_bits(), rank == 0))
}

/// The loops of a changed face that are loops of `from` unchanged, on the same
/// surface in the same sense, with the same edges and vertices shared between
/// them. What the checks say of such a loop alone, and of two of them
/// together, they have said of the original already. Only planes and
/// cylinders, where the tolerance in parameters is the same everywhere.
///
/// Loops marked in `already` are known to be such and are not looked at.
pub(crate) fn same_loops(
    body: &Body,
    face: FaceId,
    source: &Body,
    from: FaceId,
    already: &[bool],
) -> Vec<LoopId> {
    let (Some(a), Some(b)) = (body.face(face), source.face(from)) else {
        return Vec::new();
    };
    // Few enough coedges that no face can run out of the comparisons the
    // placement of loops is allowed.
    let coedges = body.data().coedges.len();
    if a.reversed != b.reversed
        || !matches!(a.surface, Surface::Plane(_) | Surface::Cylinder(_))
        || a.surface != b.surface
        || coedges > MOST_COEDGES
    {
        return Vec::new();
    }
    let mut starts: BTreeMap<(u64, u64, bool), Vec<LoopId>> = BTreeMap::new();
    for (rank, &m) in b.loops.iter().enumerate() {
        if let Some(key) = start(source, m, rank) {
            starts.entry(key).or_default().push(m);
        }
    }
    let mut trial = Trial::default();
    let mut out = Vec::new();
    for (rank, &l) in a.loops.iter().enumerate() {
        if already.get(l.index()) == Some(&true) {
            continue;
        }
        let candidates = start(body, l, rank).and_then(|k| starts.get_mut(&k));
        let Some(candidates) = candidates else {
            continue;
        };
        for i in 0..candidates.len() {
            if trial.same(body, l, source, candidates[i]) {
                trial.keep();
                candidates.swap_remove(i);
                out.push(l);
                break;
            }
            trial.take_back();
        }
    }
    out
}

/// Above this many coedges loops are always examined afresh.
const MOST_COEDGES: usize = 200_000;
