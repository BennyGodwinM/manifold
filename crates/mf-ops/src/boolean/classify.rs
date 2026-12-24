//! Where each face piece lies with respect to the other body.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use mf_geom::{Curve3, HitKind, Line3, ParamCurve, ParamSurface, curve_surface};
use mf_math::{Aabb3, DVec2, DVec3, Interval};
use mf_topo::{Body, FaceId};

use super::Cx;
use super::arrange::{Half, SubFace};
use super::input::Model;
use super::region::{Place, curve_distance, holds, inside, loop_box, param_step};
use super::split::Graph;
use crate::error::OpsError;

use crate::limits::{MEET, ROUNDING};

use crate::reason::Reason;

/// Fractions across a piece at which interior points are looked for: the middle
/// first, then spread so that no hole hides them all.
const ACROSS: [f64; 9] = [0.5, 0.37, 0.63, 0.23, 0.79, 0.11, 0.91, 0.03, 0.97];

/// Sine of the angle between a ray and a face below which the hit is grazing
/// and another ray is tried.
const GRAZING_SINE: f64 = 1e-3;
/// Tolerances round a probe point that must be clear of every face.
const PROBE_CLEAR: f64 = 8.0;
/// Tolerances of clearance at which a probe is good enough to stop looking.
const PROBE_AMPLE: f64 = 100.0;
/// Tolerances by which face boxes are widened to find candidate hits.
const CANDIDATES: f64 = 16.0;
/// Most interior points of a piece tried before it is called too thin.
const PROBES: usize = 8;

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
    // The heights each loop spans, so that only the loops a line can meet are
    // flattened into polylines, and only when first asked.
    let eps = param_step(&face.surface, face.window, cx.tol.linear);
    let boxes: Vec<Option<mf_math::Aabb2>> = s
        .loops
        .iter()
        .map(|l| loop_box(l.iter().map(|h| (&h.pcurve, h.range, h.shift)), eps))
        .collect();
    let mut lines: Vec<Option<Vec<DVec2>>> = vec![None; s.loops.len()];
    let flattened = |l: &[Half]| -> Vec<DVec2> { l.iter().flat_map(Half::polyline).collect() };
    // Edges used twice by the piece are seams, inside the face.
    let mut uses: BTreeMap<usize, usize> = BTreeMap::new();
    for e in s.loops.iter().flatten().filter_map(|h| h.edge) {
        *uses.entry(e).or_default() += 1;
    }
    // Boxes of the edges that bound the piece: a seam is inside the face. An
    // edge farther off than the nearest found so far is not measured.
    let bounding: Vec<(usize, Option<mf_math::Aabb3>)> = s
        .loops
        .iter()
        .flatten()
        .filter_map(|h| h.edge)
        .filter(|e| uses[e] < 2)
        .map(|e| {
            let edge = &g.edges[e];
            (e, edge.curve.bounding_box(edge.range).ok())
        })
        .collect();
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    if let Some(outer) = s.loops.first() {
        let line = flattened(outer);
        for p in &line {
            (lo, hi) = (lo.min(p.y), hi.max(p.y));
        }
        lines[0] = Some(line);
    }
    let mut found: Vec<(f64, DVec3)> = Vec::new();
    for k in ACROSS {
        let v = lo + (hi - lo) * k;
        let mut cuts = Vec::new();
        for (n, (l, b)) in s.loops.iter().zip(&boxes).enumerate() {
            if b.is_some_and(|b| v < b.min.y || v > b.max.y) {
                continue;
            }
            let l = lines[n].get_or_insert_with(|| flattened(l));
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
                    .zip(&boxes)
                    .filter(|(_, b)| b.is_none_or(|b| holds(&b, q)))
                    .map(|(l, _)| l.iter().map(|h| (&h.pcurve, h.range, h.shift)));
                if !inside(loops, q) {
                    continue;
                }
                let p = face.surface.eval(q.x, q.y);
                let mut clear = g
                    .contacts
                    .iter()
                    .map(|c| curve_distance(&c.0, c.1, p, cx.tol).0)
                    .chain(g.touch.iter().map(|t| t.distance(p)))
                    .fold(f64::INFINITY, f64::min);
                for &(e, b) in &bounding {
                    let farther = b.is_some_and(|b| {
                        let off = (b.min - p).max(p - b.max).max(DVec3::ZERO);
                        off.length() > clear * (1.0 + ROUNDING) + cx.tol.linear
                    });
                    if !farther {
                        let e = &g.edges[e];
                        clear = clear.min(curve_distance(&e.curve, e.range, p, cx.tol).0);
                    }
                }
                if clear > PROBE_CLEAR * cx.tol.linear {
                    found.push((clear, p));
                }
            }
        }
        if found.iter().any(|c| c.0 > PROBE_AMPLE * cx.tol.linear) {
            break;
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.into_iter().map(|c| c.1).collect()
}

