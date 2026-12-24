//! Parameter-space curves of exact curves: exact where possible.

use mf_math::{DVec2, DVec3, Interval, Tol};

use super::fit::{Knot, refine, spline};
use super::side::Side;
use crate::curve::{Circle2, Curve2, Curve3, Ellipse2, Line2, NurbsCurve2, ParamCurve};
use crate::error::GeomError;
use crate::limits::SolveOptions;
use crate::reasons::Reason;
use crate::surface::Surface;

/// Shares of the tolerance within which a straight stand-in, and a marched
/// pcurve, follow the curve: the rest is left to the curve's own error.
const STRAIGHT_SHARE: f64 = 0.25;
/// See [`STRAIGHT_SHARE`].
const MARCH_SHARE: f64 = 0.5;

/// Share of the range stepped away from a singular end, where the longitude is
/// not defined.
const PAST_SINGULAR: f64 = 1e-7;
/// Smallest parameter gap, as a share of the step, that is still halved.
const SMALLEST_GAP: f64 = 1e-9;
/// Finite difference step for the derivative, as a share of the range.
const DIFFERENCE_STEP: f64 = 1e-6;

/// Samples used to follow the parameters of a piece continuously.
const TRACK: usize = 64;

pub(super) struct Context<'a> {
    pub sides: &'a [Side; 2],
    pub tol: &'a Tol,
    pub opts: &'a SolveOptions,
}
/// Parameters along `curve` over `[t0, t1]`, continuous and inside `side`.
pub(super) struct Track<'a> {
    side: &'a Side,
    curve: &'a Curve3,
    t: Interval,
    /// Sample parameters, closer together where a surface parameter turns
    /// fast (past a pole), and the surface parameters there.
    at: Vec<f64>,
    uv: Vec<DVec2>,
}

impl<'a> Track<'a> {
    /// Parameters at `t`, moved off a singular point from inside the piece.
    fn raw(side: &Side, curve: &Curve3, range: Interval, t: f64) -> DVec2 {
        let p = curve.eval(t);
        let singular = side
            .singular_points()
            .iter()
            .any(|&s| s.distance(p) <= side.tol.linear);
        if singular {
            let inward = if t < range.mid() { 1.0 } else { -1.0 };
            let mut uv = side.params(curve.eval(t + inward * PAST_SINGULAR * range.length()));
            // The collapsed coordinate comes from nearby, the other is exact.
            uv.y = side.params(p).y;
            return uv;
        }
        side.params(p)
    }

