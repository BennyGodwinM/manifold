//! Joining adjacent result faces of one surface and one name origin.

use mf_geom::Surface;
use mf_math::{DVec2, DVec3, Tol};

use super::Cx;
use super::arrange::Half;
use super::assemble::Kept;
use super::input::Model;
use super::pcurve::{in_window, pcurve, reversed};
use super::split::Graph;
use super::trace::trace;
use crate::error::OpsError;

/// The outward normal of a result face on a plane, and a point of the plane.
fn flat(k: &Kept) -> Option<(DVec3, DVec3)> {
    let Surface::Plane(p) = &k.surface else {
        return None;
    };
    let f = p.frame();
    Some((if k.reversed { -f.z } else { f.z }, f.origin))
}

/// Whether two faces lie on one surface, facing the same way, and have the same
/// name origin. Curved surfaces must be given identically.
fn joinable(a: &Kept, b: &Kept, tol: &Tol) -> bool {
    let origin = |k: &Kept| k.name.map(|n| n.origin);
    if origin(a) != origin(b) {
        return false;
    }
    match (flat(a), flat(b)) {
        (Some((n, p)), Some((m, q))) => {
            n.dot(m) > 0.0 && tol.parallel(n, m) && (q - p).dot(n).abs() <= tol.linear
        }
        _ => a.reversed == b.reversed && a.surface == b.surface,
    }
}

/// Whether the two uses of a shared edge lie at one place of the plane.
fn coincide(a: &Half, b: &Half) -> bool {
    let close = |p: DVec2, q: DVec2| p.distance(q) <= 1e-4;
    close(a.point(0.0), b.point(1.0)) && close(a.point(1.0), b.point(0.0))
}

/// The half-edges of `b` with pcurves on the surface of `a`.
fn carried(cx: &Cx, m: &Model, g: &Graph, a: &Kept, b: &Kept) -> Option<Vec<Half>> {
    let halves = b.loops.iter().flatten().cloned();
    if a.surface == b.surface && a.reversed == b.reversed {
        return Some(halves.collect());
    }
    let window = m.faces[a.face].window;
    halves
        .map(|h| {
            let e = &g.edges[h.edge?];
            let found = pcurve(&a.surface, &e.curve, e.range, cx.tol)
                .and_then(|x| in_window(&a.surface, window, x, cx.tol))?;
            let (curve, range) = if h.reversed { reversed(&found) } else { found };
            Some(Half {
                pcurve: curve,
                range,
                shift: DVec2::ZERO,
                ..h
            })
        })
        .collect()
}

/// Two faces as one, if they share edges and the union traces cleanly.
fn join(
    cx: &Cx,
    m: &Model,
    g: &Graph,
    a: &Kept,
    b: &Kept,
) -> Result<Option<Vec<Vec<Half>>>, OpsError> {
    let shares = a
        .loops
        .iter()
        .flatten()
        .any(|x| x.edge.is_some() && b.loops.iter().flatten().any(|y| x.edge == y.edge));
    if !shares {
        return Ok(None);
    }
    let Some(second) = carried(cx, m, g, a, b) else {
        return Ok(None);
    };
    let first: Vec<&Half> = a.loops.iter().flatten().collect();
    let shared: Vec<usize> = first
        .iter()
        .filter(|x| {
            second
                .iter()
                .any(|y| x.edge.is_some() && x.edge == y.edge && coincide(x, y))
        })
        .filter_map(|x| x.edge)
        .collect();
    if shared.is_empty() {
        return Ok(None);
    }
    let rest: Vec<Half> = first
        .into_iter()
        .chain(&second)
        .filter(|h| h.edge.is_none_or(|e| !shared.contains(&e)))
        .cloned()
        .collect();
    let over = a.reversed != m.faces[a.face].reversed;
    let mut face = trace(cx, &m.faces[a.face], over, rest, Vec::new())?;
    Ok((face.len() == 1).then(|| face.remove(0)))
}

pub(crate) fn merge(
    cx: &Cx,
    m: &Model,
    g: &Graph,
    mut faces: Vec<Kept>,
) -> Result<Vec<Kept>, OpsError> {
    let mut i = 0;
    while i < faces.len() {
        let mut j = i + 1;
        while j < faces.len() {
            if joinable(&faces[i], &faces[j], cx.tol)
                && let Some(loops) = join(cx, m, g, &faces[i], &faces[j])?
            {
                faces[i].loops = loops;
                faces.remove(j);
                j = i + 1;
            } else {
                j += 1;
            }
        }
        i += 1;
    }
    Ok(faces)
}
