//! Canonical piece numbers; the rules are listed in the parent module.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use mf_geom::{ParamCurve, ParamSurface};
use mf_math::{DVec2, DVec3, Tol};

use super::{FaceName, Origin};
use crate::body::{Body, BodyData, periods};
use crate::ids::{EdgeId, FaceId, VertexId};

/// Which faces touch each edge and vertex, and where in their parameter
/// spaces, gathered in one pass.
pub(super) struct Adjacency {
    /// One entry per use of the edge.
    pub edge_faces: Vec<Vec<FaceId>>,
    /// The middle of the pcurve of each use of the edge.
    pub edge_uv: Vec<Vec<(FaceId, DVec2)>>,
    /// Distinct faces round the vertex.
    pub vertex_faces: Vec<BTreeSet<FaceId>>,
    /// Where each coedge starting at the vertex starts (the middle of a
    /// degenerate one).
    pub vertex_uv: Vec<Vec<(FaceId, DVec2)>>,
}

impl Adjacency {
    pub(super) fn new(d: &BodyData) -> Self {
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
                a.edge_faces[e.index()].push(face);
                a.edge_uv[e.index()].push(at(c.pcurve_range.mid()));
                let e = &d.edges[e.index()];
                a.vertex_faces[e.start.index()].insert(face);
                a.vertex_faces[e.end.index()].insert(face);
                let start = if c.reversed { e.end } else { e.start };
                a.vertex_uv[start.index()].push(at(c.pcurve_range.lo));
            }
            if let Some(v) = c.vertex {
                a.vertex_faces[v.index()].insert(face);
                a.vertex_uv[v.index()].push(at(c.pcurve_range.mid()));
            }
        }
        a
    }
}

/// One column of a geometric key: a value and the tolerance it is compared to.
type Column = (f64, f64);

fn columns(p: DVec3, tol: f64) -> [Column; 3] {
    [(p.x, tol), (p.y, tol), (p.z, tol)]
}

/// Orders `items` by their keys, column by column, classing values that are
/// within tolerance of their neighbour as equal. A total order whatever the
/// values, unlike a pairwise comparison with a tolerance.
fn order<K: AsRef<[Column]>>(items: &mut [(usize, K)], column: usize) {
    if items.len() < 2 {
        return;
    }
    if items.iter().any(|i| column >= i.1.as_ref().len()) {
        items.sort_by_key(|i| i.0);
        return;
    }
    let at = |i: &(usize, K)| i.1.as_ref()[column];
    items.sort_by(|a, b| at(a).0.total_cmp(&at(b).0).then(a.0.cmp(&b.0)));
    let mut from = 0;
    for i in 1..=items.len() {
        let split = i == items.len() || {
            let (value, tol) = at(&items[i]);
            value - at(&items[i - 1]).0 > tol
        };
        if split {
            order(&mut items[from..i], column + 1);
            from = i;
        }
    }
}

/// Numbers the members of a group: by signature first, then geometrically.
/// Returns `(member, piece)`: piece 0 for an only member, otherwise from 1.
pub(super) fn number<S: Ord, K: AsRef<[Column]>>(
    group: &[usize],
    signature: impl Fn(usize) -> S,
    key: impl Fn(usize) -> K,
) -> Vec<(usize, u32)> {
    if let [only] = group {
        return vec![(*only, 0)];
    }
    let mut classes: Vec<(S, usize)> = group.iter().map(|&i| (signature(i), i)).collect();
    // Stable, so members of one class stay in the order of the group.
    classes.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = Vec::with_capacity(group.len());
    let mut class = Vec::new();
    for run in classes.chunk_by(|a, b| a.0 == b.0) {
        class.clear();
        class.extend(run.iter().map(|&(_, i)| (i, key(i))));
        order(&mut class, 0);
        for &(i, _) in &class {
            out.push((i, u32::try_from(out.len() + 1).unwrap_or(u32::MAX)));
        }
    }
    out
}

fn corners(points: &[DVec3]) -> (DVec3, DVec3) {
    points
        .iter()
        .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), &p| {
            (lo.min(p), hi.max(p))
        })
}

fn mean(points: impl Iterator<Item = DVec3>) -> DVec3 {
    let (sum, n) = points.fold((DVec3::ZERO, 0.0), |(s, n), p| (s + p, n + 1.0));
    sum / f64::max(n, 1.0)
}

