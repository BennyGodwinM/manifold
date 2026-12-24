//! Whether the vertices of a body stand clear of one another and of the edges
//! they do not end. Where they do, what an operation does in one place cannot
//! merge or split anything of the body in another, however its points are
//! rounded together.

use mf_geom::{Curve3, ParamCurve};
use mf_math::{Aabb3, DVec3, Interval, Tol};

use crate::body::Body;
use crate::bvh::Bvh;
use crate::ids::{EdgeId, FaceId, VertexId};

/// Tolerances a vertex must keep from others.
const CLEAR: f64 = 4.0;
/// New vertices and edges beyond which the answer is not carried over: a cost
/// trade-off only, the answer is the same when asked for later.
const MOST_NEW: usize = 256;

impl Body {
    /// Whether no vertex is within four linear tolerances of another or of an
    /// edge that neither starts nor ends at it. Found once and kept.
    pub fn is_separated(&self, tol: &Tol) -> bool {
        let kept = self
            .cache
            .separated
            .get_or_init(|| (tol.linear, apart(self, tol)));
        if kept.0 == tol.linear {
            kept.1
        } else {
            apart(self, tol)
        }
    }

    /// Keeps the answer for a body that copies the rest from `base`, looking
    /// only at what is new.
    pub(crate) fn inherit_separated(&self, base: &Body, vertices: &[VertexId], edges: &[EdgeId]) {
        let Some(&(linear, true)) = base.cache.separated.get() else {
            return;
        };
        // Where much is new, looking at it piece by piece costs more than the
        // whole, which is then left to whoever asks.
        if vertices.len() + edges.len() > MOST_NEW {
            return;
        }
        let tol = Tol {
            linear,
            ..Tol::default()
        };
        if new_apart(self, vertices, edges, &tol) {
            let _ = self.cache.separated.set((linear, true));
        }
    }
}

/// Whether vertex `v` stands clear of edge `e`, whose box is `bounds`.
fn clear_of(body: &Body, v: usize, e: usize, bounds: &Aabb3, tol: &Tol) -> bool {
    let edge = &body.data.edges[e];
    let p = body.data.vertices[v].point;
    edge.start.index() == v
        || edge.end.index() == v
        || !bounds.contains(p)
        || distance(&edge.curve, edge.range, p, tol) > CLEAR * tol.linear
}

/// How far `p` is from the curve over `range`.
fn distance(curve: &Curve3, range: Interval, p: DVec3, tol: &Tol) -> f64 {
    let near = curve.closest_point(p, tol);
    let mut t = near.t;
    if let Some(period) = curve.period() {
        t = range.lo + (t - range.lo).rem_euclid(period);
    }
    if range.contains_exact(t) {
        near.distance
    } else {
        let end = |t: f64| curve.eval(t).distance(p);
        end(range.lo).min(end(range.hi))
    }
}

fn point_box(p: DVec3, by: f64) -> Aabb3 {
    Aabb3::from_points([p]).inflate(by)
}

fn apart(body: &Body, tol: &Tol) -> bool {
    let near = CLEAR * tol.linear;
    let points: Vec<DVec3> = body.data.vertices.iter().map(|v| v.point).collect();
    let tree = Bvh::new(points.iter().map(|&p| point_box(p, 0.0)).collect());
    let mut found = Vec::new();
    for (i, &p) in points.iter().enumerate() {
        let query = point_box(p, near);
        found.clear();
        tree.visit(|b| b.intersects(&query), &mut found);
        if found
            .iter()
            .any(|&j| j != i && points[j].distance(p) <= near)
        {
            return false;
        }
    }
    (0..body.data.edges.len()).all(|e| {
        let Some(bounds) = body.edge_bounds(EdgeId::from_index(e)) else {
            return false;
        };
        let bounds = bounds.inflate(near);
        found.clear();
        tree.visit(|b| b.intersects(&bounds), &mut found);
        found.iter().all(|&v| clear_of(body, v, e, &bounds, tol))
    })
}

/// Looks at each new entity against what lies near it. One pass over the body
/// picks out the vertices and faces near any of them.
fn new_apart(body: &Body, vertices: &[VertexId], edges: &[EdgeId], tol: &Tol) -> bool {
    let near = CLEAR * tol.linear;
    let d = &body.data;
    let mut boxes = Vec::with_capacity(edges.len());
    for &e in edges {
        let Some(bounds) = body.edge_bounds(e) else {
            return false;
        };
        boxes.push(bounds.inflate(near));
    }
    let points = vertices.iter().map(|v| d.vertices[v.index()].point);
    let region = boxes.iter().fold(
        points.fold(Aabb3::EMPTY, |b, p| b.union(&point_box(p, near))),
        |b, e| b.union(e),
    );
    let close: Vec<usize> = (0..d.vertices.len())
        .filter(|&v| region.contains(d.vertices[v].point))
        .collect();
    let mut faces = Vec::new();
    for f in 0..d.faces.len() {
        let Some(kept) = body.face_geometry(FaceId::from_index(f)) else {
            return false;
        };
        if kept.edges.inflate(near).intersects(&region) {
            faces.push((f, kept.edges.inflate(near)));
        }
    }
    for &v in vertices {
        let p = d.vertices[v.index()].point;
        let at = |&i: &usize| i != v.index() && d.vertices[i].point.distance(p) <= near;
        if close.iter().any(at) {
            return false;
        }
        // Edges run within the box of a face they bound.
        for &(f, _) in faces.iter().filter(|x| x.1.contains(p)) {
            for &l in &d.faces[f].loops {
                for c in body.coedges_of_loop(l) {
                    if let Some(e) = d.coedges[c.index()].edge
                        && !body.edge_bounds(e).is_some_and(|b| {
                            clear_of(body, v.index(), e.index(), &b.inflate(near), tol)
                        })
                    {
                        return false;
                    }
                }
            }
        }
    }
    edges.iter().zip(&boxes).all(|(&e, bounds)| {
        close
            .iter()
            .all(|&v| clear_of(body, v, e.index(), bounds, tol))
    })
}
