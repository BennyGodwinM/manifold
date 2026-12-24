//! NURBS surfaces.

use mf_math::{Aabb3, DVec3, Interval, Tol};
use serde::{Deserialize, Serialize};

use super::{ParamSurface, SurfaceDerivs};
use crate::curve::nurbs::check_net;
use crate::curve::{Curve3, NurbsCurve3, ParamCurve, check_range};
use crate::error::GeomError;
use crate::limits::{MAX_DEGREE, MAX_GRID, SolveOptions};
use crate::nurbs::basis::{basis_derivs, find_span};
use crate::nurbs::knots;
use crate::nurbs::ops::{Hom, Spline};
use crate::project::SurfaceProjection;
use crate::reasons::Reason;

/// Tensor-product NURBS surface with clamped knot vectors. The control net is
/// stored with `u` outer: point `(i, j)` is at index `i * count_v + j`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Data", into = "Data")]
pub struct NurbsSurface {
    degree_u: usize,
    degree_v: usize,
    knots_u: Vec<f64>,
    knots_v: Vec<f64>,
    points: Vec<DVec3>,
    weights: Option<Vec<f64>>,
}

#[derive(Serialize, Deserialize)]
struct Data {
    degree_u: usize,
    degree_v: usize,
    knots_u: Vec<f64>,
    knots_v: Vec<f64>,
    points: Vec<DVec3>,
    weights: Option<Vec<f64>>,
}

impl From<NurbsSurface> for Data {
    fn from(s: NurbsSurface) -> Self {
        Data {
            degree_u: s.degree_u,
            degree_v: s.degree_v,
            knots_u: s.knots_u,
            knots_v: s.knots_v,
            points: s.points,
            weights: s.weights,
        }
    }
}

impl TryFrom<Data> for NurbsSurface {
    type Error = GeomError;
    fn try_from(d: Data) -> Result<Self, GeomError> {
        NurbsSurface::new(
            (d.degree_u, d.degree_v),
            d.knots_u,
            d.knots_v,
            d.points,
            d.weights,
        )
    }
}

/// Parameter direction of a surface edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// First parameter.
    U,
    /// Second parameter.
    V,
}

impl NurbsSurface {
    /// Validated constructor; `degrees` is `(u, v)` and the net has `u` outer.
    pub fn new(
        degrees: (usize, usize),
        knots_u: Vec<f64>,
        knots_v: Vec<f64>,
        points: Vec<DVec3>,
        weights: Option<Vec<f64>>,
    ) -> Result<Self, GeomError> {
        let count = |k: &[f64], p: usize| k.len().saturating_sub(p.min(MAX_DEGREE) + 1);
        let (nu, nv) = (count(&knots_u, degrees.0), count(&knots_v, degrees.1));
        knots::validate(degrees.0, nu, &knots_u)?;
        knots::validate(degrees.1, nv, &knots_v)?;
        if nu.checked_mul(nv) != Some(points.len()) {
            return Err(GeomError::InvalidNurbs(Reason::ControlNetSize));
        }
        check_net(&points, weights.as_deref())?;
        Ok(NurbsSurface {
            degree_u: degrees.0,
            degree_v: degrees.1,
            knots_u,
            knots_v,
            points,
            weights,
        })
    }

    /// Degrees `(u, v)`.
    pub fn degrees(&self) -> (usize, usize) {
        (self.degree_u, self.degree_v)
    }

    /// Knot vector in `u`.
    pub fn knots_u(&self) -> &[f64] {
        &self.knots_u
    }

    /// Knot vector in `v`.
    pub fn knots_v(&self) -> &[f64] {
        &self.knots_v
    }

    /// Control net size `(u, v)`.
    pub fn counts(&self) -> (usize, usize) {
        (
            self.knots_u.len() - self.degree_u - 1,
            self.knots_v.len() - self.degree_v - 1,
        )
    }

    /// Control points, `u` outer.
    pub fn points(&self) -> &[DVec3] {
        &self.points
    }

    /// Weights in the order of [`NurbsSurface::points`].
    pub fn weights(&self) -> Option<&[f64]> {
        self.weights.as_deref()
    }

