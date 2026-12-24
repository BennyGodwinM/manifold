//! One operand: a surface and the parameter rectangle it is cut to.

use std::f64::consts::TAU;

use mf_math::{Aabb3, DVec2, DVec3, Interval, Tol};

use super::super::implicit::{Field, field};
use crate::error::GeomError;
use crate::surface::{ParamSurface, Surface};

/// Slack of a parameter that is a length, as a share of the linear tolerance.
const LENGTH_SLACK: f64 = 0.01;
/// Margin round the other surface's box, absolute and as a share of its
/// diagonal; only limits an unbounded search.
const BOX_MARGIN: (f64, f64) = (0.1, 0.01);

/// Rounding slack on angular and knot parameters.
const PARAM_SLACK: f64 = 1e-9;

#[derive(Clone)]
pub(crate) struct Side {
    pub surface: Surface,
    pub u: Interval,
    pub v: Interval,
    /// Model tolerance, used for slack in parameters measured in millimetres.
    pub tol: Tol,
}

impl Side {
    pub fn new(
        surface: &Surface,
        (u, v): (Interval, Interval),
        tol: &Tol,
    ) -> Result<Self, GeomError> {
        if !(u.lo <= u.hi && v.lo <= v.hi) {
            return Err(GeomError::EmptyRange);
        }
        let (du, dv) = surface.domain();
        let cut = |r: Interval, d: Interval, period: Option<f64>| match period {
            Some(p) => {
                if !(r.hi - r.lo).is_finite() {
                    return Ok(d);
                }
                Ok(Interval {
                    lo: r.lo,
                    hi: r.hi.min(r.lo + p),
                })
            }
            None => {
                let c = r.intersect(&d);
                if c.lo <= c.hi {
                    Ok(c)
                } else {
                    Err(GeomError::EmptyRange)
                }
            }
        };
        Ok(Side {
            surface: surface.clone(),
            u: cut(u, du, surface.period_u())?,
            v: cut(v, dv, surface.period_v())?,
            tol: *tol,
        })
    }

    pub fn is_nurbs(&self) -> bool {
        matches!(self.surface, Surface::Nurbs(_))
    }

    /// How complex the surface is; the more complex one is searched first.
    pub fn rank(&self) -> u8 {
        match self.surface {
            Surface::Plane(_) => 0,
            Surface::Sphere(_) => 1,
            Surface::Cylinder(_) => 2,
            Surface::Cone(_) => 3,
            Surface::Torus(_) => 4,
            Surface::Nurbs(_) => 5,
        }
    }

    pub fn periods(&self) -> [Option<f64>; 2] {
        [self.surface.period_u(), self.surface.period_v()]
    }

    pub fn range(&self, i: usize) -> Interval {
        if i == 0 { self.u } else { self.v }
    }

    /// Slack within which parameter `i` counts as on a bound.
    pub fn slack(&self, i: usize) -> f64 {
        let length = matches!(
            (&self.surface, i),
            (Surface::Plane(_), _) | (Surface::Cylinder(_), 1) | (Surface::Cone(_), 1)
        );
        if length {
            self.tol.linear * LENGTH_SLACK
        } else {
            PARAM_SLACK
        }
    }

    /// The representative of `uv` closest to `near` in periodic directions.
    pub fn unwrap(&self, uv: DVec2, near: DVec2) -> DVec2 {
        let mut out = uv;
        for (i, period) in self.periods().into_iter().enumerate() {
            if let Some(p) = period {
                out[i] += ((near[i] - out[i]) / p).round() * p;
            }
        }
        out
    }

    /// Shift by whole periods that brings `uv` into the rectangle, or `None`
    /// if it lies outside.
    pub fn shift_into(&self, uv: DVec2) -> Option<DVec2> {
        let mut shift = DVec2::ZERO;
        for (i, period) in self.periods().into_iter().enumerate() {
            let r = self.range(i);
            let s = self.slack(i);
            let mut x = uv[i];
            if let Some(p) = period {
                let k = ((r.lo - s - x) / p).ceil();
                x += k * p;
                shift[i] = k * p;
            }
            if !(x >= r.lo - s && x <= r.hi + s) {
                return None;
            }
        }
        Some(shift)
    }

    /// `uv` wrapped and clamped into the rectangle, if it lies in it.
    pub fn place(&self, uv: DVec2) -> Option<DVec2> {
        let s = uv + self.shift_into(uv)?;
        Some(DVec2::new(self.u.clamp(s.x), self.v.clamp(s.y)))
    }

    /// Parameters of the point of the surface closest to `p`.
    pub fn params(&self, p: DVec3) -> DVec2 {
        let r = self.surface.closest_point(p, &self.tol);
        DVec2::new(r.u, r.v)
    }

    pub fn eval(&self, uv: DVec2) -> DVec3 {
        self.surface.eval(uv.x, uv.y)
    }

