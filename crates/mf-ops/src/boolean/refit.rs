//! Traced intersection curves made exact and compact.
//!
//! A marched curve follows its surfaces only to the tracing tolerance, with a
//! great many cubic spans. Here it serves as a guide: points are brought onto
//! both surfaces to rounding, and a curve of degree [`DEGREE`] is put through
//! them with far fewer spans. Areas, volumes and the checker all gain.

use mf_geom::{Curve3, NurbsCurve3, ParamCurve, ParamSurface, Surface};
use mf_math::{DMat3, DVec3, Interval, Tol};

use super::pcurve::{DEGREE, through};

use crate::limits::MISSED;

/// Points a curve is first fitted through: enough for one turn of a circle.
const ANCHORS: usize = 8;

/// Fractions of a span at which a fit is checked: off the fitted points and
/// not symmetric, so that an oscillation cannot vanish at all of them.
const PROBE_AT: [f64; 5] = [0.07, 0.3, 0.5, 0.7, 0.93];

/// Share of [`MIN_SINE`] under which the Newton system counts as singular.
const SINGULAR: f64 = 1e-2;
/// Newton stops when a step is this share of the fit tolerance.
const CONVERGED: f64 = 1e-3;
/// Rounding of a point's coordinates, in units of the last place, below which a
/// Newton step cannot improve it.
const ULPS: f64 = 8.0;

/// The curve aims to stay this much closer to the surfaces than the tolerance.
const FINE: f64 = 1e-3;
/// Most spans of a refitted curve.
const MAX_SPANS: usize = 2048;
/// Newton steps per point.
const STEPS: usize = 20;
/// Smallest sine of the angle between the surfaces at which a point is still
/// well determined.
const MIN_SINE: f64 = 1e-4;

struct Pair<'a> {
    surfaces: [&'a Surface; 2],
    tol: &'a Tol,
}

impl Pair<'_> {
    /// Signed distance of `p` from a surface and the normal there.
    fn distance(&self, i: usize, p: DVec3) -> (f64, DVec3) {
        let s = self.surfaces[i];
        let foot = s.closest_point(p, self.tol);
        let n = s.normal(foot.u, foot.v);
        ((p - s.eval(foot.u, foot.v)).dot(n), n)
    }

    /// The point of both surfaces on the plane through `at` with normal
    /// `across`, starting from `at`.
    fn onto(&self, at: DVec3, across: DVec3) -> Option<DVec3> {
        let mut p = at;
        for _ in 0..STEPS {
            let (a, n) = self.distance(0, p);
            let (b, m) = self.distance(1, p);
            let c = (p - at).dot(across);
            if n.cross(m).length() < MIN_SINE {
                return None;
            }
            let jacobian = DMat3::from_cols(n, m, across).transpose();
            if jacobian.determinant().abs() < MIN_SINE * SINGULAR {
                return None;
            }
            let step = jacobian.inverse() * DVec3::new(a, b, c);
            p -= step;
            if step.length()
                <= CONVERGED * FINE * self.tol.linear + ULPS * f64::EPSILON * p.length()
            {
                return Some(p);
            }
        }
        let close = |i| self.distance(i, p).0.abs() <= 0.1 * FINE * self.tol.linear;
        (close(0) && close(1)).then_some(p)
    }

    /// The span between two points of the intersection, or `None` if it does
    /// not yet follow the surfaces.
    fn span(&self, a: DVec3, b: DVec3) -> Option<[DVec3; DEGREE + 1]> {
        let chord = (b - a).try_normalize()?;
        let mut data = [a; DEGREE + 1];
        for (i, x) in data.iter_mut().enumerate().skip(1) {
            *x = if i == DEGREE {
                b
            } else {
                self.onto(a.lerp(b, i as f64 / DEGREE as f64), chord)?
            };
        }
        let points = through(data);
        let follows = PROBE_AT.iter().all(|&s| {
            let p: DVec3 = super::pcurve::bernstein(s)
                .iter()
                .zip(points)
                .map(|(&w, q)| q * w)
                .sum();
            (0..2).all(|i| self.distance(i, p).0.abs() <= FINE * self.tol.linear)
        });
        follows.then_some(points)
    }
}

/// A closer and smaller curve for the part `range` of a traced curve of two
/// surfaces, or `None` where the surfaces cross at too flat an angle.
pub(crate) fn refit(
    guide: &Curve3,
    range: Interval,
    surfaces: [&Surface; 2],
    tol: &Tol,
) -> Option<(Curve3, Interval)> {
    let pair = Pair { surfaces, tol };
    let anchor = |i: usize| {
        let t = range.lerp(i as f64 / ANCHORS as f64);
        let along = guide.derivs(t)[1].try_normalize()?;
        pair.onto(guide.eval(t), along)
    };
    let mut anchors = (0..=ANCHORS).map(anchor).collect::<Option<Vec<_>>>()?;
    // A closed curve must close exactly.
    if guide.eval(range.lo).distance(guide.eval(range.hi)) <= tol.linear {
        anchors[ANCHORS] = anchors[0];
    }
    let mut stack: Vec<(DVec3, DVec3)> = anchors.windows(2).map(|w| (w[0], w[1])).rev().collect();
    let mut knots = vec![0.0; DEGREE + 1];
    let mut points = vec![anchors[0]];
    let (mut spans, mut length) = (0, 0.0);
    while let Some((a, b)) = stack.pop() {
        let Some(span) = pair.span(a, b) else {
            if spans + stack.len() >= MAX_SPANS || a.distance(b) <= MISSED * tol.linear {
                return None;
            }
            let chord = (b - a).try_normalize()?;
            let mid = pair.onto(a.lerp(b, 0.5), chord)?;
            stack.extend([(mid, b), (a, mid)]);
            continue;
        };
        spans += 1;
        length += a.distance(b);
        points.extend_from_slice(&span[1..]);
        knots.extend([length; DEGREE]);
    }
    knots.push(length);
    let curve = NurbsCurve3::new(DEGREE, knots, points, None).ok()?;
    Some((
        Curve3::Nurbs(curve),
        Interval {
            lo: 0.0,
            hi: length,
        },
    ))
}
