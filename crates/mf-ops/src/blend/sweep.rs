//! How a cross section moves along an edge: straight along it, or round an
//! axis. Gives the blend surface, the trim lines and the section curves.

use mf_geom::{Circle3, Cone, Curve3, Cylinder, Line3, Plane, Surface, Torus};
use mf_math::{DVec2, DVec3, Frame, Interval, Tol};

use super::section::{Cut, Section};

use crate::reason::{Cause, Reason};
use mf_geom::Mm;

/// `t` is the distance along frame `z` (linear) or the angle about it
/// (revolved); the section coordinates are `(x, y)` or `(radius, height)`.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Sweep {
    Linear(Frame),
    Revolved(Frame),
}

impl Sweep {
    pub fn frame(&self) -> Frame {
        match *self {
            Sweep::Linear(f) | Sweep::Revolved(f) => f,
        }
    }

    fn radial(f: &Frame, t: f64) -> DVec3 {
        f.x * t.cos() + f.y * t.sin()
    }

    /// The direction in space of a section vector at `t`.
    pub fn vector(&self, v: DVec2, t: f64) -> DVec3 {
        match self {
            Sweep::Linear(f) => f.x * v.x + f.y * v.y,
            Sweep::Revolved(f) => Self::radial(f, t) * v.x + f.z * v.y,
        }
    }

    pub fn point(&self, q: DVec2, t: f64) -> DVec3 {
        let f = self.frame();
        match self {
            Sweep::Linear(_) => f.origin + self.vector(q, t) + f.z * t,
            Sweep::Revolved(_) => f.origin + self.vector(q, t),
        }
    }

    /// The section part of a direction at `t`.
    pub fn flat(&self, v: DVec3, t: f64) -> DVec2 {
        match self {
            Sweep::Linear(f) => DVec2::new(v.dot(f.x), v.dot(f.y)),
            Sweep::Revolved(f) => DVec2::new(v.dot(Self::radial(f, t)), v.dot(f.z)),
        }
    }

    /// `(t, q)` of a point; a revolved `t` is taken on the turn nearest `near`.
    pub fn coords(&self, p: DVec3, near: f64) -> (f64, DVec2) {
        let f = self.frame();
        let l = p - f.origin;
        match self {
            Sweep::Linear(_) => (l.dot(f.z), DVec2::new(l.dot(f.x), l.dot(f.y))),
            Sweep::Revolved(_) => {
                let (x, y) = (l.dot(f.x), l.dot(f.y));
                let a = y.atan2(x);
                let a = a + ((near - a) / std::f64::consts::TAU).round() * std::f64::consts::TAU;
                (a, DVec2::new(x.hypot(y), l.dot(f.z)))
            }
        }
    }

    /// The trim line through the section point `q`, parametrised by `t`.
    pub fn rail(&self, q: DVec2, tol: &Tol) -> Result<Curve3, Reason> {
        let f = self.frame();
        match self {
            Sweep::Linear(_) => Line3::new(self.point(q, 0.0), f.z)
                .map(Curve3::Line)
                .map_err(|e| Reason::Geometry {
                    cause: Cause::geom(&e),
                }),
            Sweep::Revolved(_) => {
                if q.x <= tol.linear {
                    return Err(Reason::ShrinksToAxis);
                }
                let frame = Frame {
                    origin: f.origin + f.z * q.y,
                    ..f
                };
                Circle3::new(frame, q.x)
                    .map(Curve3::Circle)
                    .map_err(|e| Reason::Geometry {
                        cause: Cause::geom(&e),
                    })
            }
        }
    }

    /// The section curve at `t`, running from side 0 to side 1.
    pub fn section(&self, s: &Section, t: f64) -> Result<(Curve3, Interval), Reason> {
        match s.cut {
            Cut::Arc {
                centre,
                radius,
                sweep,
            } => {
                let a = (s.ends[0] - centre).normalize_or_zero();
                let x = self.vector(a, t).normalize_or_zero();
                let y = self
                    .vector(a.perp() * sweep.signum(), t)
                    .normalize_or_zero();
                let frame = Frame {
                    origin: self.point(centre, t),
                    x,
                    y,
                    z: x.cross(y),
                };
                let c = Circle3::new(frame, radius).map_err(|e| Reason::Geometry {
                    cause: Cause::geom(&e),
                })?;
                Ok((Curve3::Circle(c), Interval::new(0.0, sweep.abs())))
            }
            Cut::Segment { .. } => {
                let (a, b) = (self.point(s.ends[0], t), self.point(s.ends[1], t));
                let l = Line3::through(a, b).map_err(|e| Reason::Geometry {
                    cause: Cause::geom(&e),
                })?;
                Ok((Curve3::Line(l), Interval::new(0.0, a.distance(b))))
            }
        }
    }

    /// The blend surface and whether its face normal opposes the surface's.
    pub fn surface(&self, s: &Section, convex: bool, tol: &Tol) -> Result<(Surface, bool), Reason> {
        let f = self.frame();
        let geom = |e: mf_geom::GeomError| Reason::Geometry {
            cause: Cause::geom(&e),
        };
        match (self, s.cut) {
            (Sweep::Linear(_), Cut::Arc { centre, radius, .. }) => {
                let x = self
                    .vector((s.ends[0] - centre).normalize_or_zero(), 0.0)
                    .normalize_or_zero();
                let frame = Frame {
                    origin: self.point(centre, 0.0),
                    x,
                    y: f.z.cross(x),
                    z: f.z,
                };
                let c = Cylinder::new(frame, radius).map_err(geom)?;
                Ok((Surface::Cylinder(c), !convex))
            }
            (Sweep::Linear(_), Cut::Segment { normal }) => {
                let z = self.vector(normal, 0.0).normalize_or_zero();
                let frame = Frame {
                    origin: self.point(s.ends[0], 0.0),
                    x: f.z,
                    y: z.cross(f.z),
                    z,
                };
                Ok((Surface::Plane(Plane::new(frame)), false))
            }
            (Sweep::Revolved(_), Cut::Arc { centre, radius, .. }) => {
                if centre.x <= radius + tol.linear {
                    return Err(Reason::TooCloseToAxis {
                        radius: Mm(radius),
                        distance: Mm(centre.x),
                    });
                }
                let frame = Frame {
                    origin: f.origin + f.z * centre.y,
                    ..f
                };
                let t = Torus::new(frame, centre.x, radius).map_err(geom)?;
                Ok((Surface::Torus(t), !convex))
            }
            (Sweep::Revolved(_), Cut::Segment { normal }) => {
                let [a, b] = s.ends;
                if a.x <= tol.linear || b.x <= tol.linear {
                    return Err(Reason::ChamferReachesAxis);
                }
                let frame = Frame {
                    origin: f.origin + f.z * a.y,
                    ..f
                };
                if (b.y - a.y).abs() <= tol.linear {
                    return Err(Reason::FlatRing);
                }
                if (b.x - a.x).abs() <= tol.linear {
                    let c = Cylinder::new(frame, a.x).map_err(geom)?;
                    return Ok((Surface::Cylinder(c), normal.x < 0.0));
                }
                let half = ((b.x - a.x) / (b.y - a.y)).atan();
                let c = Cone::new(frame, a.x, half).map_err(geom)?;
                let outward = DVec2::new(half.cos(), -half.sin());
                Ok((Surface::Cone(c), normal.dot(outward) < 0.0))
            }
        }
    }
}