    fn hom(&self, i: usize, j: usize) -> Hom<DVec3> {
        let k = i * self.counts().1 + j;
        Hom::new(self.points[k], self.weights.as_ref().map_or(1.0, |w| w[k]))
    }

    /// Lanes running along direction `d`.
    fn spline(&self, d: Direction) -> Spline<DVec3> {
        let (nu, nv) = self.counts();
        match d {
            Direction::U => Spline {
                degree: self.degree_u,
                knots: self.knots_u.clone(),
                lanes: (0..nv)
                    .map(|j| (0..nu).map(|i| self.hom(i, j)).collect())
                    .collect(),
            },
            Direction::V => Spline {
                degree: self.degree_v,
                knots: self.knots_v.clone(),
                lanes: (0..nu)
                    .map(|i| (0..nv).map(|j| self.hom(i, j)).collect())
                    .collect(),
            },
        }
    }

    fn with_spline(&self, d: Direction, s: Spline<DVec3>) -> Self {
        let along = s.lanes[0].len();
        let across = s.lanes.len();
        let (nu, nv) = match d {
            Direction::U => (along, across),
            Direction::V => (across, along),
        };
        let mut points = Vec::with_capacity(nu * nv);
        let mut weights = Vec::with_capacity(nu * nv);
        for i in 0..nu {
            for j in 0..nv {
                let h = match d {
                    Direction::U => s.lanes[j][i],
                    Direction::V => s.lanes[i][j],
                };
                points.push(h.point());
                weights.push(h.w);
            }
        }
        let mut out = self.clone();
        out.points = points;
        out.weights = self.weights.is_some().then_some(weights);
        match d {
            Direction::U => {
                out.degree_u = s.degree;
                out.knots_u = s.knots;
            }
            Direction::V => {
                out.degree_v = s.degree;
                out.knots_v = s.knots;
            }
        }
        out
    }

    fn direction_domain(&self, d: Direction) -> Interval {
        let (u, v) = self.domain();
        match d {
            Direction::U => u,
            Direction::V => v,
        }
    }

    fn interior_param(&self, d: Direction, x: f64) -> Result<(), GeomError> {
        let r = self.direction_domain(d);
        if x > r.lo && x < r.hi {
            Ok(())
        } else {
            Err(GeomError::ParamOutOfRange(x))
        }
    }

    /// Inserts every knot of `new` in direction `d`; the shape is unchanged.
    pub fn refine_knots(&self, d: Direction, new: &[f64]) -> Result<Self, GeomError> {
        let mut s = self.spline(d);
        for &x in new {
            self.interior_param(d, x)?;
            s.insert(x);
        }
        Ok(self.with_spline(d, s))
    }

    /// Splits at an interior parameter of direction `d`.
    pub fn split_at(&self, d: Direction, x: f64) -> Result<(Self, Self), GeomError> {
        self.interior_param(d, x)?;
        let (a, b) = self.spline(d).split(x);
        Ok((self.with_spline(d, a), self.with_spline(d, b)))
    }

    /// Raises the degree of direction `d` by `by`; the shape is unchanged.
    pub fn elevate_degree(&self, d: Direction, by: usize) -> Result<Self, GeomError> {
        let s = self.spline(d);
        if s.degree + by.min(MAX_DEGREE + 1) > MAX_DEGREE {
            return Err(GeomError::InvalidNurbs(Reason::DegreeAboveMaximum {
                maximum: MAX_DEGREE,
            }));
        }
        Ok(self.with_spline(d, s.elevate(by)))
    }

    /// Bezier patches, ordered with `u` outer.
    pub fn bezier_patches(&self) -> Vec<Self> {
        self.spline(Direction::U)
            .bezier()
            .into_iter()
            .flat_map(|u| {
                let strip = self.with_spline(Direction::U, u);
                strip
                    .spline(Direction::V)
                    .bezier()
                    .into_iter()
                    .map(move |v| strip.with_spline(Direction::V, v))
            })
            .collect()
    }