fn face_key(body: &Body, face: usize, tol: &Tol) -> Vec<Column> {
    let data = &body.data;
    let f = &data.faces[face];
    let outer: BTreeSet<VertexId> = f
        .loops
        .first()
        .into_iter()
        .flat_map(|&l| body.coedges_of_loop(l))
        .filter_map(|c| body.coedge_vertices(c))
        .map(|(start, _)| start)
        .collect();
    let points: Vec<DVec3> = outer
        .iter()
        .map(|v| data.vertices[v.index()].point)
        .collect();
    let (lo, hi) = corners(&points);
    let middles: Vec<_> = f
        .loops
        .iter()
        .flat_map(|&l| body.coedges_of_loop(l))
        .map(|c| {
            let c = &data.coedges[c.index()];
            let uv = c.pcurve.eval(c.pcurve_range.mid());
            f.surface.derivs(uv.x, uv.y)
        })
        .collect();
    let sense = if f.reversed { -1.0 } else { 1.0 };
    let normal = mean(
        middles
            .iter()
            .map(|d| d.du.cross(d.dv).normalize_or_zero() * sense),
    );
    [
        columns(mean(points.iter().copied()), tol.linear),
        columns(lo, tol.linear),
        columns(hi, tol.linear),
        columns(mean(middles.iter().map(|d| d.p)), tol.linear),
        columns(normal, tol.angular),
    ]
    .concat()
}

/// The box, in each named face's parameter space, of the points `uses` has on
/// faces of that name. Rigid motions leave it alone.
fn parameter_key(
    faces: &[FaceName],
    uses: &[(FaceId, DVec2)],
    name: &dyn Fn(FaceId) -> Option<FaceName>,
    tol: &Tol,
) -> Vec<Column> {
    faces
        .iter()
        .flat_map(|&n| {
            let (lo, hi) = uses
                .iter()
                .filter(|u| name(u.0) == Some(n))
                .fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), u| {
                    (lo.min(u.1), hi.max(u.1))
                });
            [lo.x, lo.y, hi.x, hi.y].map(|x| (x, tol.linear))
        })
        .collect()
}

pub(super) fn edge_key(
    data: &BodyData,
    adjacency: &Adjacency,
    edge: EdgeId,
    faces: &[FaceName],
    tol: &Tol,
) -> Vec<Column> {
    let e = &data.edges[edge.index()];
    let at = |f: f64| e.curve.eval(e.range.lerp(f));
    let (lo, hi) = corners(&[
        data.vertices[e.start.index()].point,
        data.vertices[e.end.index()].point,
    ]);
    let (near, far) = corners(&[at(0.25), at(0.75)]);
    let name = |f: FaceId| data.faces[f.index()].name;
    let mut key = parameter_key(faces, &adjacency.edge_uv[edge.index()], &name, tol);
    key.extend(
        [at(0.5), lo, hi, near, far]
            .map(|p| columns(p, tol.linear))
            .concat(),
    );
    key
}

pub(super) fn vertex_key(
    data: &BodyData,
    adjacency: &Adjacency,
    vertex: VertexId,
    faces: &[FaceName],
    tol: &Tol,
) -> Vec<Column> {
    let name = |f: FaceId| data.faces[f.index()].name;
    let mut key = parameter_key(faces, &adjacency.vertex_uv[vertex.index()], &name, tol);
    key.extend(columns(data.vertices[vertex.index()].point, tol.linear));
    key
}

/// Whether all the faces lie on one surface with one parametrisation: their
/// surfaces are of one kind and agree on a grid over the faces' parameters.
fn same_surface(body: &Body, faces: &[usize], tol: &Tol) -> bool {
    let data = &body.data;
    let Some((&first, rest)) = faces.split_first() else {
        return false;
    };
    let reference = &data.faces[first].surface;
    faces.iter().all(|&f| {
        let Some((u, v)) = body.face_param_bounds(FaceId::from_index(f)) else {
            return false;
        };
        rest.iter().all(|&g| {
            let other = &data.faces[g].surface;
            std::mem::discriminant(reference) == std::mem::discriminant(other)
                && [0.0, 0.5, 1.0].iter().all(|&a| {
                    [0.0, 0.5, 1.0].iter().all(|&b| {
                        let (s, t) = (u.lerp(a), v.lerp(b));
                        reference.eval(s, t).distance(other.eval(s, t)) <= tol.linear
                    })
                })
        })
    })
}

/// Where a face lies in its surface's parameter space, whichever whole period
/// its pcurves are drawn in.
fn surface_key(body: &Body, face: usize, tol: &Tol) -> Vec<Column> {
    let data = &body.data;
    let f = &data.faces[face];
    let (mut lo, mut hi) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
    let mut middles = Vec::new();
    if let Some(&outer) = f.loops.first() {
        for (c, shift) in body.loop_uv(outer).0 {
            let c = &data.coedges[c.index()];
            if let Ok(b) = c.pcurve.bounding_box(c.pcurve_range) {
                lo = lo.min(b.min + shift);
                hi = hi.max(b.max + shift);
            }
            middles.push(c.pcurve.eval(c.pcurve_range.mid()) + shift);
        }
    }
    let size = hi - lo;
    let middle = (lo + hi) * 0.5;
    let count = f64::max(middles.len() as f64, 1.0);
    let offset = middles.iter().map(|&m| m - middle).sum::<DVec2>() / count;
    let (pu, pv) = periods(&f.surface);
    let wrap = |x: f64, width: f64, period: Option<f64>| match period {
        None => (x, tol.linear),
        Some(p) if width >= p - tol.angular => (0.0, tol.angular),
        Some(p) => {
            let r = x.rem_euclid(p);
            (if p - r <= tol.angular { r - p } else { r }, tol.angular)
        }
    };
    vec![
        wrap(middle.x, size.x, pu),
        wrap(middle.y, size.y, pv),
        (size.x, tol.linear),
        (size.y, tol.linear),
        (offset.x, tol.linear),
        (offset.y, tol.linear),
    ]
}

