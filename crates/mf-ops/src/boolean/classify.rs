//! Where each face piece lies with respect to the other body.

use std::collections::BTreeMap;

use mf_geom::{Curve3, HitKind, Line3, ParamSurface, curve_surface};
use mf_math::{DVec2, DVec3, Interval};

use super::Cx;
use super::arrange::{Half, SubFace};
use super::input::Model;
use super::region::{Place, curve_distance, inside};
use super::split::Graph;
use crate::error::OpsError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    Inside,
    Outside,
    /// On a face of the other body with the same outward normal.
    Same,
    /// On a face of the other body with the opposite outward normal.
    Opposite,
}

pub(crate) struct Classified {
    pub piece: SubFace,
    pub class: Class,
}

/// Ray directions, in the order tried: no axis, plane or diagonal of a part
/// drawn on a grid.
const RAYS: [[f64; 3]; 12] = [
    [0.5377, 0.6121, 0.5793],
    [-0.7213, 0.3181, 0.6151],
    [0.2113, -0.8657, 0.4536],
    [0.6823, 0.1931, -0.7051],
    [-0.3319, -0.5557, -0.7623],
    [0.9135, -0.3827, 0.1367],
    [-0.1479, 0.9731, -0.1767],
    [-0.8713, -0.4589, 0.1741],
    [0.1193, 0.3511, -0.9287],
    [0.4411, -0.6029, 0.6647],
    [-0.5831, 0.7643, 0.2753],
    [0.3037, 0.8059, -0.5083],
];