    /// The patch over the given ranges (intersected with the domain).
    pub fn sub_patch(&self, u_range: Interval, v_range: Interval) -> Result<Self, GeomError> {
        let mut out = self.clone();
        for (d, range) in [(Direction::U, u_range), (Direction::V, v_range)] {
            check_range(range)?;
            let r = range.intersect(&out.direction_domain(d));
            if r.lo >= r.hi {
                return Err(GeomError::EmptyRange);
            }
            let s = out.spline(d).sub(r.lo, r.hi);
            out = out.with_spline(d, s);
        }
        Ok(out)
    }

    /// Same surface with `u` running the other way over the same domain.
    pub fn reversed_u(&self) -> Self {
        let mut s = self.spline(Direction::U);
        s.reverse();
        self.with_spline(Direction::U, s)
    }

    /// Image under an affine point map (exact).
    pub(crate) fn mapped(&self, f: impl Fn(DVec3) -> DVec3) -> Result<Self, GeomError> {
        NurbsSurface::new(
            self.degrees(),
            self.knots_u.clone(),
            self.knots_v.clone(),
            self.points.iter().map(|&p| f(p)).collect(),
            self.weights.clone(),
        )
    }

    /// Exact curve at constant parameter `x` of direction `held`.
    fn iso(&self, held: Direction, x: f64) -> Result<NurbsCurve3, GeomError> {
        let s = self.spline(held);
        let x = self.direction_domain(held).clamp(x);
        let p = s.degree;
        let span = find_span(&s.knots, p, s.count(), x);
        let basis = basis_derivs(&s.knots, p, span, x)[0];
        let combined: Vec<Hom<DVec3>> = s
            .lanes
            .iter()
            .map(|lane| {
                let mut h = Hom::zero();
                for j in 0..=p {
                    h.add_scaled(lane[span - p + j], basis[j]);
                }
                h
            })
            .collect();
        let (degree, knot_vector) = match held {
            Direction::U => (self.degree_v, self.knots_v.clone()),
            Direction::V => (self.degree_u, self.knots_u.clone()),
        };
        NurbsCurve3::new(
            degree,
            knot_vector,
            combined.iter().map(|h| h.point()).collect(),
            self.weights
                .is_some()
                .then(|| combined.iter().map(|h| h.w).collect()),
        )
    }

    /// Knot spans holding `(u, v)`.
    pub(crate) fn spans_of(&self, u: f64, v: f64) -> (usize, usize) {
        let (nu, nv) = self.counts();
        (
            find_span(&self.knots_u, self.degree_u, nu, u),
            find_span(&self.knots_v, self.degree_v, nv, v),
        )
    }

    /// Derivatives using the polynomial piece of the knot spans `(su, sv)`.
    #[allow(clippy::needless_range_loop)] // indices follow the formulas
    pub(crate) fn derivs_in_spans(
        &self,
        u: f64,
        v: f64,
        (su, sv): (usize, usize),
    ) -> SurfaceDerivs {
        let (p, q) = self.degrees();
        let bu = basis_derivs(&self.knots_u, p, su, u);
        let bv = basis_derivs(&self.knots_v, q, sv, v);
        // a[k][l]: homogeneous derivative of order k in u, l in v.
        let mut a = [[Hom::<DVec3>::zero(); 3]; 3];
        for i in 0..=p {
            let mut row = [Hom::<DVec3>::zero(); 3];
            for j in 0..=q {
                let h = self.hom(su - p + i, sv - q + j);
                for (l, r) in row.iter_mut().enumerate() {
                    r.add_scaled(h, bv[l][j]);
                }
            }
            for k in 0..3 {
                for l in 0..3 - k {
                    a[k][l].add_scaled(row[l], bu[k][i]);
                }
            }
        }
        // Quotient rule for partial derivatives.
        let w = a[0][0].w;
        let s = a[0][0].p / w;
        let su1 = (a[1][0].p - s * a[1][0].w) / w;
        let sv1 = (a[0][1].p - s * a[0][1].w) / w;
        SurfaceDerivs {
            p: s,
            du: su1,
            dv: sv1,
            duu: (a[2][0].p - su1 * (2.0 * a[1][0].w) - s * a[2][0].w) / w,
            duv: (a[1][1].p - sv1 * a[1][0].w - su1 * a[0][1].w - s * a[1][1].w) / w,
            dvv: (a[0][2].p - sv1 * (2.0 * a[0][1].w) - s * a[0][2].w) / w,
        }
    }

