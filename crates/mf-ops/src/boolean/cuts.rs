//! Where the two bodies meet: points on edges, curves on face pairs and
//! coincident face pairs.

use std::collections::BTreeSet;

use mf_geom::{
    Curve3, GeomError, IntersectionCurve, ParamCurve, ParamSurface, Surface, SurfaceSurface,
    curve_curve_3d, curve_surface, surface_surface,
};
use mf_math::{Aabb3, DVec2, DVec3, Tol};

use super::Cx;
use super::input::{FaceIn, Model};
use super::refit::refit;
use super::region::{Place, into_window};
use crate::error::OpsError;

use crate::limits::ROUNDING;

use crate::reason::{Cause, Reason};

/// Tolerances by which face boxes are widened to find face pairs that meet.
const CANDIDATES: f64 = 16.0;

/// The intersection curves of one face pair.
pub(crate) struct PairCurves {
    /// Faces of the first and second body.
    pub faces: [usize; 2],
    pub curves: Vec<IntersectionCurve>,
}

pub(crate) struct Cuts {
    pub curves: Vec<PairCurves>,
    /// Face pairs on one surface.
    pub coincident: Vec<[usize; 2]>,
    /// Points where an edge or a surface of one body meets a face of the other.
    pub touch: Vec<DVec3>,
    /// Per face, whether its box meets that of any face of the other body.
    pub near: Vec<bool>,
}

/// Face pairs (first body, second body) whose boxes meet: each face of the
/// body with fewer faces against the tree of the other's.
fn broad_phase(cx: &Cx, m: &Model) -> Result<Vec<[usize; 2]>, OpsError> {
    // Of the faces in the model, which need not be all a body has.
    let count = [m.first[1] - m.first[0], m.faces.len() - m.first[1]];
    let few = usize::from(count[1] <= count[0]);
    let many = 1 - few;
    let tree = m.face_tree(many);
    // The tree holds boxes before they are widened by a few tolerances.
    let margin = CANDIDATES * cx.tol.linear;
    let mut out = Vec::new();
    let mut found = Vec::new();
    for i in m.first[few]..m.first[few] + count[few] {
        let a = &m.faces[i];
        found.clear();
        tree.visit(|b| b.inflate(margin).intersects(&a.bounds), &mut found);
        for &k in &found {
            let j = m.first[many] + k;
            if a.bounds.intersects(&m.faces[j].bounds) {
                out.push(if few == 0 { [i, j] } else { [j, i] });
                if out.len() > cx.opts.max_face_pairs {
                    return Err(cx.unsupported(Reason::TooManyFacePairs {
                        limit: cx.opts.max_face_pairs,
                    }));
                }
            }
        }
    }
    out.sort_unstable();
    Ok(out)
}

fn failed(cx: &Cx, m: &Model, [a, b]: [usize; 2], e: &GeomError) -> OpsError {
    cx.unsupported(Reason::FacePairFailed {
        first: m.faces[a].describe(),
        second: m.faces[b].describe(),
        cause: Cause::geom(e),
    })
}

/// How many times closer than the tolerance a curve is traced where it cannot
/// be refitted.
const CLOSER: f64 = 100.0;

/// The surfaces' intersection, with each traced curve refitted on them. Where
/// that fails (the surfaces meet at too flat an angle somewhere along it) the
/// pair is traced again, closer, and that answer is used if it has the same
/// shape.
fn intersect_surfaces(cx: &Cx, a: &FaceIn, b: &FaceIn) -> Result<SurfaceSurface, GeomError> {
    let run = |tol: &Tol| {
        surface_surface(
            &a.surface,
            a.wide_window(cx.tol.linear),
            &b.surface,
            b.wide_window(cx.tol.linear),
            tol,
            &cx.opts.solve,
        )
    };
    let mut found = run(cx.tol)?;
    let mut flat = false;
    for c in &mut found.curves {
        if matches!(c.curve, Curve3::Nurbs(_)) && !c.tangent {
            match refit(&c.curve, c.range, [&a.surface, &b.surface], cx.tol) {
                Some((curve, range)) => (c.curve, c.range) = (curve, range),
                None => flat = true,
            }
        }
    }
    if flat
        && let Ok(closer) = run(&Tol::new(cx.tol.linear / CLOSER, cx.tol.angular))
        && closer.curves.len() == found.curves.len()
        && closer.points.len() == found.points.len()
    {
        return Ok(closer);
    }
    Ok(found)
}

/// Adds the points where edge `e` meets face `f`; `true` if a stretch of the
/// edge lies in the surface of the face.
fn edge_face(
    cx: &Cx,
    m: &mut Model,
    e: usize,
    f: usize,
    touch: &mut Vec<DVec3>,
) -> Result<bool, GeomError> {
    let face = &m.faces[f];
    let edge = &m.edges[e];
    if !edge.bounds.intersects(&face.bounds) {
        return Ok(false);
    }
    let found = curve_surface(
        &edge.curve,
        edge.range,
        &face.surface,
        face.wide_window(cx.tol.linear),
        cx.tol,
        &cx.opts.solve,
    )?;
    let points: Vec<_> = found
        .points
        .iter()
        .map(|h| edge.curve.eval(h.t))
        .filter(|&p| m.place(face, p, cx.tol) != Place::Out)
        .collect();
    for p in points {
        m.pool.add(p);
        touch.push(p);
    }
    Ok(!found.overlaps.is_empty())
}

