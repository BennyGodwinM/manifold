//! Refusing a result whose faces pass through one another, which
//! [`Body::check`] does not examine.
//!
//! Every pair of faces with overlapping boxes is intersected; a sample of an
//! intersection curve lying inside both trimmed faces, clear of both their
//! boundaries, is an interference. Coincident faces are tested with points of
//! each other's edges. A crossing narrower than the sampling can be missed.

use mf_geom::{ParamCurve, ParamSurface, surface_surface};
use mf_math::{Aabb3, DVec2, DVec3, Interval};
use mf_topo::bvh::Bvh;
use mf_topo::{Body, EdgeId, FaceId};

use super::Cx;
use crate::error::OpsError;

use crate::limits::MISSED;

use crate::reason::Reason;

/// Tolerances, and share of the part's size, by which face boxes are widened
/// when looking for faces that run into each other.
const BOX_MARGIN: f64 = 100.0;
const BOX_SHARE: f64 = 1e-4;

/// Samples per coedge of the parameter-space outline.
const OUTLINE: usize = 256;
/// Samples along an intersection curve.
const ALONG: usize = 65;

struct Trimmed {
    id: FaceId,
    bounds: (Interval, Interval),
    loops: Vec<Vec<DVec2>>,
    edges: Vec<EdgeId>,
    boxed: Aabb3,
    /// How close to the boundary a point is taken to be on it.
    margin: f64,
    /// The edges that bound the face (seams do not), each with its box widened
    /// by more than the margin.
    bounding: Vec<(EdgeId, Aabb3)>,
    /// Box of each ring.
    ringed: Vec<(DVec2, DVec2)>,
}

fn trimmed(cx: &Cx, body: &Body, id: FaceId) -> Option<Trimmed> {
    let face = body.face(id)?;
    let bounds = body.face_param_bounds(id)?;
    let mut loops = Vec::new();
    for &l in &face.loops {
        let mut ring = Vec::new();
        for (c, shift) in body.loop_uv(l).0 {
            let c = body.coedge(c)?;
            for k in 0..OUTLINE {
                let t = c.pcurve_range.lerp(k as f64 / OUTLINE as f64);
                ring.push(c.pcurve.eval(t) + shift);
            }
        }
        loops.push(ring);
    }
    let edges = body.edges_of_face(id);
    let mut boxed = face.surface.bounding_box(bounds.0, bounds.1).ok()?;
    for &e in &edges {
        let e = body.edge(e)?;
        boxed = boxed.union(&e.curve.bounding_box(e.range).ok()?);
    }
    let size = boxed.diagonal().length();
    let margin = (BOX_MARGIN * cx.tol.linear).max(BOX_SHARE * size);
    let mut bounding = Vec::with_capacity(edges.len());
    for &e in &edges {
        if !matches!(body.faces_of_edge(e)[..], [a, b] if a == b) {
            let wide = body.edge_bounds(e)?.inflate(margin + cx.tol.linear);
            bounding.push((e, wide));
        }
    }
    let ringed = loops
        .iter()
        .map(|r: &Vec<DVec2>| {
            r.iter()
                .fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), &p| {
                    (lo.min(p), hi.max(p))
                })
        })
        .collect();
    Some(Trimmed {
        id,
        bounds,
        loops,
        edges,
        boxed: boxed.inflate(cx.tol.linear),
        margin,
        bounding,
        ringed,
    })
}

fn inside_rings(rings: &[Vec<DVec2>], boxes: &[(DVec2, DVec2)], p: DVec2) -> bool {
    let mut inside = false;
    for (ring, (lo, hi)) in rings.iter().zip(boxes) {
        // A ray from a point outside the box of a ring crosses it an even
        // number of times.
        if p.x < lo.x || p.x > hi.x || p.y < lo.y || p.y > hi.y {
            continue;
        }
        for (i, &a) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()];
            if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) {
                inside = !inside;
            }
        }
    }
    inside
}

