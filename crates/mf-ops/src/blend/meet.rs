//! Small intersection helpers used at the ends of blends.

use std::f64::consts::{PI, TAU};

use mf_geom::{
    Curve3, ParamCurve, ParamSurface, Surface, curve_curve_3d, curve_surface, surface_surface,
};
use mf_math::{DVec3, Frame, Interval, Tol};

use super::Cx;
use super::strip::Strip;
use super::sweep::Sweep;

use crate::reason::{Cause, Reason};

/// Length of a cross product of unit vectors above which two surfaces cross
/// rather than touch: below it the direction of the cut is rounding noise.
const CROSSING_SINE: f64 = 1e-9;

/// The part of a trim line searched round the sweep parameter `near`.
fn window(cx: &Cx, s: &Strip, near: f64) -> Interval {
    match s.sweep {
        Sweep::Linear(_) => Interval::new(near - cx.reach, near + cx.reach),
        Sweep::Revolved(_) => Interval::new(near - PI, near + PI),
    }
}

fn nearest(points: impl Iterator<Item = DVec3>, to: DVec3) -> Option<DVec3> {
    points.min_by(|a, b| a.distance(to).total_cmp(&b.distance(to)))
}

/// Where trim line `i` of a strip meets a surface, nearest `vertex`.
pub(crate) fn rail_surface(
    cx: &Cx,
    s: &Strip,
    i: usize,
    surface: &Surface,
    t: f64,
    vertex: DVec3,
) -> Result<DVec3, Reason> {
    let found = curve_surface(
        &s.rails[i],
        window(cx, s, t),
        surface,
        surface.domain(),
        cx.tol,
        &cx.opts.solve,
    )
    .map_err(|e| Reason::Geometry {
        cause: Cause::geom(&e),
    })?;
    nearest(found.points.iter().map(|h| h.point), vertex).ok_or(Reason::TrimNeverReaches)
}

pub(super) fn curves(
    cx: &Cx,
    a: (&Curve3, Interval),
    b: (&Curve3, Interval),
    vertex: DVec3,
) -> Result<DVec3, Reason> {
    let found = curve_curve_3d(a.0, a.1, b.0, b.1, cx.tol, &cx.opts.solve).map_err(|e| {
        Reason::Geometry {
            cause: Cause::geom(&e),
        }
    })?;
    nearest(found.points.iter().map(|h| h.point), vertex).ok_or(Reason::TrimsDoNotMeet)
}

/// Where trim line `i` of `a` meets trim line `j` of `b`.
pub(crate) fn rail_rail(
    cx: &Cx,
    (a, i, ta): (&Strip, usize, f64),
    (b, j, tb): (&Strip, usize, f64),
    vertex: DVec3,
) -> Result<DVec3, Reason> {
    curves(
        cx,
        (&a.rails[i], window(cx, a, ta)),
        (&b.rails[j], window(cx, b, tb)),
        vertex,
    )
}

/// How much closer than the body's tolerance an end curve is computed.
const FINE: f64 = 0.1;

/// Angle searched beyond the ends of an end curve.
const MARGIN: f64 = 0.6;

/// The part of a surface's parameters round the points `near`, the last of
/// which is in the middle of the others.
fn around(surface: &Surface, near: [DVec3; 3], tol: &Tol) -> (Interval, Interval) {
    let uv = near.map(|p| {
        let r = surface.closest_point(p, tol);
        [r.u, r.v]
    });
    let chord = near[0].distance(near[1]);
    let domain = surface.domain();
    let window = |k: usize, domain: Interval, period: Option<f64>| {
        let middle = uv[2][k];
        let turned = uv.map(|p| {
            let x = p[k];
            period.map_or(x, |t| x + ((middle - x) / t).round() * t)
        });
        let lo = turned.into_iter().fold(middle, f64::min);
        let hi = turned.into_iter().fold(middle, f64::max);
        match period {
            // Short of a full turn, so that a closed curve stays cut open.
            Some(t) => {
                let m = MARGIN.min((0.5 * (t - (hi - lo)) - MARGIN / 4.0).max(0.0));
                Interval::new(lo - m, hi + m)
            }
            None => Interval::new((lo - chord).max(domain.lo), (hi + chord).min(domain.hi)),
        }
    };
    (
        window(0, domain.0, surface.period_u()),
        window(1, domain.1, surface.period_v()),
    )
}

