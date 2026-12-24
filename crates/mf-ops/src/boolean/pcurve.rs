//! The curve in a surface's parameter space of a 3-D curve lying on it, with
//! the same parameter up to an affine map.

use mf_geom::{
    Circle2, Curve2, Curve3, Ellipse2, Line2, NurbsCurve2, ParamCurve, ParamSurface, Surface,
};
use mf_math::{DAffine2, DVec2, DVec3, Interval, Tol};

/// Fractions of a span at which a fit is checked: off the fitted points and
/// not symmetric, so that an oscillation cannot vanish at all of them.
const PROBE_AT: [f64; 5] = [0.07, 0.3, 0.5, 0.7, 0.93];

/// Samples along an edge at which a straight pcurve is checked against it.
const STRAIGHT_SAMPLES: usize = 16;
/// Samples at which a fitted span is checked against the track.
const SPAN_SAMPLES: usize = 8;
/// Spans a range starts with, so that no feature hides between two samples.
const FIRST_SPANS: usize = 4;

/// Step inward from the end of a range, as a share of it, where a parameter is
/// read beside a singular point.
const INWARD: f64 = 1e-7;
/// Shortest span or parameter jump that is still looked at, as a share of the
/// range: rounding.
const LEAST_SPAN: f64 = 1e-9;
/// Share of the tolerance that a fitted curve may leave the surface by when the
/// finer fit fails, or that a straight stand-in may be off.
const COARSE: f64 = 0.25;

/// Samples used to follow the parameters along the curve.
const TRACK: usize = 64;
/// A fitted pcurve aims to be this much closer to its curve than the
/// tolerance, so that areas and volumes are not limited by the fit.
const FINE: f64 = 4e-3;
/// The part of [`FINE`] an ellipse is followed to: the two ellipses of equal
/// crossing cylinders bound nothing but curved faces, so no error of their
/// pcurves is hidden by a flat neighbour.
const FINE_ELLIPSE: f64 = FINE / 8.0;

fn fineness(curve: &Curve3) -> f64 {
    match curve {
        Curve3::Ellipse(_) => FINE_ELLIPSE,
        _ => FINE,
    }
}
/// Degree of a fitted pcurve.
pub(crate) const DEGREE: usize = 5;
/// Most spans of a fitted pcurve.
const MAX_SPANS: usize = 4096;

/// A pcurve with the range that corresponds to the 3-D range.
pub(crate) type Pcurve = (Curve2, Interval);

fn on_plane(surface: &Surface, curve: &Curve3, range: Interval) -> Option<Pcurve> {
    let Surface::Plane(plane) = surface else {
        return None;
    };
    let f = plane.frame();
    let flat = |v: DVec3| DVec2::new(v.dot(f.x), v.dot(f.y));
    let at = |p: DVec3| flat(p - f.origin);
    Some(match curve {
        Curve3::Line(l) => {
            let c = Line2::new(at(l.origin()), flat(l.direction())).ok()?;
            (Curve2::Line(c), range)
        }
        Curve3::Circle(c) => {
            let g = c.frame();
            let c = Circle2::new(at(g.origin), flat(g.x), c.radius(), g.z.dot(f.z) < 0.0).ok()?;
            (Curve2::Circle(c), range)
        }
        Curve3::Ellipse(e) => {
            let g = e.frame();
            let c = Ellipse2::new(
                at(g.origin),
                flat(g.x),
                e.major(),
                e.minor(),
                g.z.dot(f.z) < 0.0,
            )
            .ok()?;
            (Curve2::Ellipse(c), range)
        }
        Curve3::Nurbs(n) => {
            let c = NurbsCurve2::new(
                n.degree(),
                n.knots().to_vec(),
                n.points().iter().map(|&p| at(p)).collect(),
                n.weights().map(<[f64]>::to_vec),
            )
            .ok()?;
            (Curve2::Nurbs(c), range)
        }
    })
}

/// Points where a surface parametrisation collapses.
pub(crate) fn singular_points(surface: &Surface) -> Vec<DVec3> {
    match surface {
        Surface::Sphere(s) => {
            let f = s.frame();
            vec![f.origin + f.z * s.radius(), f.origin - f.z * s.radius()]
        }
        Surface::Cone(s) => {
            let f = s.frame();
            vec![f.origin + f.z * s.apex_v()]
        }
        _ => Vec::new(),
    }
}

/// Continuous parameters along a curve.
struct Track<'a> {
    surface: &'a Surface,
    curve: &'a Curve3,
    range: Interval,
    tol: &'a Tol,
    singular: Vec<DVec3>,
    at: Vec<f64>,
    uv: Vec<DVec2>,
}

