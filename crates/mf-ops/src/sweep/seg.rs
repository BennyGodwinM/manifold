//! Oriented profile pieces: the form both sweeps work on.

use mf_geom::{Curve2, ParamCurve};
use mf_math::{DAffine2, DVec2, Interval, Tol};

use super::profile::ProfileCurve;
use crate::error::OpsError;
use crate::primitives::{bad, geom, span};

/// A curve traversed with increasing parameter. Ellipses are converted to
/// NURBS, so the curve is a line, a circle or a NURBS.
#[derive(Debug, Clone)]
pub(super) struct Seg {
    pub curve: Curve2,
    pub range: Interval,
    pub element: u64,
}

impl Seg {
    pub fn start(&self) -> DVec2 {
        self.curve.eval(self.range.lo)
    }

    pub fn end(&self) -> DVec2 {
        self.curve.eval(self.range.hi)
    }

    pub fn middle(&self) -> DVec2 {
        self.curve.eval(self.range.mid())
    }

    pub fn is_line(&self) -> bool {
        matches!(self.curve, Curve2::Line(_))
    }

    /// Unit tangent in the traversal direction.
    pub fn tangent_at(&self, t: f64) -> DVec2 {
        self.curve.tangent(t)
    }

    pub fn new(op: &'static str, c: &ProfileCurve, tol: &Tol) -> Result<Self, OpsError> {
        let r = c.range;
        if !(r.lo.is_finite() && r.hi.is_finite() && r.lo < r.hi) {
            return Err(bad(op, format!("curve {} has an empty range", c.element)));
        }
        let mut curve = c.curve.clone();
        let mut range = r;
        if let Some(p) = curve.period() {
            if range.length() > p + tol.angular {
                return Err(bad(
                    op,
                    format!("curve {} is longer than one turn", c.element),
                ));
            }
            if (range.length() - p).abs() <= tol.angular {
                range.hi = range.lo + p;
            }
        }
        if let Curve2::Nurbs(n) = &curve {
            let d = n.domain();
            if range.lo < d.lo || range.hi > d.hi {
                return Err(bad(
                    op,
                    format!("curve {} range leaves its domain", c.element),
                ));
            }
            curve = Curve2::Nurbs(geom(op, n.sub_curve(range))?);
        }
        let length = geom(op, curve.length(range, tol))?;
        if !(length.is_finite() && length > tol.linear) {
            return Err(bad(op, format!("curve {} has no length", c.element)));
        }
        if c.reversed {
            range = span(
                curve.reversed_param(range.hi),
                curve.reversed_param(range.lo),
            );
            curve = curve.reversed();
        }
        let mut seg = Seg {
            curve,
            range,
            element: c.element,
        };
        if matches!(seg.curve, Curve2::Ellipse(_)) {
            seg.make_nurbs(op)?;
        }
        if !(seg.start().is_finite() && seg.end().is_finite()) {
            return Err(bad(op, format!("curve {} is not finite", c.element)));
        }
        Ok(seg)
    }

    pub fn make_nurbs(&mut self, op: &'static str) -> Result<(), OpsError> {
        let n = geom(op, self.curve.to_nurbs(self.range))?;
        self.range = n.domain();
        self.curve = Curve2::Nurbs(n);
        Ok(())
    }

    /// The same piece traversed the other way.
    pub fn reversed(&self) -> Seg {
        Seg {
            curve: self.curve.reversed(),
            range: span(
                self.curve.reversed_param(self.range.hi),
                self.curve.reversed_param(self.range.lo),
            ),
            element: self.element,
        }
    }

    /// Image under an isometry of the plane.
    pub fn transformed(&self, op: &'static str, m: &DAffine2, tol: &Tol) -> Result<Seg, OpsError> {
        let curve = geom(op, self.curve.transformed(m, tol))?;
        let lo = self.curve.transformed_param(self.range.lo, m, tol);
        let hi = self.curve.transformed_param(self.range.hi, m, tol);
        Ok(Seg {
            curve,
            range: span(lo, hi),
            element: self.element,
        })
    }

    /// Sense of a circular arc: `1` counter-clockwise, `-1` clockwise.
    pub fn turn(&self) -> f64 {
        match &self.curve {
            Curve2::Circle(c) if c.clockwise() => -1.0,
            _ => 1.0,
        }
    }
}

/// A closed chain with its junction points: `points[i]` starts `segs[i]`.
#[derive(Debug, Clone)]
pub(super) struct Ring {
    pub segs: Vec<Seg>,
    pub points: Vec<DVec2>,
}

impl Ring {
    /// Junctions come from curved pieces where possible, so that lines (built
    /// through the junctions) meet arcs exactly.
    pub fn new(segs: Vec<Seg>) -> Ring {
        let n = segs.len();
        let points = (0..n)
            .map(|i| {
                let prev = &segs[(i + n - 1) % n];
                if segs[i].is_line() && !prev.is_line() {
                    prev.end()
                } else {
                    segs[i].start()
                }
            })
            .collect();
        Ring { segs, points }
    }

    pub fn reversed(self) -> Ring {
        Ring::new(self.segs.iter().rev().map(Seg::reversed).collect())
    }
}