fn ray_meets_box(p: DVec3, d: DVec3, b: &Aabb3) -> bool {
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

/// Where the first body is only partly modelled, what rays need of the rest.
pub(crate) struct Carriers<'a> {
    pub base: &'a Body,
    /// Per face of the first body, its place in the model or `u32::MAX`.
    pub modelled: &'a [u32],
    /// The box of all its faces.
    pub bounds: Aabb3,
    /// Per graph edge, whether a face that is not modelled lies beyond it.
    pub frozen: &'a [bool],
    /// Faces not in the model that a ray has asked for.
    pub met: RefCell<BTreeMap<usize, Rc<Model>>>,
}

impl Carriers<'_> {
    fn face(&self, cx: &Cx, i: usize) -> Result<Rc<Model>, OpsError> {
        if let Some(m) = self.met.borrow().get(&i) {
            return Ok(Rc::clone(m));
        }
        let m = Rc::new(Model::lone(cx, self.base, FaceId::from_index(i))?);
        self.met.borrow_mut().insert(i, Rc::clone(&m));
        Ok(m)
    }
}

/// One ray: whether `p` is inside the body, or `None` if the ray grazes
/// something.
fn cast(
    cx: &Cx,
    m: &Model,
    carriers: Option<&Carriers>,
    body: usize,
    p: DVec3,
    d: DVec3,
) -> Result<Option<bool>, OpsError> {
    let partial = carriers.filter(|_| body == 0);
    // The tree holds boxes before they are widened by a few tolerances.
    let margin = CANDIDATES * cx.tol.linear;
    let meets = |b: &Aabb3| ray_meets_box(p, d, &b.inflate(margin));
    // The faces the ray may meet, in the order of the body's ids.
    let mut near = Vec::new();
    let bounds = if let Some(c) = partial {
        for f in c.base.face_ids() {
            if c.base.face_geometry(f).is_some_and(|g| meets(&g.bounds())) {
                near.push(f.index());
            }
        }
        c.bounds
    } else {
        let tree = m.face_tree(body);
        tree.visit(meets, &mut near);
        tree.bounds()
    };
    let reach = bounds
        .inflate(margin)
        .corners()
        .iter()
        .map(|c| c.distance(p))
        .fold(0.0, f64::max)
        + 1.0;
    let Ok(line) = Line3::new(p, d) else {
        return Ok(None);
    };
    let line = Curve3::Line(line);
    let mut crossings = 0usize;
    for i in near {
        let lone;
        let (m, face) = match partial {
            None => (m, &m.faces[m.first[body] + i]),
            Some(c) if c.modelled[i] != u32::MAX => (m, &m.faces[c.modelled[i] as usize]),
            Some(c) => {
                lone = c.face(cx, i)?;
                (&*lone, &lone.faces[0])
            }
        };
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
            if h.t <= MEET * cx.tol.linear {
                return Err(cx.unsupported(Reason::TouchesNotCoincide {
                    face: face.describe(),
                }));
            }
            if place == Place::On
                || h.kind == HitKind::Tangent
                || face.surface.normal(h.u, h.v).dot(d).abs() < GRAZING_SINE
            {
                return Ok(None);
            }
            crossings += 1;
        }
    }
    Ok(Some(crossings % 2 == 1))
}