impl Track<'_> {
    fn params(&self, t: f64) -> DVec2 {
        let r = self.surface.closest_point(self.curve.eval(t), self.tol);
        DVec2::new(r.u, r.v)
    }

    /// As [`Self::params`], taking the undetermined `u` of a singular point from
    /// just inside the range.
    fn raw(&self, t: f64) -> DVec2 {
        let p = self.curve.eval(t);
        let mut uv = self.params(t);
        if self
            .singular
            .iter()
            .any(|s| s.distance(p) <= self.tol.linear)
        {
            let inward = if t < self.range.mid() { 1.0 } else { -1.0 };
            uv.x = self.params(t + inward * INWARD * self.range.length()).x;
        }
        uv
    }

    fn unwrap(&self, uv: DVec2, near: DVec2) -> DVec2 {
        let turn = |x: f64, y: f64, p: Option<f64>| p.map_or(x, |p| x + ((y - x) / p).round() * p);
        DVec2::new(
            turn(uv.x, near.x, self.surface.period_u()),
            turn(uv.y, near.y, self.surface.period_v()),
        )
    }

    fn follow(&mut self) {
        let t = self.range;
        let even = |i: usize| t.lo + t.length() * i as f64 / TRACK as f64;
        let mid = TRACK / 2;
        let mut at = vec![even(mid)];
        let mut uv = vec![self.raw(even(mid))];
        for end in [TRACK, 0] {
            let start = at.partition_point(|&x| x < even(mid));
            let (mut last, mut value) = (even(mid), uv[start]);
            let mut ahead: Vec<f64> = (0..mid)
                .map(|j| even(if end == 0 { j } else { TRACK - j }))
                .collect();
            while let Some(&next) = ahead.last() {
                let found = self.unwrap(self.raw(next), value);
                // Only periodic parameters need close samples: theirs alone
                // are taken from the samples, to choose the turn. A length
                // parameter must not make the count grow with the size.
                let step = (found - value).abs();
                let turned = [self.surface.period_u(), self.surface.period_v()]
                    .into_iter()
                    .enumerate()
                    .filter(|p| p.1.is_some())
                    .fold(0.0, |m: f64, p| m.max(step[p.0]));
                if turned > 0.5 && (next - last).abs() > LEAST_SPAN * t.length() {
                    ahead.push(0.5 * (last + next));
                    continue;
                }
                ahead.pop();
                (last, value) = (next, found);
                let i = if end == 0 { 0 } else { at.len() };
                at.insert(i, next);
                uv.insert(i, found);
            }
        }
        (self.at, self.uv) = (at, uv);
    }

    fn eval(&self, t: f64) -> DVec2 {
        let i = self
            .at
            .partition_point(|&x| x < t)
            .clamp(1, self.at.len() - 1);
        let x = ((t - self.at[i - 1]) / (self.at[i] - self.at[i - 1])).clamp(0.0, 1.0);
        self.unwrap(self.raw(t), self.uv[i - 1].lerp(self.uv[i], x))
    }

    /// The Bezier span of degree [`DEGREE`] through the curve's parameters at
    /// even steps from `a` to `b`, and whether it follows the curve.
    fn span(&self, a: f64, b: f64, within: f64) -> Option<[DVec2; DEGREE + 1]> {
        let at = |i: usize| a + (b - a) * i as f64 / DEGREE as f64;
        let points = through(std::array::from_fn(|i| self.eval(at(i))));
        let follows = PROBE_AT.iter().all(|&s| {
            let uv: DVec2 = bernstein(s).iter().zip(points).map(|(&w, p)| p * w).sum();
            self.surface
                .eval(uv.x, uv.y)
                .distance(self.curve.eval(a + (b - a) * s))
                <= within
        });
        follows.then_some(points)
    }

    /// Piecewise polynomial interpolation, refined until it follows.
    fn spline(&self, within: f64) -> Option<Pcurve> {
        let r = self.range;
        let mut stack: Vec<(f64, f64)> = (0..4)
            .rev()
            .map(|i| {
                (
                    r.lerp(i as f64 / FIRST_SPANS as f64),
                    r.lerp((i + 1) as f64 / FIRST_SPANS as f64),
                )
            })
            .collect();
        let mut knots = vec![r.lo; DEGREE + 1];
        let mut points = vec![self.eval(r.lo)];
        let mut spans = 0;
        while let Some((a, b)) = stack.pop() {
            let Some(span) = self.span(a, b, within) else {
                let m = 0.5 * (a + b);
                if spans + stack.len() >= MAX_SPANS || b - a <= LEAST_SPAN * r.length() {
                    return None;
                }
                stack.extend([(m, b), (a, m)]);
                continue;
            };
            spans += 1;
            points.extend_from_slice(&span[1..]);
            knots.extend([b; DEGREE]);
        }
        knots.push(r.hi);
        let c = NurbsCurve2::new(DEGREE, knots, points, None).ok()?;
        Some((Curve2::Nurbs(c), r))
    }
}

