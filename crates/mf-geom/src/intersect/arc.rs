//! A curve restricted to a range, as the intersection routines see it.

use mf_math::{DVec3, Interval, Tol};

use super::solve::{Eval, minimise};
use crate::curve::conic::Conic;
use crate::curve::{Curve2, Curve3, Nurbs, ParamCurve, check_range};
use crate::error::GeomError;
use crate::limits::SolveOptions;
use crate::point::Point;

/// Largest parameter slack as a share of the range, so that a slow curve
/// (near a singular point) cannot widen it to the whole arc.
const SLACK_CAP: f64 = 1e-3;

pub(crate) enum Shape<P: Point> {
    Line { origin: P, dir: P },
    Conic(Conic<P>),
    Nurbs(Nurbs<P>),
}

pub(crate) trait Source: ParamCurve {
    fn shape(&self) -> Shape<Self::Pt>;
}

macro_rules! source {
    ($kind:ident) => {
        impl Source for $kind {
            fn shape(&self) -> Shape<Self::Pt> {
                match self {
                    $kind::Line(l) => Shape::Line {
                        origin: l.origin(),
                        dir: l.direction(),
                    },
                    $kind::Circle(c) => Shape::Conic(c.conic()),
                    $kind::Ellipse(c) => Shape::Conic(c.conic()),
                    $kind::Nurbs(n) => Shape::Nurbs(n.clone()),
                }
            }
        }
    };
}
source!(Curve2);
source!(Curve3);

/// Point of either dimension as a 3-vector (`z = 0` in 2-D).
pub(crate) fn v3<P: Point>(p: P) -> DVec3 {
    DVec3::from_array(p.coords())
}

/// A curve over a finite range. NURBS are cut to the range.
pub(crate) struct Arc<P: Point> {
    pub shape: Shape<P>,
    pub range: Interval,
    pub period: Option<f64>,
    /// Parameter length after which the curve meets itself.
    pub wrap: Option<f64>,
    /// Interior points where the curve changes its polynomial piece.
    pub knots: Vec<f64>,
}

impl<P: Point> Arc<P> {
    pub fn new<C: Source<Pt = P>>(
        curve: &C,
        range: Interval,
        tol: &Tol,
    ) -> Result<Self, GeomError> {
        check_range(range)?;
        let period = curve.period();
        let mut range = match period {
            Some(p) => Interval {
                lo: range.lo,
                hi: range.hi.min(range.lo + p),
            },
            None => range,
        };
        let mut shape = curve.shape();
        let mut knots = Vec::new();
        let mut wrap = period;
        if let Shape::Nurbs(n) = &shape {
            range = range.intersect(&n.domain());
            if range.lo >= range.hi {
                return Err(GeomError::EmptyRange);
            }
            let d = n.domain();
            if n.is_closed(tol) && range == d {
                wrap = Some(d.hi - d.lo);
            }
            if range != d {
                shape = Shape::Nurbs(n.sub_curve(range)?);
            }
        }
        if let Shape::Nurbs(n) = &shape {
            knots = n.breaks(range);
            knots.retain(|&k| k > range.lo && k < range.hi);
        }
        if range.lo >= range.hi {
            return Err(GeomError::EmptyRange);
        }
        Ok(Arc {
            shape,
            range,
            period,
            wrap,
            knots,
        })
    }

    pub fn derivs(&self, t: f64) -> [P; 4] {
        match &self.shape {
            Shape::Line { origin, dir } => [*origin + *dir * t, *dir, P::ZERO, P::ZERO],
            Shape::Conic(c) => c.derivs(t),
            Shape::Nurbs(n) => n.derivs(t),
        }
    }

    pub fn eval(&self, t: f64) -> P {
        self.derivs(t)[0]
    }

    /// Parameter step that moves about `tol.linear`, never more than a
    /// thousandth of the range.
    pub fn slack(&self, t: f64, tol: &Tol) -> f64 {
        let speed = self.derivs(t)[1].length();
        let cap = SLACK_CAP * (self.range.hi - self.range.lo);
        if speed > 0.0 {
            (tol.linear / speed).min(cap)
        } else {
            cap
        }
    }

    /// `t` brought into the range, or `None` if it is further out than the
    /// tolerance. Values within tolerance of an end become that end.
    pub fn normalise(&self, t: f64, tol: &Tol) -> Option<f64> {
        let r = self.range;
        let mut t = t;
        if let Some(p) = self.period {
            t = r.lo + (t - r.lo).rem_euclid(p);
            if t > r.hi && t - r.hi > r.lo + p - t {
                t -= p;
            }
        }
        let slack = self.slack(r.clamp(t), tol);
        if t < r.lo - slack || t > r.hi + slack {
            return None;
        }
        if (t - r.lo).abs() <= slack {
            Some(r.lo)
        } else if (t - r.hi).abs() <= slack {
            Some(r.hi)
        } else {
            Some(t)
        }
    }

    /// Shortest signed parameter step from `a` to `b`.
    pub fn step(&self, a: f64, b: f64) -> f64 {
        let d = b - a;
        match self.wrap {
            Some(p) => d - p * (d / p).round(),
            None => d,
        }
    }

    /// `t` moved by whole turns into the range of a curve that wraps.
    pub fn wrapped(&self, t: f64) -> f64 {
        match (self.period, self.wrap) {
            (None, Some(p)) => self.range.lo + (t - self.range.lo).rem_euclid(p),
            _ => t,
        }
    }

    /// Limits for a local solve around the cell `[lo, hi]`.
    pub fn window(&self, lo: f64, hi: f64) -> (f64, f64) {
        let w = hi - lo;
        let full = self
            .period
            .is_some_and(|p| self.range.hi - self.range.lo >= p);
        if full {
            (lo - w, hi + w)
        } else {
            ((lo - w).max(self.range.lo), (hi + w).min(self.range.hi))
        }
    }

    /// Closest parameter of the range to `p` and its distance.
    pub fn project(&self, p: P, opts: &SolveOptions) -> (f64, f64) {
        let t = match &self.shape {
            Shape::Line { origin, dir } => self.range.clamp((p - *origin).dot(*dir)),
            Shape::Conic(c) => {
                let t = c.closest(p).t;
                let turn = std::f64::consts::TAU;
                let inside = self.range.lo + (t - self.range.lo).rem_euclid(turn);
                if inside <= self.range.hi {
                    inside
                } else {
                    let d = |t: f64| (c.eval(t) - p).length();
                    if d(self.range.lo) <= d(self.range.hi) {
                        self.range.lo
                    } else {
                        self.range.hi
                    }
                }
            }
            Shape::Nurbs(n) => n.closest_point_with(p, opts).t,
        };
        (t, (self.eval(t) - p).length())
    }

    /// Local closest point to `p` within `[lo, hi]`, starting at `seed`.
    pub fn local(&self, p: P, lo: f64, hi: f64, seed: f64, tol: &Tol) -> (f64, f64) {
        let p3 = v3(p);
        let f = |x: [f64; 3]| {
            let d = self.derivs(x[0]);
            let mut e = Eval::new(v3(d[0]) - p3);
            e.j[0] = v3(d[1]);
            e.k[0][0] = v3(d[2]);
            e
        };
        let s = minimise(
            1,
            f,
            [seed, 0.0, 0.0],
            [lo, 0.0, 0.0],
            [hi, 0.0, 0.0],
            tol,
            40,
        );
        (s.x[0], s.gap)
    }
}

/// Unsigned angle between two directions, folded to at most a right angle.
pub(crate) fn line_angle<P: Point>(a: P, b: P) -> f64 {
    a.turn(b).abs().atan2(a.dot(b).abs())
}