/// An arc of an intersection from `a` to `b`: curve, range, and whether the
/// range starts at `a`.
pub(crate) struct Arc {
    pub curve: Curve3,
    pub range: Interval,
    pub from_a: bool,
}

/// The arc of the intersection of two surfaces from `a` to `b` passing nearest
/// `hint`.
pub(crate) fn surface_arc(
    cx: &Cx,
    first: &Surface,
    second: &Surface,
    a: DVec3,
    b: DVec3,
    hint: DVec3,
) -> Result<Arc, Reason> {
    // The ends of the arc must lie on the trim lines closer than the body's
    // tolerance, or the loops round them do not close in parameter space.
    let fine = Tol {
        linear: FINE * cx.tol.linear,
        ..*cx.tol
    };
    let meet = |p: (Interval, Interval), q: (Interval, Interval)| {
        surface_surface(first, p, second, q, &fine, &cx.opts.solve)
    };
    let found = match meet(first.domain(), second.domain()) {
        // An arc of a closed curve with no period cannot be taken across the
        // curve's start, so such a curve is clipped round the arc instead.
        Ok(f)
            if f.curves
                .iter()
                .all(|c| !c.closed || c.curve.period().is_some()) =>
        {
            f
        }
        _ => meet(
            around(first, [a, b, hint], cx.tol),
            around(second, [a, b, hint], cx.tol),
        )
        .map_err(|e| Reason::Geometry {
            cause: Cause::geom(&e),
        })?,
    };
    let mut best: Option<(f64, Arc)> = None;
    for c in &found.curves {
        let (Some(ta), Some(tb)) = (c.curve.param_of(a, cx.tol), c.curve.param_of(b, cx.tol))
        else {
            continue;
        };
        let mut options = Vec::new();
        if c.curve.period().is_some() {
            let after = |x: f64, y: f64| if y > x { y } else { y + TAU };
            options.push((Interval::new(ta, after(ta, tb)), true));
            options.push((Interval::new(tb, after(tb, ta)), false));
        } else {
            options.push((Interval::new(ta.min(tb), ta.max(tb)), ta < tb));
        }
        for (range, from_a) in options {
            let miss = c.curve.eval(range.mid()).distance(hint);
            if best.as_ref().is_none_or(|(m, _)| miss < *m) {
                let arc = Arc {
                    curve: c.curve.clone(),
                    range,
                    from_a,
                };
                best = Some((miss, arc));
            }
        }
    }
    best.map(|(_, arc)| arc).ok_or(Reason::NotOneArc)
}

/// The mitre of two blends: exact for planes and for equal cylinders whose
/// axes cross.
pub(crate) fn mitre(
    cx: &Cx,
    first: &Surface,
    second: &Surface,
    a: DVec3,
    b: DVec3,
    hint: DVec3,
) -> Result<Arc, Reason> {
    if let (Surface::Plane(_), Surface::Plane(_)) = (first, second) {
        let line = mf_geom::Line3::through(a, b).map_err(|e| Reason::Geometry {
            cause: Cause::geom(&e),
        })?;
        return Ok(Arc {
            curve: Curve3::Line(line),
            range: Interval::new(0.0, a.distance(b)),
            from_a: true,
        });
    }
    if let (Surface::Cylinder(p), Surface::Cylinder(q)) = (first, second)
        && cx.tol.eq_len(p.radius(), q.radius())
    {
        let (f, g) = (p.frame(), q.frame());
        let n = f.z.cross(g.z);
        let apart = (g.origin - f.origin).dot(n.normalize_or_zero()).abs();
        if n.length() > CROSSING_SINE && apart <= cx.tol.linear {
            let t = (g.origin - f.origin).cross(g.z).dot(n) / n.length_squared();
            let centre = f.origin + f.z * t;
            let z = (a - centre).cross(b - centre).normalize_or_zero();
            let frame = Frame::from_origin_zx(centre, z, (a - centre).normalize_or_zero(), cx.tol)
                .map_err(|_| Reason::BadFrame)?;
            let plane = Surface::Plane(mf_geom::Plane::new(frame));
            return surface_arc(cx, first, &plane, a, b, hint);
        }
    }
    surface_arc(cx, first, second, a, b, hint)
}
