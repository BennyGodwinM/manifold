//! Surfaces of revolution that have no analytic form, and their pcurves.

use mf_geom::{
    Circle2, Curve2, NurbsCurve2, NurbsSurface, ParamCurve, Surface, arc_angle_to_param,
};
use mf_math::{DVec2, DVec3, Frame, Interval, Tol};

use crate::error::OpsError;
use crate::primitives::{geom, span};

/// Cubic pieces a fit starts with: one per quarter turn.
const FIRST_PIECES: usize = 4;

/// Share of the tolerance that a fitted spline may miss the swept curve by.
const FIT: f64 = 0.1;

const OP: &str = "revolve";
/// Most Bezier pieces per quarter turn of a fitted pcurve.
const MAX_PIECES: usize = 1024;

/// The point at radius `p.x`, height `p.y` and longitude zero of `axis`, turned
/// by `(c, s)` about its `z`.
fn turned(axis: &Frame, p: DVec2, c: f64, s: f64) -> DVec3 {
    axis.origin + (axis.x * c + axis.y * s) * p.x + axis.z * p.y
}

/// Unit circle arc over the longitudes `u`.
fn arc(u: Interval) -> Result<NurbsCurve2, OpsError> {
    let circle = geom(OP, Circle2::new(DVec2::ZERO, DVec2::X, 1.0, false))?;
    geom(OP, circle.to_nurbs(u))
}

/// Exact NURBS surface swept by the meridian `(r, z)` curve over the longitudes
/// `u`; `v` is the meridian parameter.
pub(super) fn revolved_nurbs(
    axis: &Frame,
    meridian: &NurbsCurve2,
    u: Interval,
) -> Result<Surface, OpsError> {
    let arc = arc(u)?;
    let weight = |c: &NurbsCurve2, i: usize| c.weights().map_or(1.0, |w| w[i]);
    let mut points = Vec::new();
    let mut weights = Vec::new();
    for (i, &q) in arc.points().iter().enumerate() {
        for (j, &p) in meridian.points().iter().enumerate() {
            points.push(turned(axis, p, q.x, q.y));
            weights.push(weight(&arc, i) * weight(meridian, j));
        }
    }
    let surface = geom(
        OP,
        NurbsSurface::new(
            (2, meridian.degree()),
            arc.knots().to_vec(),
            meridian.knots().to_vec(),
            points,
            Some(weights),
        ),
    )?;
    Ok(Surface::Nurbs(surface))
}

/// Pcurve of the circle at meridian parameter `v` on [`revolved_nurbs`], with
/// the longitude as parameter. The surface's `u` is not the longitude inside a
/// quarter turn, so the map is fitted by cubic pieces to a fraction of the
/// tolerance at `radius`. The curve lies exactly on the line `v`.
pub(super) fn circle_pcurve(
    u: Interval,
    v: f64,
    radius: f64,
    tol: &Tol,
) -> Result<(Curve2, Interval), OpsError> {
    let arc = arc(u)?;
    let mut quarters: Vec<f64> = arc.knots().to_vec();
    quarters.dedup();
    let quarter = (quarters[quarters.len() - 1] - quarters[0]) / (quarters.len() - 1) as f64;
    let step = quarter * 0.5;
    let half_tan = (0.5 * step).tan();
    // The surface parameter and its derivative at `a` in the quarter at `lo`.
    let value = |lo: f64, a: f64| {
        let psi = a - lo - step;
        let t = 0.5 * (1.0 + (0.5 * psi).tan() / half_tan);
        let slope = quarter * 0.25 / ((0.5 * psi).cos().powi(2) * half_tan);
        (lo + t * quarter, slope)
    };
    let mut pieces = FIRST_PIECES;
    loop {
        let h = quarter / pieces as f64;
        let mut x = vec![u.lo];
        let mut knots = vec![u.lo; 4];
        let mut worst: f64 = 0.0;
        for (q, w) in quarters.windows(2).enumerate() {
            for k in 0..pieces {
                let a = w[0] + h * k as f64;
                let last = q + 2 == quarters.len() && k + 1 == pieces;
                let z = if k + 1 == pieces { w[1] } else { a + h };
                let ((p0, m0), (p1, m1)) = (value(w[0], a), value(w[0], z));
                let third = (z - a) / 3.0;
                let c = [p0, p0 + m0 * third, p1 - m1 * third, p1];
                let mid = (c[0] + 3.0 * c[1] + 3.0 * c[2] + c[3]) / 8.0;
                let exact = arc_angle_to_param(u.lo, u.hi, 0.5 * (a + z));
                worst = worst.max((mid - exact).abs());
                x.extend_from_slice(&c[1..]);
                if !last {
                    knots.extend([z; 3]);
                }
            }
        }
        if worst * radius <= FIT * tol.linear || pieces >= MAX_PIECES {
            knots.extend([u.hi; 4]);
            let n = x.len();
            x[n - 1] = u.hi;
            let points = x.into_iter().map(|x| DVec2::new(x, v)).collect();
            let curve = geom(OP, NurbsCurve2::new(3, knots, points, None))?;
            return Ok((Curve2::Nurbs(curve), span(u.lo, u.hi)));
        }
        pieces *= 2;
    }
}
