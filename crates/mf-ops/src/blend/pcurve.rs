//! Parameter-space curves of the trim lines and end curves.

use mf_geom::{
    Circle2, Curve2, Curve3, Ellipse2, Line2, NurbsCurve2, ParamCurve, ParamSurface, Surface,
};
use mf_math::{DAffine2, DVec2, DVec3, Interval, Tol};

/// Samples along an edge at which a straight pcurve is checked against it.
const STRAIGHT_SAMPLES: usize = 16;
/// Samples at which a fitted span is checked against the track.
const SPAN_SAMPLES: usize = 8;
/// Spans a range starts with, so that no feature hides between two samples.
const FIRST_SPANS: usize = 4;

/// Step inward from the end of a range, as a share of it, where a parameter is
/// read beside a singular point.
const INWARD: f64 = 1e-6;
/// Shortest span that is still split, as a share of the range: rounding.
const LEAST_SPAN: f64 = 1e-9;
/// Share of the tolerance that a fitted curve may leave the surface by when the
/// finer fit fails, or that a straight stand-in may be off.
const COARSE: f64 = 0.25;

/// A pcurve with the range matching the 3-D range.
pub(crate) type Pcurve = (Curve2, Interval);

/// Samples used to follow the parameters along a curve.
const TRACK: usize = 64;
/// Degree of a fitted pcurve.
const DEGREE: usize = 3;
/// Most spans of a fitted pcurve.
const MAX_SPANS: usize = 2048;
/// A fit aims this much closer than the tolerance, so areas are not limited by
/// it.
const FINE: f64 = 4e-3;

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
            let (a, b) = (e.major(), e.minor());
            let c = Ellipse2::new(at(g.origin), flat(g.x), a, b, g.z.dot(f.z) < 0.0).ok()?;
            (Curve2::Ellipse(c), range)
        }
        Curve3::Nurbs(n) => {
            let points = n.points().iter().map(|&p| at(p)).collect();
            let weights = n.weights().map(<[f64]>::to_vec);
            let c = NurbsCurve2::new(n.degree(), n.knots().to_vec(), points, weights).ok()?;
            (Curve2::Nurbs(c), range)
        }
    })
}

struct Track<'a> {
    surface: &'a Surface,
    curve: &'a Curve3,
    range: Interval,
    tol: &'a Tol,
    uv: Vec<DVec2>,
}

impl Track<'_> {
    /// Parameters at `t`; at a pole or apex `u` is taken just inside the range.
    fn raw(&self, t: f64) -> DVec2 {
        let p = self.curve.eval(t);
        let r = self.surface.closest_point(p, self.tol);
        let mut uv = DVec2::new(r.u, r.v);
        let singular = self.surface.derivs(r.u, r.v).du.length() <= self.tol.linear;
        if singular {
            let inward = if t < self.range.mid() { 1.0 } else { -1.0 };
            let near = self.curve.eval(t + inward * INWARD * self.range.length());
            uv.x = self.surface.closest_point(near, self.tol).u;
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
        let mut last = self.raw(self.range.lo);
        self.uv = vec![last];
        for i in 1..=TRACK {
            last = self.unwrap(self.raw(self.range.lerp(i as f64 / TRACK as f64)), last);
            self.uv.push(last);
        }
    }

    fn eval(&self, t: f64) -> DVec2 {
        let x = ((t - self.range.lo) / self.range.length() * TRACK as f64).clamp(0.0, TRACK as f64);
        let i = (x as usize).min(TRACK - 1);
        self.unwrap(self.raw(t), self.uv[i].lerp(self.uv[i + 1], x - i as f64))
    }

    /// The cubic span through the parameters at thirds of `[a, b]`, if it
    /// follows the curve to `within`.
    fn span(&self, a: f64, b: f64, within: f64) -> Option<[DVec2; 4]> {
        let q: [DVec2; 4] = std::array::from_fn(|i| self.eval(a + (b - a) * i as f64 / 3.0));
        let c1 = (q[0] * -5.0 + q[1] * 18.0 - q[2] * 9.0 + q[3] * 2.0) / 6.0;
        let c2 = (q[0] * 2.0 - q[1] * 9.0 + q[2] * 18.0 - q[3] * 5.0) / 6.0;
        let points = [q[0], c1, c2, q[3]];
        let follows = [0.13, 0.5, 0.87].iter().all(|&s: &f64| {
            let r = 1.0 - s;
            let w = [r * r * r, 3.0 * r * r * s, 3.0 * r * s * s, s * s * s];
            let uv: DVec2 = w.iter().zip(points).map(|(&w, p)| p * w).sum();
            self.surface
                .eval(uv.x, uv.y)
                .distance(self.curve.eval(a + (b - a) * s))
                <= within
        });
        follows.then_some(points)
    }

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
        (
            Curve2::Line(line),
            Interval::new(range.lo * k, range.hi * k),
        )
    } else {
        track
            .spline(FINE * tol.linear)
            .or_else(|| track.spline(COARSE * tol.linear))?
    };
    follows(surface, &found, curve, range, tol).then_some(found)
}

fn follows(surface: &Surface, pc: &Pcurve, curve: &Curve3, range: Interval, tol: &Tol) -> bool {
    (0..=SPAN_SAMPLES).all(|i| {
        let f = i as f64 / SPAN_SAMPLES as f64;
        let uv = pc.0.eval(pc.1.lerp(f));
        surface.eval(uv.x, uv.y).distance(curve.eval(range.lerp(f))) <= tol.linear
    })
}

/// The pcurve moved by whole periods so that the point at fraction `f` of it is
/// on the turn nearest `near`.
pub(crate) fn shifted(
    surface: &Surface,
    pc: Pcurve,
    f: f64,
    near: DVec2,
    tol: &Tol,
) -> Option<Pcurve> {
    let at = pc.0.eval(pc.1.lerp(f));
    let turn = |x: f64, y: f64, p: Option<f64>| p.map_or(0.0, |p| ((y - x) / p).round() * p);
    let by = DVec2::new(
        turn(at.x, near.x, surface.period_u()),
        turn(at.y, near.y, surface.period_v()),
    );
    if by == DVec2::ZERO {
        return Some(pc);
    }
    let m = DAffine2::from_translation(by);
    let moved = pc.0.transformed(&m, tol).ok()?;
    let range = Interval::new(
        pc.0.transformed_param(pc.1.lo, &m, tol),
        pc.0.transformed_param(pc.1.hi, &m, tol),
    );
    Some((moved, range))
}

/// The same points run the other way.
pub(crate) fn reversed(pc: &Pcurve) -> Pcurve {
    let range = Interval::new(pc.0.reversed_param(pc.1.hi), pc.0.reversed_param(pc.1.lo));
    (pc.0.reversed(), range)
}
