//! Small intersection helpers used at the ends of blends.

use std::f64::consts::{PI, TAU};

use mf_geom::{
    Curve3, ParamCurve, ParamSurface, Surface, curve_curve_3d, curve_surface, surface_surface,
};
use mf_math::{DVec3, Frame, Interval};

use super::Cx;
use super::strip::Strip;
use super::sweep::Sweep;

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
) -> Result<DVec3, String> {
    let found = curve_surface(
        &s.rails[i],
        window(cx, s, t),
        surface,
        surface.domain(),
        cx.tol,
        &cx.opts.solve,
    )
    .map_err(|e| e.to_string())?;
    nearest(found.points.iter().map(|h| h.point), vertex)
        .ok_or_else(|| "a trim line never reaches the neighbouring face".to_owned())
}

fn curves(
    cx: &Cx,
    a: (&Curve3, Interval),
    b: (&Curve3, Interval),
    vertex: DVec3,
) -> Result<DVec3, String> {
    let found =
        curve_curve_3d(a.0, a.1, b.0, b.1, cx.tol, &cx.opts.solve).map_err(|e| e.to_string())?;
    nearest(found.points.iter().map(|h| h.point), vertex)
        .ok_or_else(|| "two trim lines do not meet".to_owned())
}

/// Where trim line `i` of `a` meets trim line `j` of `b`.
pub(crate) fn rail_rail(
    cx: &Cx,
    (a, i, ta): (&Strip, usize, f64),
    (b, j, tb): (&Strip, usize, f64),
    vertex: DVec3,
) -> Result<DVec3, String> {
    curves(
        cx,
        (&a.rails[i], window(cx, a, ta)),
        (&b.rails[j], window(cx, b, tb)),
        vertex,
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
) -> Result<Arc, String> {
    let found = surface_surface(
        first,
        first.domain(),
        second,
        second.domain(),
        cx.tol,
        &cx.opts.solve,
    )
    .map_err(|e| e.to_string())?;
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
    best.map(|(_, arc)| arc)
        .ok_or_else(|| "the blend surface does not cross the neighbouring face in one arc".into())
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
) -> Result<Arc, String> {
    if let (Surface::Plane(_), Surface::Plane(_)) = (first, second) {
        let line = mf_geom::Line3::through(a, b).map_err(|e| e.to_string())?;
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
        if n.length() > 1e-9 && apart <= cx.tol.linear {
            let t = (g.origin - f.origin).cross(g.z).dot(n) / n.length_squared();
            let centre = f.origin + f.z * t;
            let z = (a - centre).cross(b - centre).normalize_or_zero();
            let frame = Frame::from_origin_zx(centre, z, (a - centre).normalize_or_zero(), cx.tol)
                .map_err(|e| e.to_string())?;
            let plane = Surface::Plane(mf_geom::Plane::new(frame));
            return surface_arc(cx, first, &plane, a, b, hint);
        }
    }
    surface_arc(cx, first, second, a, b, hint)
}
