//! The new curve of an edge between its new vertices.

use std::f64::consts::{PI, TAU};

use mf_geom::{Circle3, Curve3, Line3, ParamCurve, ParamSurface, Surface, surface_surface};
use mf_math::{DVec3, Interval};
use mf_topo::Edge;

use super::Cx;
use super::pcurve::{Pcurve, reversed};
use super::solve::signed;
use crate::error::OpsError;

/// Samples along a candidate curve tested against both surfaces.
const SAMPLES: usize = 7;

/// A new edge: curve, range and, if found by intersection, the parameter-space
/// curves on the two surfaces.
pub(super) struct Refit {
    pub curve: Curve3,
    pub range: Interval,
    pub uv: Option<[Pcurve; 2]>,
}

fn lies_on(cx: &Cx, surfaces: [&Surface; 2], curve: &Curve3, range: Interval) -> bool {
    (0..SAMPLES).all(|i| {
        let p = curve.eval(range.lerp(i as f64 / (SAMPLES - 1) as f64));
        surfaces
            .iter()
            .all(|s| signed(s, p, cx.tol).0.abs() <= cx.tol.linear)
    })
}

/// The turn of `x` nearest `near`.
fn turn(x: f64, near: f64) -> f64 {
    x + ((near - x) / TAU).round() * TAU
}

fn line(a: DVec3, b: DVec3) -> Option<(Curve3, Interval)> {
    let l = Line3::through(a, b).ok()?;
    Some((Curve3::Line(l), Interval::new(0.0, a.distance(b))))
}

/// The circle with the old axis through the new start, up to the new end.
fn circle(cx: &Cx, old: &Edge, c: &Circle3, a: DVec3, b: DVec3) -> Option<(Curve3, Interval)> {
    let mut f = c.frame();
    f.origin += f.z * (a - f.origin).dot(f.z);
    let radius = (a - f.origin).length();
    if radius <= cx.tol.linear {
        return None;
    }
    let angle = |p: DVec3| (p - f.origin).dot(f.y).atan2((p - f.origin).dot(f.x));
    let lo = turn(angle(a), old.range.lo);
    let sweep = if old.start == old.end {
        TAU
    } else {
        turn(angle(b) - lo, old.range.length())
    };
    if sweep <= 0.0 {
        return None;
    }
    let curve = Circle3::new(f, radius).ok()?;
    Some((Curve3::Circle(curve), Interval::new(lo, lo + sweep)))
}

/// An arc of the intersection of the two surfaces from `a` to `b` (all the way
/// round for a closed edge), the one passing nearest `hint` and running the way
/// of `old`.
fn intersection(
    cx: &Cx,
    old: &Edge,
    surfaces: [&Surface; 2],
    (a, b): (DVec3, DVec3),
    hint: DVec3,
) -> Result<Option<Refit>, OpsError> {
    let found = surface_surface(
        surfaces[0],
        surfaces[0].domain(),
        surfaces[1],
        surfaces[1].domain(),
        cx.tol,
        &cx.opts.solve,
    )
    .map_err(|e| cx.geometry(e))?;
    let closed = old.start == old.end;
    let heading = old.curve.derivs(old.range.mid())[1];
    let mut best: Option<(f64, Refit)> = None;
    for c in found.curves {
        for flip in [false, true] {
            let curve = if flip {
                c.curve.reversed()
            } else {
                c.curve.clone()
            };
            let whole = if flip {
                let at = |t| c.curve.reversed_param(t);
                Interval::new(at(c.range.hi), at(c.range.lo))
            } else {
                c.range
            };
            let (Some(ta), Some(mut tb)) = (curve.param_of(a, cx.tol), curve.param_of(b, cx.tol))
            else {
                continue;
            };
            match curve.period() {
                Some(p) if closed => tb = ta + p,
                Some(p) if tb <= ta => tb += p,
                _ => {}
            }
            if tb <= ta || (closed && curve.derivs(0.5 * (ta + tb))[1].dot(heading) <= 0.0) {
                continue;
            }
            let range = Interval::new(ta, tb);
            let miss = curve.eval(range.mid()).distance(hint);
            if best.as_ref().is_some_and(|(m, _)| *m <= miss) {
                continue;
            }
            // Parameters correspond by fraction of the ranges, within the piece
            // the search returned; beyond it the pcurves are fitted afresh.
            let slack = cx.angle() * whole.length();
            let uv = (ta >= whole.lo - slack && tb <= whole.hi + slack).then(|| {
                let part = |pc: &mf_geom::Curve2, r: Interval| {
                    let (pc, r) = if flip {
                        reversed(&(pc.clone(), r))
                    } else {
                        (pc.clone(), r)
                    };
                    let at = |t: f64| r.lerp(((t - whole.lo) / whole.length()).clamp(0.0, 1.0));
                    (pc, Interval::new(at(ta), at(tb)))
                };
                [part(&c.pcurve_a, c.range_a), part(&c.pcurve_b, c.range_b)]
            });
            best = Some((miss, Refit { curve, range, uv }));
        }
    }
    Ok(best.map(|(_, r)| r))
}
/// The new curve of `old`, running from `a` to `b` on both surfaces.
pub(super) fn refit(
    cx: &Cx,
    old: &Edge,
    surfaces: [&Surface; 2],
    (a, b): (DVec3, DVec3),
) -> Result<Refit, OpsError> {
    let gone = || {
        cx.invalid(
            "the offset or angle is too large: an edge would vanish or turn over (the wall is \
             thicker than the part allows, or a face would disappear)",
        )
    };
    let closed = old.start == old.end;
    if !closed && a.distance(b) <= 2.0 * cx.tol.linear {
        return Err(gone());
    }
    let candidate = match &old.curve {
        Curve3::Line(l) => {
            if (b - a).dot(l.direction()) <= 0.0 {
                return Err(gone());
            }
            line(a, b)
        }
        Curve3::Circle(c) => circle(cx, old, c, a, b),
        _ => None,
    };
    let found = match candidate {
        Some((curve, range))
            if lies_on(cx, surfaces, &curve, range)
                && curve.eval(range.hi).distance(b) <= cx.tol.linear =>
        {
            Refit {
                curve,
                range,
                uv: None,
            }
        }
        _ => {
            let moved = 0.5 * (a - old.curve.eval(old.range.lo) + b - old.curve.eval(old.range.hi));
            let hint = old.curve.eval(old.range.mid()) + moved;
            intersection(cx, old, surfaces, (a, b), hint)?.ok_or_else(|| {
                cx.invalid(
                    "two neighbouring faces no longer meet along an edge: the change is too \
                     large, or faces joined tangentially are not moved together",
                )
            })?
        }
    };
    let along = found.curve.derivs(found.range.mid())[1].dot(old.curve.derivs(old.range.mid())[1]);
    let sweep_ok = match found.curve {
        Curve3::Circle(_) => closed || (found.range.length() - old.range.length()).abs() < PI,
        _ => true,
    };
    if along <= 0.0 || !sweep_ok {
        return Err(gone());
    }
    Ok(found)
}