/// [`surface_key`] for faces on one surface, else [`face_key`], kept with the
/// body since each reads only its own face.
fn kept_key<'a>(body: &'a Body, face: usize, shared: bool, tol: &Tol) -> Cow<'a, [Column]> {
    let make = || {
        if shared {
            surface_key(body, face, tol)
        } else {
            face_key(body, face, tol)
        }
    };
    let Some(kept) = body.face_geometry(FaceId::from_index(face)) else {
        return make().into();
    };
    let (at, key) = kept.keys[usize::from(!shared)].get_or_init(|| (*tol, make()));
    if at == tol {
        key.as_slice().into()
    } else {
        make().into()
    }
}

/// The faces across each edge of the wanted faces, in one list.
struct Neighbours {
    faces: Vec<FaceId>,
    /// Where each face's neighbours end.
    ends: Vec<usize>,
}

impl Neighbours {
    fn of(&self, face: usize) -> &[FaceId] {
        let from = face.checked_sub(1).map_or(0, |f| self.ends[f]);
        &self.faces[from..self.ends[face]]
    }
}

/// Found through the mates, or through all the coedges where an edge of a
/// wanted face has no mate (a sheet, or a body that is not yet known to be
/// valid).
fn neighbours(body: &Body, wanted: &[bool]) -> Neighbours {
    let d = &body.data;
    let mut out = Neighbours {
        faces: Vec::new(),
        ends: Vec::with_capacity(d.faces.len()),
    };
    let mut uses: Option<Vec<Vec<FaceId>>> = None;
    for (i, face) in d.faces.iter().enumerate() {
        for &l in face.loops.iter().filter(|_| wanted[i]) {
            for c in body.coedges_of_loop(l) {
                let c = &d.coedges[c.index()];
                let Some(e) = c.edge else {
                    continue;
                };
                let across = |f: FaceId| f.index() != i;
                if let Some(m) = c.mate {
                    let other = d.loops[d.coedges[m.index()].loop_.index()].face;
                    out.faces.extend(Some(other).filter(|&f| across(f)));
                    continue;
                }
                let uses = uses.get_or_insert_with(|| {
                    let mut all = vec![Vec::new(); d.edges.len()];
                    for c in &d.coedges {
                        if let Some(e) = c.edge {
                            all[e.index()].push(d.loops[c.loop_.index()].face);
                        }
                    }
                    all
                });
                let found = uses[e.index()].iter().copied();
                out.faces.extend(found.filter(|&f| across(f)));
            }
        }
        out.ends.push(out.faces.len());
    }
    out
}

/// Assigns canonical pieces to the faces of every origin, or only of those in
/// `only`.
pub(crate) fn assign(body: &mut Body, tol: &Tol, only: Option<&BTreeSet<Origin>>) {
    let origin = |d: &BodyData, f: FaceId| d.faces[f.index()].name.map(|n| n.origin);
    let mut groups: BTreeMap<Origin, Vec<usize>> = BTreeMap::new();
    for (i, f) in body.data.faces.iter().enumerate() {
        if let Some(n) = f.name
            && only.is_none_or(|set| set.contains(&n.origin))
        {
            groups.entry(n.origin).or_default().push(i);
        }
    }
    // Neighbours tell faces of one origin apart; a face alone with its origin
    // needs none, so they are gathered for the others only.
    let mut wanted = vec![false; body.data.faces.len()];
    for group in groups.values().filter(|g| g.len() > 1) {
        for &f in group {
            wanted[f] = true;
        }
    }
    // The signature of each wanted face, all in one list.
    let mut signatures: Vec<Option<Origin>> = Vec::new();
    let mut spans = vec![(0, 0); body.data.faces.len()];
    if wanted.contains(&true) {
        let neighbours = neighbours(body, &wanted);
        let mut list = Vec::new();
        for (f, _) in wanted.iter().enumerate().filter(|w| *w.1) {
            list.clear();
            list.extend_from_slice(neighbours.of(f));
            list.sort_unstable();
            list.dedup();
            let from = signatures.len();
            signatures.extend(list.iter().map(|&n| origin(&body.data, n)));
            signatures[from..].sort_unstable();
            spans[f] = (from, signatures.len());
        }
    }
    let mut pieces = Vec::new();
    for (origin_of_group, group) in groups {
        let shared = group.len() > 1 && same_surface(body, &group, tol);
        let numbered = number(
            &group,
            |f| &signatures[spans[f].0..spans[f].1],
            |f| kept_key(body, f, shared, tol),
        );
        pieces.extend(numbered.into_iter().map(|(f, p)| (f, origin_of_group, p)));
    }
    for (f, origin, piece) in pieces {
        body.data.faces[f].name = Some(FaceName { origin, piece });
    }
}