/// Where a point of one body's face lies with respect to the other body.
fn point_class(
    cx: &Cx,
    m: &Model,
    g: &Graph,
    carriers: Option<&Carriers>,
    f: usize,
    p: DVec3,
) -> Result<Class, OpsError> {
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
        let d = DVec3::from_array(d).normalize();
        if let Some(odd) = cast(cx, m, carriers, 1 - face.body, p, d)? {
            return Ok(if odd { Class::Inside } else { Class::Outside });
        }
    }
    Err(cx.unsupported(Reason::FaceUndecidable {
        face: face.describe(),
    }))
}

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// The class of one piece.
fn piece_class(
    cx: &Cx,
    m: &Model,
    g: &Graph,
    carriers: Option<&Carriers>,
    s: &SubFace,
) -> Result<Class, OpsError> {
    let face = &m.faces[s.face];
    // A point that cannot be decided, as one next to a contact may not, gives
    // way to the next one.
    let mut class = Err(cx.unsupported(Reason::PieceTooThin {
        face: face.describe(),
    }));
    for p in interior(cx, m, g, s).into_iter().take(PROBES) {
        class = point_class(cx, m, g, carriers, s.face, p);
        if class.is_ok() {
            break;
        }
    }
    class
}

/// Classifies every piece, and requires pieces that join across an edge of
/// their own body only to agree.
///
/// A face whose box meets no face box of the other body cannot meet that
/// body's boundary anywhere, so it lies on the same side as every piece it
/// joins across its edges. One such face is classified for all those of a
/// joined set, and must agree with the set's other pieces.
///
/// A set that reaches a frozen edge joins a carried face, and lies outside.
pub(crate) fn classify(
    cx: &Cx,
    m: &Model,
    g: &Graph,
    pieces: Vec<SubFace>,
    carriers: Option<&Carriers>,
) -> Result<Vec<Classified>, OpsError> {
    let mut users: BTreeMap<usize, [Vec<usize>; 2]> = BTreeMap::new();
    for (i, s) in pieces.iter().enumerate() {
        let body = m.faces[s.face].body;
        for e in s.loops.iter().flatten().filter_map(|h| h.edge) {
            users.entry(e).or_default()[body].push(i);
        }
    }
    let far = |i: usize| !g.near[pieces[i].face];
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
    // Classes found for the far faces of each joined set, or why not yet.
    let mut groups: BTreeMap<usize, Result<Class, OpsError>> = BTreeMap::new();
    // A piece that reaches a frozen edge, or holds a loop left out of the
    // model, has points clear of the second body: it is outside.
    let mut anchored = vec![false; pieces.len()];
    if let Some(c) = carriers {
        for (i, s) in pieces.iter().enumerate() {
            let mut halves = s.loops.iter().flatten();
            if !s.left_out.is_empty() || halves.any(|h| h.edge.is_some_and(|e| c.frozen[e])) {
                let group = root(&mut parent, i);
                groups.insert(group, Ok(Class::Outside));
                anchored[i] = true;
            }
        }
    }
    let mut found = Vec::with_capacity(pieces.len());
    for (i, s) in pieces.iter().enumerate() {
        if anchored[i] {
            found.push(Some(Class::Outside));
            continue;
        }
        if !far(i) {
            found.push(Some(piece_class(cx, m, g, carriers, s)?));
            continue;
        }
        let group = root(&mut parent, i);
        if !matches!(groups.get(&group), Some(Ok(_))) {
            // Another face of the group may answer where one cannot.
            let class = piece_class(cx, m, g, carriers, s);
            if class.is_ok() || !groups.contains_key(&group) {
                groups.insert(group, class);
            }
        }
        found.push(None);
    }
    let mut classes = Vec::with_capacity(pieces.len());
    for (i, class) in found.into_iter().enumerate() {
        classes.push(match class {
            Some(c) => c,
            None => match groups.get(&root(&mut parent, i)) {
                Some(Ok(c)) => *c,
                Some(Err(_)) => {
                    let e = groups.remove(&root(&mut parent, i));
                    return Err(e
                        .and_then(Result::err)
                        .unwrap_or_else(|| cx.unsupported(Reason::Undecidable)));
                }
                None => return Err(cx.unsupported(Reason::Undecidable)),
            },
        });
    }
    for i in 0..pieces.len() {
        let r = root(&mut parent, i);
        if classes[r] != classes[i] {
            return Err(cx.unsupported(Reason::ClassifyDiffers {
                first: m.faces[pieces[r].face].describe(),
                second: m.faces[pieces[i].face].describe(),
            }));
        }
    }
    if (0..pieces.len()).any(|i| anchored[i] && classes[root(&mut parent, i)] != Class::Outside) {
        return Err(cx.unsupported(Reason::CarriedNotOutside));
    }
    Ok(pieces
        .into_iter()
        .zip(classes)
        .map(|(piece, class)| Classified { piece, class })
        .collect())
}