fn edge_distance(cx: &Cx, body: &Body, id: EdgeId, p: DVec3) -> f64 {
    let Some(e) = body.edge(id) else {
        return f64::INFINITY;
    };
    let mut t = e.curve.closest_point(p, cx.tol).t;
    if let Some(period) = e.curve.period() {
        t = e.range.lo + (t - e.range.lo).rem_euclid(period);
    }
    if t >= e.range.lo && t <= e.range.hi {
        e.curve.eval(t).distance(p)
    } else {
        let ends = [e.range.lo, e.range.hi].map(|t| e.curve.eval(t).distance(p));
        ends[0].min(ends[1])
    }
}

/// Whether `p` is on the face, away from its boundary.
fn well_inside(cx: &Cx, body: &Body, f: &Trimmed, p: DVec3) -> bool {
    let Some(face) = body.face(f.id) else {
        return false;
    };
    let r = face.surface.closest_point(p, cx.tol);
    if r.distance > MISSED * cx.tol.linear {
        return false;
    }
    let shifts = |period: Option<f64>| match period {
        Some(t) => vec![-t, 0.0, t],
        None => vec![0.0],
    };
    let within = shifts(face.surface.period_u()).iter().any(|&du| {
        shifts(face.surface.period_v()).iter().any(|&dv| {
            let uv = DVec2::new(r.u + du, r.v + dv);
            inside_rings(&f.loops, &f.ringed, uv)
        })
    });
    // Seams bound the parameter outline but not the face.
    within
        && f.bounding
            .iter()
            .all(|(e, wide)| !wide.contains(p) || edge_distance(cx, body, *e, p) > f.margin)
}

fn pair(cx: &Cx, body: &Body, a: &Trimmed, b: &Trimmed) -> Result<bool, OpsError> {
    let (Some(x), Some(y)) = (body.face(a.id), body.face(b.id)) else {
        return Ok(false);
    };
    let found = surface_surface(
        &x.surface,
        a.bounds,
        &y.surface,
        b.bounds,
        cx.tol,
        &cx.opts.solve,
    );
    let both = |p: DVec3| well_inside(cx, body, a, p) && well_inside(cx, body, b, p);
    let found = match found {
        Ok(found) => found,
        Err(e) => {
            // Neighbours meet along their edge, which may defeat the search.
            return if a.edges.iter().any(|e| b.edges.contains(e)) {
                Ok(false)
            } else {
                Err(cx.geometry(e))
            };
        }
    };
    if found.coincidence.is_some() {
        let samples = a.edges.iter().chain(&b.edges).filter_map(|&e| body.edge(e));
        return Ok(samples
            .flat_map(|e| [0.25, 0.5, 0.75].map(|f| e.curve.eval(e.range.lerp(f))))
            .any(|p| {
                let near = |f: &Trimmed| {
                    f.edges
                        .iter()
                        .any(|&e| edge_distance(cx, body, e, p) <= f.margin)
                };
                (well_inside(cx, body, a, p) && near(b)) || (well_inside(cx, body, b, p) && near(a))
            }));
    }
    Ok(found.curves.iter().any(|c| {
        (0..ALONG).any(|k| both(c.curve.eval(c.range.lerp((k as f64 + 0.5) / ALONG as f64))))
    }))
}

pub(super) fn check(cx: &Cx, body: &Body) -> Result<(), OpsError> {
    let faces: Vec<Trimmed> = body
        .face_ids()
        .filter_map(|f| trimmed(cx, body, f))
        .collect();
    let tree = Bvh::new(faces.iter().map(|f| f.boxed).collect());
    let mut near = Vec::new();
    for (i, a) in faces.iter().enumerate() {
        near.clear();
        tree.visit(|b| b.intersects(&a.boxed), &mut near);
        for b in near.iter().filter(|&&j| j > i).map(|&j| &faces[j]) {
            if pair(cx, body, a, b)? {
                return Err(cx.invalid(Reason::SelfIntersects {
                    first: a.id.0,
                    second: b.id.0,
                }));
            }
        }
    }
    Ok(())
}
