//! Joining adjacent result faces that lie on one surface.
//!
//! [`BooleanOptions::merge_faces`](super::BooleanOptions::merge_faces) joins
//! faces of one name origin.
//! [`BooleanOptions::merge_instances`](super::BooleanOptions::merge_instances)
//! also joins faces whose origins differ in the instance marker only. The
//! joined face takes the name (and surface) of the part with the smallest
//! marker: the original's (marker 0) wherever it is one of the parts, else
//! that of the copy at the lowest place. A larger pattern only adds larger
//! places, so the name does not change with the number of instances.

use std::collections::BTreeSet;

use mf_geom::{ParamSurface, Surface};
use mf_math::{DVec2, DVec3, Tol};

use super::Cx;
use super::arrange::Half;
use super::assemble::Kept;
use super::cuts::surface_params;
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

/// Whether two curved surfaces are one set of points, however parametrised.
fn one_surface(a: &Surface, b: &Surface, tol: &Tol) -> bool {
    let close = |p: DVec3, q: DVec3| p.distance(q) <= tol.linear;
    let same = |x: f64, y: f64| (x - y).abs() <= tol.linear;
    match (a, b) {
        (Surface::Cylinder(a), Surface::Cylinder(b)) => {
            let (f, g) = (a.frame(), b.frame());
            let off = g.origin - f.origin;
            same(a.radius(), b.radius())
                && tol.parallel(f.z, g.z)
                && (off - f.z * off.dot(f.z)).length() <= tol.linear
        }
        (Surface::Sphere(a), Surface::Sphere(b)) => {
            close(a.frame().origin, b.frame().origin) && same(a.radius(), b.radius())
        }
        (Surface::Torus(a), Surface::Torus(b)) => {
            close(a.frame().origin, b.frame().origin)
                && tol.parallel(a.frame().z, b.frame().z)
                && same(a.major(), b.major())
                && same(a.minor(), b.minor())
        }
        (Surface::Cone(a), Surface::Cone(b)) => {
            let apex = |c: &mf_geom::Cone| c.frame().origin + c.frame().z * c.apex_v();
            // The way the nappe opens.
            let axis = |c: &mf_geom::Cone| c.frame().z * c.half_angle().signum();
            close(apex(a), apex(b))
                && axis(a).dot(axis(b)) > 0.0
                && tol.parallel(axis(a), axis(b))
                && (a.half_angle().abs() - b.half_angle().abs()).abs() <= tol.angular
        }
        _ => false,
    }
}

/// Whether two faces lie on one surface, facing the same way, and have the same
/// name origin, the instance marker aside where `instances` allows it.
fn joinable(cx: &Cx, m: &Model, a: &Kept, b: &Kept) -> bool {
    let tol = cx.tol;
    let instances = cx.opts.merge_instances;
    let origin = |k: &Kept| {
        k.name.map(|n| {
            let mut o = n.origin;
            if instances {
                o.instance = 0;
            }
            o
        })
    };
    // Without `merge_faces`, only what the copying made is joined.
    let copies = a.name.map(|n| n.origin.instance) != b.name.map(|n| n.origin.instance);
    if origin(a) != origin(b) || !(cx.opts.merge_faces || copies) {
        return false;
    }
    match (flat(a), flat(b)) {
        (Some((n, p)), Some((m, q))) => {
            n.dot(m) > 0.0 && tol.parallel(n, m) && (q - p).dot(n).abs() <= tol.linear
        }
        _ if a.surface == b.surface => a.reversed == b.reversed,
        _ if instances && one_surface(&a.surface, &b.surface, tol) => {
            // Facing the same way at a point of the first.
            let window = m.faces[a.face].window;
            let p = a.surface.eval(window.0.mid(), window.1.mid());
            let outward = |k: &Kept| {
                let w = m.faces[k.face].window;
                let uv = surface_params(cx, &k.surface, w, p);
                k.surface.normal(uv.x, uv.y) * if k.reversed { -1.0 } else { 1.0 }
            };
            outward(a).dot(outward(b)) > 0.0
        }
        _ => false,
    }
}