/// The Bezier control points of the polynomial of degree [`DEGREE`] through
/// `points` at even steps.
pub(crate) fn through<P>(mut points: [P; DEGREE + 1]) -> [P; DEGREE + 1]
where
    P: Copy
        + std::ops::Sub<Output = P>
        + std::ops::Mul<f64, Output = P>
        + std::ops::Div<f64, Output = P>,
{
    let mut matrix: [[f64; DEGREE + 1]; DEGREE + 1] =
        std::array::from_fn(|i| bernstein(i as f64 / DEGREE as f64));
    // Gaussian elimination; the matrix is totally positive, so no pivoting is
    // needed.
    for k in 0..=DEGREE {
        for i in k + 1..=DEGREE {
            let f = matrix[i][k] / matrix[k][k];
            let row = matrix[k];
            for (x, y) in matrix[i].iter_mut().zip(row) {
                *x -= f * y;
            }
            points[i] = points[i] - points[k] * f;
        }
    }
    for i in (0..=DEGREE).rev() {
        for j in i + 1..=DEGREE {
            points[i] = points[i] - points[j] * matrix[i][j];
        }
        points[i] = points[i] / matrix[i][i];
    }
    points
}

/// The Bernstein polynomials of degree [`DEGREE`] at `s`.
pub(crate) fn bernstein(s: f64) -> [f64; DEGREE + 1] {
    let mut out = [0.0; DEGREE + 1];
    out[0] = 1.0;
    for n in 1..=DEGREE {
        for i in (0..=n).rev() {
            let left = if i > 0 { out[i - 1] * s } else { 0.0 };
            out[i] = out[i] * (1.0 - s) + left;
        }
    }
    out
}

/// The pcurve of `curve` over `range` on `surface`, or `None` if it cannot be
/// found to the tolerance.
pub(crate) fn pcurve(
    surface: &Surface,
    curve: &Curve3,
    range: Interval,
    tol: &Tol,
) -> Option<Pcurve> {
    if let Some(found) = on_plane(surface, curve, range) {
        return follows(surface, &found, curve, range, tol).then_some(found);
    }
    let mut track = Track {
        surface,
        curve,
        range,
        tol,
        singular: singular_points(surface),
        at: Vec::new(),
        uv: Vec::new(),
    };
    track.follow();
    let (a, b) = (track.eval(range.lo), track.eval(range.hi));
    let rate = (b - a) / range.length();
    let straight = (0..=STRAIGHT_SAMPLES).all(|i| {
        let t = range.lerp(i as f64 / STRAIGHT_SAMPLES as f64);
        let uv = a + rate * (t - range.lo);
        surface.eval(uv.x, uv.y).distance(curve.eval(t)) <= COARSE * tol.linear
    });
    let k = rate.length();
    let found = if straight && k > 0.0 {
        let line = Line2::new(a - rate * range.lo, rate).ok()?;
        let r = Interval {
            lo: range.lo * k,
            hi: range.hi * k,
        };
        (Curve2::Line(line), r)
    } else {
        track
            .spline(fineness(curve) * tol.linear)
            .or_else(|| track.spline(COARSE * tol.linear))?
    };
    follows(surface, &found, curve, range, tol).then_some(found)
}

/// Whether `pc` corresponds to the curve, fraction for fraction.
pub(crate) fn follows(
    surface: &Surface,
    pc: &Pcurve,
    curve: &Curve3,
    range: Interval,
    tol: &Tol,
) -> bool {
    (0..=SPAN_SAMPLES).all(|i| {
        let f = i as f64 / SPAN_SAMPLES as f64;
        let uv = pc.0.eval(pc.1.lerp(f));
        surface.eval(uv.x, uv.y).distance(curve.eval(range.lerp(f))) <= tol.linear
    })
}

/// The pcurve moved by whole periods so that its middle is on the turn nearest
/// the middle of the window.
pub(crate) fn in_window(
    surface: &Surface,
    window: (Interval, Interval),
    pc: Pcurve,
    tol: &Tol,
) -> Option<Pcurve> {
    let mid = pc.0.eval(pc.1.mid());
    let turn =
        |x: f64, w: Interval, p: Option<f64>| p.map_or(0.0, |p| ((w.mid() - x) / p).round() * p);
    let shift = DVec2::new(
        turn(mid.x, window.0, surface.period_u()),
        turn(mid.y, window.1, surface.period_v()),
    );
    if shift == DVec2::ZERO {
        return Some(pc);
    }
    let moved =
        pc.0.transformed(&DAffine2::from_translation(shift), tol)
            .ok()?;
    let range = Interval {
        lo: pc
            .0
            .transformed_param(pc.1.lo, &DAffine2::from_translation(shift), tol),
        hi: pc
            .0
            .transformed_param(pc.1.hi, &DAffine2::from_translation(shift), tol),
    };
    Some((moved, range))
}

/// The same points run the other way.
pub(crate) fn reversed(pc: &Pcurve) -> Pcurve {
    let c = pc.0.reversed();
    let r = Interval {
        lo: pc.0.reversed_param(pc.1.hi),
        hi: pc.0.reversed_param(pc.1.lo),
    };
    (c, r)
}