    pub fn new(side: &'a Side, curve: &'a Curve3, t: Interval) -> Option<Self> {
        let raw = |x: f64| Self::raw(side, curve, t, x);
        let even = |i: usize| t.lo + t.length() * i as f64 / TRACK as f64;
        let mid = TRACK / 2;
        let mut at = vec![even(mid)];
        let mut uv = vec![side.place(raw(even(mid)))?];
        // Walk from the middle to either end.
        for end in [TRACK, 0] {
            let (mut last, mut value) = (even(mid), uv[at.partition_point(|&x| x < even(mid))]);
            let mut ahead: Vec<f64> = (0..mid)
                .map(|j| even(if end == 0 { j } else { TRACK - j }))
                .collect();
            while let Some(&next) = ahead.last() {
                let found = side.unwrap(raw(next), value);
                // Only periodic parameters need close samples: theirs alone
                // are taken from the samples, to choose the turn. A length
                // parameter must not make the count grow with the size.
                let step = (found - value).abs();
                let turned = side
                    .periods()
                    .into_iter()
                    .enumerate()
                    .filter(|p| p.1.is_some())
                    .fold(0.0, |m: f64, p| m.max(step[p.0]));
                if turned > 0.5 && (next - last).abs() > SMALLEST_GAP * t.length() {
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
        Some(Track {
            side,
            curve,
            t,
            at,
            uv,
        })
    }

    pub fn at(&self, t: f64) -> DVec2 {
        let i = self
            .at
            .partition_point(|&x| x < t)
            .clamp(1, self.at.len() - 1);
        let x = ((t - self.at[i - 1]) / (self.at[i] - self.at[i - 1])).clamp(0.0, 1.0);
        self.side.unwrap(
            Self::raw(self.side, self.curve, self.t, t),
            self.uv[i - 1].lerp(self.uv[i], x),
        )
    }
}

/// The exact image of a curve lying on a plane.
fn on_plane(
    side: &Side,
    curve: &Curve3,
    range: Interval,
) -> Result<Option<(Curve2, Interval)>, GeomError> {
    let Surface::Plane(plane) = &side.surface else {
        return Ok(None);
    };
    let f = plane.frame();
    let flat = |v: DVec3| DVec2::new(v.dot(f.x), v.dot(f.y));
    let at = |p: DVec3| flat(p - f.origin);
    Ok(Some(match curve {
        Curve3::Line(l) => {
            let c = Line2::new(at(l.origin()), flat(l.direction()))?;
            (Curve2::Line(c), range)
        }
        Curve3::Circle(c) => {
            let g = c.frame();
            let c2 = Circle2::new(at(g.origin), flat(g.x), c.radius(), g.z.dot(f.z) < 0.0)?;
            (Curve2::Circle(c2), range)
        }
        Curve3::Ellipse(e) => {
            let g = e.frame();
            let c2 = Ellipse2::new(
                at(g.origin),
                flat(g.x),
                e.major(),
                e.minor(),
                g.z.dot(f.z) < 0.0,
            )?;
            (Curve2::Ellipse(c2), range)
        }
        Curve3::Nurbs(n) => {
            let c = NurbsCurve2::new(
                n.degree(),
                n.knots().to_vec(),
                n.points().iter().map(|&p| at(p)).collect(),
                n.weights().map(<[f64]>::to_vec),
            )?;
            (Curve2::Nurbs(c), range)
        }
    }))
}

/// Pcurve of `curve` over `range` on `side`: exact where possible.
pub(super) fn pcurve(
    cx: &Context,
    side: &Side,
    curve: &Curve3,
    range: Interval,
) -> Result<(Curve2, Interval), GeomError> {
    if let Some(found) = on_plane(side, curve, range)? {
        return Ok(found);
    }
    let finite = range.lo.is_finite() && range.hi.is_finite();
    // Unbounded lines are rulings: their parameters are affine.
    let probe = if finite {
        range
    } else {
        let lo = if range.lo.is_finite() {
            range.lo
        } else {
            range.hi.min(0.0) - 1.0
        };
        Interval {
            lo,
            hi: if range.hi.is_finite() {
                range.hi
            } else {
                lo + 2.0
            },
        }
    };
    let track =
        Track::new(side, curve, probe).ok_or(GeomError::Undecided(Reason::PieceLeftPatch))?;
    let (a, b) = (track.at(probe.lo), track.at(probe.hi));
    let rate = (b - a) / probe.length();
    let straight = (0..=16).all(|i| {
        let t = probe.lerp(i as f64 / 16.0);
        side.eval(a + rate * (t - probe.lo)).distance(curve.eval(t))
            <= STRAIGHT_SHARE * cx.tol.linear
    });
    if straight && rate.length() > 0.0 {
        let line = Line2::new(a - rate * probe.lo, rate)?;
        let k = rate.length();
        // Range on the line covering the piece.
        let origin = line.origin();
        let zero = (a - rate * probe.lo - origin).dot(line.direction());
        let r = Interval {
            lo: zero + range.lo * k,
            hi: zero + range.hi * k,
        };
        return Ok((Curve2::Line(line), r));
    }
    if !finite {
        return Err(GeomError::UnboundedRange);
    }
    let h = DIFFERENCE_STEP * range.length();
    let knot = |t: f64| {
        let uv = track.at(t);
        let d = if t - h < range.lo {
            (track.at(t + h) * 4.0 - track.at(t + 2.0 * h) - uv * 3.0) / (2.0 * h)
        } else if t + h > range.hi {
            (uv * 3.0 - track.at(t - h) * 4.0 + track.at(t - 2.0 * h)) / (2.0 * h)
        } else {
            (track.at(t + h) - track.at(t - h)) / (2.0 * h)
        };
        let mut k = Knot {
            s: t,
            y: [0.0; 7],
            dy: [0.0; 7],
        };
        (k.y[0], k.y[1], k.dy[0], k.dy[1]) = (uv.x, uv.y, d.x, d.y);
        k
    };
    let seeds = (0..=8).map(|i| knot(range.lerp(i as f64 / 8.0))).collect();
    let knots = refine(
        seeds,
        |a, b| Ok(knot(0.5 * (a.s + b.s))),
        |t, y| {
            side.eval(DVec2::new(y[0], y[1])).distance(curve.eval(t)) <= MARCH_SHARE * cx.tol.linear
        },
        cx.opts.max_cells,
    )?;
    let (k, values) = spline(&knots);
    let points = values.iter().map(|v| DVec2::new(v[0], v[1])).collect();
    Ok((Curve2::Nurbs(NurbsCurve2::new(3, k, points, None)?), range))
}
