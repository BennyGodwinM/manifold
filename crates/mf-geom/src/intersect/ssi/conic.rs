//! Parabola and hyperbola branches as exact rational quadratic NURBS.

use mf_math::DVec3;

use crate::curve::{Curve3, NurbsCurve3};
use crate::error::GeomError;

/// Most spans a hyperbola branch is divided into before doubling; each covers
/// at most one unit of the hyperbolic angle up to this.
const MOST_SPANS: usize = 32;

fn knots(breaks: &[f64]) -> Vec<f64> {
    let mut k = Vec::new();
    for (i, &b) in breaks.iter().enumerate() {
        let n = if i == 0 || i + 1 == breaks.len() {
            3
        } else {
            2
        };
        k.extend(std::iter::repeat_n(b, n));
    }
    k
}

fn breaks(half: f64, pieces: usize) -> Vec<f64> {
    (0..=pieces)
        .map(|i| -half + 2.0 * half * i as f64 / pieces as f64)
        .collect()
}

/// `vertex + t * across + q t^2 * along` for `t` in `[-half, half]`; the
/// NURBS parameter is `t`.
pub(crate) fn parabola(
    vertex: DVec3,
    across: DVec3,
    along: DVec3,
    q: f64,
    half: f64,
) -> Result<Curve3, GeomError> {
    let at = |t: f64| vertex + across * t + along * (q * t * t);
    let b = breaks(half, 4);
    let mut points = vec![at(-half)];
    for w in b.windows(2) {
        let slope = across + along * (2.0 * q * w[0]);
        points.push(at(w[0]) + slope * (0.5 * (w[1] - w[0])));
        points.push(at(w[1]));
    }
    Ok(Curve3::Nurbs(NurbsCurve3::new(2, knots(&b), points, None)?))
}

/// `center + a cosh(p) + b sinh(p)` for `p` in `[-half, half]`; the knots are
/// the values of `p` at the segment ends.
pub(crate) fn hyperbola(center: DVec3, a: DVec3, b: DVec3, half: f64) -> Result<Curve3, GeomError> {
    let at = |p: f64| center + a * p.cosh() + b * p.sinh();
    let pieces = (half.ceil() as usize).clamp(1, MOST_SPANS) * 2;
    let br = breaks(half, pieces);
    let mut points = vec![at(-half)];
    let mut weights = vec![1.0];
    for w in br.windows(2) {
        let h = 0.5 * (w[1] - w[0]);
        let m = 0.5 * (w[0] + w[1]);
        points.push(center + (a * m.cosh() + b * m.sinh()) / h.cosh());
        weights.push(h.cosh());
        points.push(at(w[1]));
        weights.push(1.0);
    }
    Ok(Curve3::Nurbs(NurbsCurve3::new(
        2,
        knots(&br),
        points,
        Some(weights),
    )?))
}