    /// Closest point with explicit search effort.
    pub fn closest_point_with(&self, p: DVec3, options: &SolveOptions) -> SurfaceProjection {
        crate::project::nurbs_surface(self, p, options)
    }

    fn closed(&self, d: Direction, tol: &Tol) -> bool {
        let r = self.direction_domain(d);
        let (Ok(a), Ok(b)) = (self.iso(d, r.lo), self.iso(d, r.hi)) else {
            return false;
        };
        let range = a.domain();
        let n = 2 * a.points().len();
        (0..=n).all(|i| {
            let t = range.lerp(i as f64 / n as f64);
            a.eval(t).distance(b.eval(t)) <= tol.linear
        })
    }
}

fn breaks(degree: usize, knot_vector: &[f64], range: Interval) -> Vec<f64> {
    let mut out = vec![range.lo];
    out.extend(
        knots::breaks(degree, knot_vector)
            .into_iter()
            .filter(|&k| k > range.lo && k < range.hi),
    );
    out.push(range.hi);
    out
}

impl ParamSurface for NurbsSurface {
    fn domain(&self) -> (Interval, Interval) {
        let (nu, nv) = self.counts();
        (
            Interval {
                lo: self.knots_u[self.degree_u],
                hi: self.knots_u[nu],
            },
            Interval {
                lo: self.knots_v[self.degree_v],
                hi: self.knots_v[nv],
            },
        )
    }

    fn derivs(&self, u: f64, v: f64) -> SurfaceDerivs {
        let (du, dv) = self.domain();
        let (u, v) = (du.clamp(u), dv.clamp(v));
        self.derivs_in_spans(u, v, self.spans_of(u, v))
    }

    fn closest_point(&self, p: DVec3, _tol: &Tol) -> SurfaceProjection {
        self.closest_point_with(p, &SolveOptions::default())
    }

    /// Box of the control hull of the sub-patch.
    fn bounding_box(&self, u_range: Interval, v_range: Interval) -> Result<Aabb3, GeomError> {
        Ok(Aabb3::from_points(self.sub_patch(u_range, v_range)?.points))
    }

    fn to_nurbs(&self, u_range: Interval, v_range: Interval) -> Result<NurbsSurface, GeomError> {
        self.sub_patch(u_range, v_range)
    }

    fn iso_curve_u(&self, v: f64) -> Result<Curve3, GeomError> {
        Ok(Curve3::Nurbs(self.iso(Direction::V, v)?))
    }

    fn iso_curve_v(&self, u: f64) -> Result<Curve3, GeomError> {
        Ok(Curve3::Nurbs(self.iso(Direction::U, u)?))
    }

    fn breaks_u(&self, range: Interval) -> Vec<f64> {
        breaks(self.degree_u, &self.knots_u, range)
    }

    fn breaks_v(&self, range: Interval) -> Vec<f64> {
        breaks(self.degree_v, &self.knots_v, range)
    }

    fn sample_counts(
        &self,
        u_range: Interval,
        v_range: Interval,
        chord_tol: f64,
        angle_tol: f64,
    ) -> (usize, usize) {
        let (du, dv) = self.domain();
        let (u, v) = (u_range.intersect(&du), v_range.intersect(&dv));
        if check_range(u).is_err() || check_range(v).is_err() {
            return (1, 1);
        }
        // Worst iso curve among a few in each direction.
        let count = |held: Direction, across: Interval, along: Interval| {
            (0..=4)
                .filter_map(|i| self.iso(held, across.lerp(f64::from(i) / 4.0)).ok())
                .map(|c| {
                    c.sample(along, 0.5 * chord_tol, angle_tol, MAX_GRID + 1)
                        .len()
                        .saturating_sub(1)
                })
                .max()
                .unwrap_or(1)
                .clamp(1, MAX_GRID)
        };
        (count(Direction::V, v, u), count(Direction::U, u, v))
    }

    fn is_closed_u(&self, tol: &Tol) -> bool {
        self.closed(Direction::U, tol)
    }

    fn is_closed_v(&self, tol: &Tol) -> bool {
        self.closed(Direction::V, tol)
    }
}