/// Points well inside a piece, best first: middles of the widest spans along
/// lines of constant `v`, ordered by distance from the piece's edges and from
/// where the bodies touch.
fn interior(cx: &Cx, m: &Model, g: &Graph, s: &SubFace) -> Vec<DVec3> {
    let face = &m.faces[s.face];
    let lines: Vec<Vec<DVec2>> = s
        .loops
        .iter()
        .map(|l| l.iter().flat_map(Half::polyline).collect())
        .collect();
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in lines.first().into_iter().flatten() {
        (lo, hi) = (lo.min(p.y), hi.max(p.y));
    }
    let mut found: Vec<(f64, DVec3)> = Vec::new();
    for k in [0.5, 0.37, 0.63, 0.23, 0.79, 0.11, 0.91, 0.03, 0.97] {
        let v = lo + (hi - lo) * k;
        let mut cuts = Vec::new();
        for l in &lines {
            for i in 0..l.len() {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                if (a.y > v) != (b.y > v) {
                    cuts.push(a.x + (b.x - a.x) * (v - a.y) / (b.y - a.y));
                }
            }
        }
        cuts.sort_by(f64::total_cmp);
        let mut spans: Vec<(f64, f64)> = cuts
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| (c[0], c[1]))
            .collect();
        spans.sort_by(|a, b| (b.1 - b.0).total_cmp(&(a.1 - a.0)));
        for (a, b) in spans.into_iter().take(2) {
            for f in [0.5, 0.31] {
                let q = DVec2::new(a + (b - a) * f, v);
                let loops = s
                    .loops
                    .iter()
                    .map(|l| l.iter().map(|h| (&h.pcurve, h.range, h.shift)));
                if !inside(loops, q) {
                    continue;
                }
                let p = face.surface.eval(q.x, q.y);
                let clear =
                    s.loops
                        .iter()
                        .flatten()
                        .filter_map(|h| h.edge)
                        .map(|e| &g.edges[e])
                        // A seam is inside the face.
                        .filter(|e| {
                            let uses =
                                s.loops.iter().flatten().filter(|h| {
                                    h.edge.is_some_and(|x| std::ptr::eq(&g.edges[x], *e))
                                });
                            uses.count() < 2
                        })
                        .map(|e| curve_distance(&e.curve, e.range, p, cx.tol).0)
                        .chain(
                            g.contacts
                                .iter()
                                .map(|c| curve_distance(&c.0, c.1, p, cx.tol).0),
                        )
                        .chain(g.touch.iter().map(|t| t.distance(p)))
                        .fold(f64::INFINITY, f64::min);
                if clear > 8.0 * cx.tol.linear {
                    found.push((clear, p));
                }
            }
        }
        if found.iter().any(|c| c.0 > 100.0 * cx.tol.linear) {
            break;
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.into_iter().map(|c| c.1).collect()
}

fn ray_meets_box(p: DVec3, d: DVec3, b: &mf_math::Aabb3) -> bool {
    let (mut near, mut far) = (0.0f64, f64::INFINITY);
    for i in 0..3 {
        if d[i] == 0.0 {
            if p[i] < b.min[i] || p[i] > b.max[i] {
                return false;
            }
            continue;
        }
        let a = (b.min[i] - p[i]) / d[i];
        let c = (b.max[i] - p[i]) / d[i];
        near = near.max(a.min(c));
        far = far.min(a.max(c));
    }
    near <= far
}

/// One ray: whether `p` is inside the body, or `None` if the ray grazes
/// something.
fn cast(cx: &Cx, m: &Model, body: usize, p: DVec3, d: DVec3) -> Result<Option<bool>, OpsError> {
    let faces = || m.faces.iter().filter(|f| f.body == body);
    let reach = faces()
        .flat_map(|f| f.bounds.corners())
        .map(|c| c.distance(p))
        .fold(0.0, f64::max)
        + 1.0;
    let Ok(line) = Line3::new(p, d) else {
        return Ok(None);
    };
    let line = Curve3::Line(line);
    let mut crossings = 0usize;
    for face in faces() {
        if !ray_meets_box(p, d, &face.bounds) {
            continue;
        }
        let range = Interval { lo: 0.0, hi: reach };
        let Ok(found) = curve_surface(
            &line,
            range,
            &face.surface,
            face.wide_window(cx.tol.linear),
            cx.tol,
            &cx.opts.solve,
        ) else {
            return Ok(None);
        };
        if !found.overlaps.is_empty() {
            return Ok(None);
        }
        for h in found.points {
            let at = p + d * h.t;
            let place = m.place(face, at, cx.tol);
            if place == Place::Out {
                continue;
            }
            if h.t <= 4.0 * cx.tol.linear {
                return Err(cx.unsupported(format!(
                    "a face piece touches {} where they do not coincide",
                    face.describe()
                )));
            }
            if place == Place::On
                || h.kind == HitKind::Tangent
                || face.surface.normal(h.u, h.v).dot(d).abs() < 1e-3
            {
                return Ok(None);
            }
            crossings += 1;
        }
    }
    Ok(Some(crossings % 2 == 1))
}

/// Where a point of one body's face lies with respect to the other body.
fn point_class(cx: &Cx, m: &Model, g: &Graph, f: usize, p: DVec3) -> Result<Class, OpsError> {
    let face = &m.faces[f];
    for pair in &g.coincident {
        let other = if pair[0] == f {
            pair[1]
        } else if pair[1] == f {
            pair[0]
        } else {
            continue;
        };
        let other = &m.faces[other];
        if m.place(other, p, cx.tol) != Place::In {
            continue;
        }
        let normal = |x: &super::input::FaceIn| {
            let uv = super::cuts::surface_params(cx, &x.surface, x.window, p);
            x.surface.normal(uv.x, uv.y) * if x.reversed { -1.0 } else { 1.0 }
        };
        return Ok(if normal(face).dot(normal(other)) > 0.0 {
            Class::Same
        } else {
            Class::Opposite
        });
    }
    for d in RAYS {
        if let Some(odd) = cast(cx, m, 1 - face.body, p, DVec3::from_array(d).normalize())? {
            return Ok(if odd { Class::Inside } else { Class::Outside });
        }
    }
    Err(cx.unsupported(format!(
        "{}: inside or outside cannot be decided",
        face.describe()
    )))
}

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// Classifies every piece, and requires pieces that join across an edge of
/// their own body only to agree.
pub(crate) fn classify(
    cx: &Cx,
    m: &Model,
    g: &Graph,
    pieces: Vec<SubFace>,
) -> Result<Vec<Classified>, OpsError> {
    let mut classes = Vec::with_capacity(pieces.len());
    let mut users: BTreeMap<usize, [Vec<usize>; 2]> = BTreeMap::new();
    for (i, s) in pieces.iter().enumerate() {
        let face = &m.faces[s.face];
        // A point that cannot be decided, as one next to a contact may not,
        // gives way to the next one.
        let mut class = Err(cx.unsupported(format!("{}: a piece is too thin", face.describe())));
        for p in interior(cx, m, g, s).into_iter().take(8) {
            class = point_class(cx, m, g, s.face, p);
            if class.is_ok() {
                break;
            }
        }
        classes.push(class?);
        for e in s.loops.iter().flatten().filter_map(|h| h.edge) {
            users.entry(e).or_default()[face.body].push(i);
        }
    }
    let mut parent: Vec<usize> = (0..pieces.len()).collect();
    for both in users.values() {
        for (body, list) in both.iter().enumerate() {
            if both[1 - body].is_empty() {
                for w in list.windows(2) {
                    let (a, b) = (root(&mut parent, w[0]), root(&mut parent, w[1]));
                    parent[a.max(b)] = a.min(b);
                }
            }
        }
    }
    for i in 0..pieces.len() {
        let r = root(&mut parent, i);
        if classes[r] != classes[i] {
            return Err(cx.unsupported(format!(
                "{} and {} are connected but classify differently",
                m.faces[pieces[r].face].describe(),
                m.faces[pieces[i].face].describe()
            )));
        }
    }
    Ok(pieces
        .into_iter()
        .zip(classes)
        .map(|(piece, class)| Classified { piece, class })
        .collect())
}