    /// Point and partials, continued linearly beyond a NURBS domain.
    pub fn extended(&self, uv: DVec2) -> (DVec3, DVec3, DVec3) {
        if let Surface::Nurbs(s) = &self.surface {
            let (du, dv) = s.domain();
            let c = DVec2::new(du.clamp(uv.x), dv.clamp(uv.y));
            let d = s.derivs(c.x, c.y);
            let off = uv - c;
            (d.p + d.du * off.x + d.dv * off.y, d.du, d.dv)
        } else {
            let d = self.surface.derivs(uv.x, uv.y);
            (d.p, d.du, d.dv)
        }
    }

    pub fn normal(&self, uv: DVec2) -> DVec3 {
        if let Surface::Nurbs(s) = &self.surface {
            let (du, dv) = s.domain();
            s.normal(du.clamp(uv.x), dv.clamp(uv.y))
        } else {
            self.surface.normal(uv.x, uv.y)
        }
    }

    pub fn field(&self, p: DVec3) -> Option<Field> {
        field(&self.surface, p)
    }

    /// Points where the parametrisation collapses: sphere poles, cone apex.
    pub fn singular_points(&self) -> Vec<DVec3> {
        match &self.surface {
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

    pub fn finite(&self) -> bool {
        [self.u, self.v]
            .iter()
            .all(|r| r.lo.is_finite() && r.hi.is_finite())
    }

    /// Bounding box of the patch, if its rectangle is finite.
    pub fn bounds(&self) -> Option<Aabb3> {
        if !self.finite() {
            return None;
        }
        self.surface.bounding_box(self.u, self.v).ok()
    }

    /// Cuts an unbounded rectangle down to the part that can reach `other`.
    /// Cuts the rectangle to the part that can reach `other`; `false` if none
    /// of it can.
    pub fn limit_to(&mut self, other: Aabb3) -> bool {
        let margin = BOX_MARGIN.0 + BOX_MARGIN.1 * other.diagonal().length();
        let mut some = true;
        let b = other.inflate(margin);
        let corners = b.corners();
        let along = |origin: DVec3, axis: DVec3| {
            corners
                .iter()
                .map(|&c| (c - origin).dot(axis))
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
                    (lo.min(x), hi.max(x))
                })
        };
        let mut cut = |r: Interval, (lo, hi): (f64, f64)| {
            let out = Interval {
                lo: r.lo.max(lo),
                hi: r.hi.min(hi),
            };
            if out.lo < out.hi {
                out
            } else {
                some = false;
                r
            }
        };
        match &self.surface {
            Surface::Plane(s) => {
                let f = s.frame();
                self.u = cut(self.u, along(f.origin, f.x));
                self.v = cut(self.v, along(f.origin, f.y));
            }
            Surface::Cylinder(s) => {
                let f = s.frame();
                self.v = cut(self.v, along(f.origin, f.z));
            }
            Surface::Cone(s) => {
                let f = s.frame();
                self.v = cut(self.v, along(f.origin, f.z));
            }
            _ => {}
        }
        some
    }
}

/// Makes both rectangles finite and narrows them to where the surfaces can
/// meet. `Ok(false)` if they cannot.
pub(crate) fn make_finite(a: &mut Side, b: &mut Side) -> Result<bool, GeomError> {
    for _ in 0..2 {
        if let Some(x) = a.bounds()
            && !b.limit_to(x)
        {
            return Ok(false);
        }
        if let Some(x) = b.bounds()
            && !a.limit_to(x)
        {
            return Ok(false);
        }
    }
    if !(a.finite() && b.finite()) {
        // Two crossing cylinders meet in a bounded set.
        if let (Surface::Cylinder(p), Surface::Cylinder(q)) = (&a.surface, &b.surface) {
            let (f, g) = (p.frame(), q.frame());
            let cross = f.z.cross(g.z);
            let sin = cross.length();
            if sin > PARAM_SLACK {
                let w = g.origin - f.origin;
                let reach = (p.radius() + q.radius() + w.dot(cross / sin).abs()) / sin + 1.0;
                let t = w.cross(g.z).dot(cross) / (sin * sin);
                let s = w.cross(f.z).dot(cross) / (sin * sin);
                let cut = |r: Interval, mid: f64| {
                    let lo = r.lo.max(mid - reach).min(r.hi);
                    Interval {
                        lo,
                        hi: r.hi.min(mid + reach).max(lo),
                    }
                };
                a.v = cut(a.v, t);
                b.v = cut(b.v, s);
            }
        }
    }
    if a.finite() && b.finite() {
        Ok(true)
    } else {
        Err(GeomError::UnboundedRange)
    }
}

/// Whether an angle range covers a whole turn.
pub(crate) fn full_period(r: Interval) -> bool {
    r.length() >= TAU - PARAM_SLACK
}

/// Some unit direction at right angles to `v`.
pub(crate) fn perpendicular(v: DVec3) -> DVec3 {
    mf_math::angle::any_perpendicular(v).unwrap_or(DVec3::X)
}