/// Whether the two uses of a shared edge lie at one place of the plane.
fn coincide(a: &Half, b: &Half) -> bool {
    let close = |p: DVec2, q: DVec2| p.distance(q) <= 1e-4;
    close(a.point(0.0), b.point(1.0)) && close(a.point(1.0), b.point(0.0))
}

/// The whole periods that bring `from` nearest `to`.
pub(super) fn turns(surface: &Surface, from: DVec2, to: DVec2) -> DVec2 {
    let one = |d: f64, p: Option<f64>| p.map_or(0.0, |p| (d / p).round() * p);
    DVec2::new(
        one(to.x - from.x, surface.period_u()),
        one(to.y - from.y, surface.period_v()),
    )
}

/// The loops of `b` with pcurves on the surface of `a`, each continuous and,
/// where it shares an edge with `a`, on the same turn there.
fn carried(cx: &Cx, m: &Model, g: &Graph, a: &Kept, b: &Kept) -> Option<Vec<Half>> {
    if a.surface == b.surface && a.reversed == b.reversed {
        return Some(b.loops.iter().flatten().cloned().collect());
    }
    let window = m.faces[a.face].window;
    let mut out = Vec::new();
    for l in &b.loops {
        let mut loop_: Vec<Half> = Vec::with_capacity(l.len());
        for h in l {
            let e = &g.edges[h.edge?];
            let found = pcurve(&a.surface, &e.curve, e.range, cx.tol)
                .and_then(|x| in_window(&a.surface, window, x, cx.tol))?;
            let (curve, range) = if h.reversed { reversed(&found) } else { found };
            let mut new = Half {
                pcurve: curve,
                range,
                shift: DVec2::ZERO,
                ..h.clone()
            };
            if let Some(last) = loop_.last() {
                new.shift = turns(&a.surface, new.point(0.0), last.point(1.0));
            }
            loop_.push(new);
        }
        let meet = loop_.iter().find_map(|y| {
            let mut x = a.loops.iter().flatten();
            let x = x.find(|x| x.edge == y.edge && x.reversed != y.reversed)?;
            Some(turns(&a.surface, y.point(0.0), x.point(1.0)))
        });
        if let Some(by) = meet {
            loop_.iter_mut().for_each(|h| h.shift += by);
        }
        out.extend(loop_);
    }
    Some(out)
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

/// The faces with every joinable pair made one, and the vertices of the faces
/// joined.
pub(crate) fn merge(
    cx: &Cx,
    m: &Model,
    g: &Graph,
    mut faces: Vec<Kept>,
) -> Result<(Vec<Kept>, BTreeSet<usize>), OpsError> {
    let marker = |k: &Kept| k.name.map_or(0, |n| n.origin.instance);
    let mut freed = BTreeSet::new();
    let mut i = 0;
    while i < faces.len() {
        let mut j = i + 1;
        while j < faces.len() {
            if !joinable(cx, m, &faces[i], &faces[j]) {
                j += 1;
                continue;
            }
            let copies = marker(&faces[i]) != marker(&faces[j]);
            let swap = marker(&faces[j]) < marker(&faces[i]);
            if swap {
                faces.swap(i, j);
            }
            let found = match join(cx, m, g, &faces[i], &faces[j]) {
                // Copies that cannot be traced as one face stay two.
                Err(_) if copies => None,
                other => other?,
            };
            let Some(loops) = found else {
                if swap {
                    faces.swap(i, j);
                }
                j += 1;
                continue;
            };
            // Every vertex of a joined face may now divide an edge in two for
            // nothing.
            let around = loops
                .iter()
                .flatten()
                .chain(faces[i].loops.iter().flatten());
            for h in around.chain(faces[j].loops.iter().flatten()) {
                freed.extend(h.ends);
            }
            faces[i].loops = loops;
            faces.remove(j);
            j = i + 1;
        }
        i += 1;
    }
    Ok((faces, freed))
}
