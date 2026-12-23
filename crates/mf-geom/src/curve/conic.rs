//! Shared core of circles and ellipses: `centre + ax cos t + ay sin t`, where
//! `ax` and `ay` are orthogonal semi-axis vectors.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use mf_math::angle::normalize_positive;
use mf_math::{Interval, Tol};

use super::{Nurbs, check_range};
use crate::error::GeomError;
use crate::limits::MAX_GRID;
use crate::nurbs::arc::unit_arc;
use crate::point::{Point, angle_between, segment_distance};
use crate::project::{CurveProjection, ellipse_foot};
use crate::sample::refine;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Conic<P> {
    pub center: P,
    pub ax: P,
    pub ay: P,
}

impl<P: Point> Conic<P> {
    pub fn derivs(&self, t: f64) -> [P; 4] {
        let (s, c) = t.sin_cos();
        let r = self.ax * c + self.ay * s;
        let d = self.ay * c - self.ax * s;
        [self.center + r, d, -r, -d]
    }

    pub fn eval(&self, t: f64) -> P {
        let (s, c) = t.sin_cos();
        self.center + self.ax * c + self.ay * s
    }

    /// Angular parameters at most a quarter turn apart.
    pub fn breaks(&self, range: Interval) -> Vec<f64> {
        let span = range.hi - range.lo;
        let n = (span / FRAC_PI_2).ceil().clamp(1.0, MAX_GRID as f64) as usize;
        (0..=n)
            .map(|i| {
                if i == n {
                    range.hi
                } else {
                    range.lo + span * i as f64 / n as f64
                }
            })
            .collect()
    }

    pub fn closest(&self, p: P) -> CurveProjection<P> {
        let (a, b) = (self.ax.length(), self.ay.length());
        let q = p - self.center;
        let y0 = q.dot(self.ax) / a;
        let y1 = q.dot(self.ay) / b;
        let t = normalize_positive(ellipse_foot(a, b, y0, y1));
        CurveProjection::new(t, self.eval(t), p)
    }

    /// Extremes of each coordinate inside the range, plus the ends.
    pub fn bounds(&self, range: Interval) -> Result<P::Bounds, GeomError> {
        check_range(range)?;
        Ok(P::bounds(self.extreme_points(range)))
    }

    pub fn extreme_points(&self, range: Interval) -> Vec<P> {
        let hi = range.hi.min(range.lo + TAU);
        let mut pts = vec![self.eval(range.lo), self.eval(hi)];
        let (a, b) = (self.ax.coords(), self.ay.coords());
        for i in 0..P::DIM {
            let t = b[i].atan2(a[i]);
            let mut x = t + ((range.lo - t) / PI).ceil() * PI;
            // At most two extremes per turn.
            for _ in 0..2 {
                if x <= hi {
                    pts.push(self.eval(x));
                }
                x += PI;
            }
        }
        pts
    }

    pub fn to_nurbs(self, range: Interval) -> Result<Nurbs<P>, GeomError> {
        let (knots, arc) = unit_arc(range.lo, range.hi)?;
        let points = arc
            .iter()
            .map(|&(c, s, _)| self.center + self.ax * c + self.ay * s)
            .collect();
        let weights = arc.iter().map(|&(_, _, w)| w).collect();
        Nurbs::new(2, knots, points, Some(weights))
    }

    /// Exact deviation: the farthest point from a chord of an ellipse arc is at
    /// the middle parameter, and the tangent turns monotonically.
    pub fn sample(&self, range: Interval, chord: f64, angle: f64, max_points: usize) -> Vec<f64> {
        if check_range(range).is_err() {
            return Vec::new();
        }
        let ends: Vec<(f64, f64)> = self
            .breaks(range)
            .windows(2)
            .map(|w| (w[0], w[1]))
            .collect();
        refine(
            ends,
            range,
            (chord, angle, max_points),
            |&(a, b)| (a, b),
            |&(a, b)| {
                let (pa, pb) = (self.eval(a), self.eval(b));
                let deviation = segment_distance(self.eval(0.5 * a + 0.5 * b), pa, pb);
                let turn = angle_between(self.derivs(a)[1], self.derivs(b)[1]);
                (deviation, turn, (pb - pa).length())
            },
            |(a, b)| {
                let m = 0.5 * a + 0.5 * b;
                ((a, m), (m, b))
            },
        )
    }
}

/// Principal axes of the ellipse `u cos t + v sin t` given by conjugate
/// semi-diameters: returns `(t0, major, minor)` with
/// `u cos t + v sin t = major cos(t - t0) + minor sin(t - t0)`.
pub(crate) fn principal_axes<P: Point>(u: P, v: P, tol: &Tol) -> (f64, P, P) {
    let (lu, lv) = (u.length(), v.length());
    let square = u.dot(v).abs() <= tol.angular * lu * lv;
    let t0 = if square && (lu >= lv || (lu - lv).abs() <= tol.linear) {
        0.0
    } else if square {
        FRAC_PI_2
    } else {
        0.5 * (2.0 * u.dot(v)).atan2(u.dot(u) - v.dot(v))
    };
    if t0 == 0.0 {
        return (0.0, u, v);
    }
    let (s, c) = t0.sin_cos();
    (t0, u * c + v * s, v * c - u * s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mf_math::DVec2;

    #[test]
    fn principal_axes_reproduce_the_ellipse() {
        let (u, v) = (DVec2::new(2.0, 1.0), DVec2::new(1.5, 2.0));
        let (t0, major, minor) = principal_axes(u, v, &Tol::default());
        assert!(major.dot(minor).abs() < 1e-12 && major.length() >= minor.length());
        for i in 0..8 {
            let t = f64::from(i);
            let a = u * t.cos() + v * t.sin();
            let b = major * (t - t0).cos() + minor * (t - t0).sin();
            assert!(a.distance(b) < 1e-13);
        }
    }

    #[test]
    fn square_axes_swap_when_the_second_is_longer() {
        let (t0, major, minor) = principal_axes(DVec2::X, DVec2::Y * 3.0, &Tol::default());
        assert_eq!(t0, FRAC_PI_2);
        assert!(major.distance(DVec2::Y * 3.0) < 1e-15 && minor.distance(-DVec2::X) < 1e-15);
    }
}