/// Adds the points where the edges of two faces cross or start to overlap.
fn edge_edge(
    cx: &Cx,
    m: &mut Model,
    edges_a: impl Iterator<Item = usize> + Clone,
    edges_b: impl Iterator<Item = usize> + Clone,
    done: &mut BTreeSet<[usize; 2]>,
) -> Result<(), GeomError> {
    for a in edges_a {
        for b in edges_b.clone() {
            let (x, y) = (&m.edges[a], &m.edges[b]);
            if !x.bounds.intersects(&y.bounds) || !done.insert([a, b]) {
                continue;
            }
            let found =
                curve_curve_3d(&x.curve, x.range, &y.curve, y.range, cx.tol, &cx.opts.solve)?;
            let points: Vec<_> = found
                .points
                .iter()
                .map(|h| h.point)
                .chain(
                    found
                        .overlaps
                        .iter()
                        .flat_map(|o| [x.curve.eval(o.a.lo), x.curve.eval(o.a.hi)]),
                )
                .collect();
            for p in points {
                m.pool.add(p);
            }
        }
    }
    Ok(())
}

/// Whether two planar faces are on one plane, or two faces cannot be.
fn quick_miss(m: &Model, [a, b]: [usize; 2], near: f64) -> bool {
    // A plane that leaves the other face's box entirely on one side.
    let apart = |plane: usize, other: Aabb3| {
        let Surface::Plane(p) = &m.faces[plane].surface else {
            return false;
        };
        let f = p.frame();
        let h: Vec<f64> = other
            .corners()
            .iter()
            .map(|&c| (c - f.origin).dot(f.z))
            .collect();
        h.iter().all(|&x| x > near) || h.iter().all(|&x| x < -near)
    };
    apart(a, m.faces[b].bounds) || apart(b, m.faces[a].bounds)
}

pub(crate) fn find(cx: &Cx, m: &mut Model) -> Result<Cuts, OpsError> {
    let pairs = broad_phase(cx, m)?;
    let mut out = Cuts {
        curves: Vec::new(),
        coincident: Vec::new(),
        touch: Vec::new(),
        near: vec![false; m.faces.len()],
    };
    for &f in pairs.iter().flatten() {
        out.near[f] = true;
    }
    let mut edge_face_done = BTreeSet::new();
    let mut edge_edge_done = BTreeSet::new();
    let mut contacts = Vec::new();
    for pair in pairs {
        if quick_miss(m, pair, cx.tol.linear) {
            continue;
        }
        let [a, b] = pair;
        let (fa, fb) = (&m.faces[a], &m.faces[b]);
        let found = intersect_surfaces(cx, fa, fb).map_err(|e| failed(cx, m, pair, &e))?;
        let edges_a: Vec<usize> = fa.edges.iter().map(|e| e.0).collect();
        let edges_b: Vec<usize> = fb.edges.iter().map(|e| e.0).collect();
        let mut overlapping = found.coincidence.is_some();
        for (edges, face) in [(&edges_a, b), (&edges_b, a)] {
            for &e in edges {
                if edge_face_done.insert((e, face)) {
                    overlapping |= edge_face(cx, m, e, face, &mut out.touch)
                        .map_err(|err| failed(cx, m, pair, &err))?;
                }
            }
        }
        if overlapping {
            edge_edge(
                cx,
                m,
                edges_a.iter().copied(),
                edges_b.iter().copied(),
                &mut edge_edge_done,
            )
            .map_err(|e| failed(cx, m, pair, &e))?;
        }
        if found.coincidence.is_some() {
            out.coincident.push(pair);
        }
        contacts.extend(found.points.iter().map(|p| (pair, p.point)));
        if !found.curves.is_empty() {
            out.curves.push(PairCurves {
                faces: pair,
                curves: found.curves,
            });
        }
    }
    for pc in &out.curves {
        for c in &pc.curves {
            for p in ends(cx, m, pc.faces, c).into_iter().flatten() {
                m.pool.add(p);
            }
        }
    }
    for (pair, p) in contacts {
        let on = |f: usize| m.place(&m.faces[f], p, cx.tol) != Place::Out;
        if on(pair[0]) && on(pair[1]) {
            out.touch.push(p);
        }
    }
    Ok(out)
}

/// The ends of an open curve of a face pair that are to become vertices: those
/// on both faces. An end off a face lies where the widened window cut the
/// curve; as a vertex it would divide edges that only pass near it (a line
/// touching a circle tangentially stays within tolerance of it for a while).
/// A closed conic needs none, as its parameter may run past them.
pub(crate) fn ends(
    cx: &Cx,
    m: &Model,
    faces: [usize; 2],
    c: &IntersectionCurve,
) -> [Option<DVec3>; 2] {
    let whole = c
        .curve
        .period()
        .is_some_and(|p| c.range.length() >= p - ROUNDING);
    if whole {
        return [None, None];
    }
    [c.range.lo, c.range.hi].map(|t| {
        let p = c.curve.eval(t);
        let on = |f: usize| m.place(&m.faces[f], p, cx.tol) != Place::Out;
        faces.into_iter().all(on).then_some(p)
    })
}

/// Parameters on a surface, on the turn of a window.
pub(crate) fn surface_params(
    cx: &Cx,
    surface: &Surface,
    window: (mf_math::Interval, mf_math::Interval),
    p: DVec3,
) -> DVec2 {
    let r = surface.closest_point(p, cx.tol);
    into_window(
        surface,
        window,
        DVec2::new(r.u, r.v),
        DVec2::splat(ROUNDING),
    )
}
