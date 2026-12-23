//! Closest points and parameter inversion.

mod curve;
mod surface;

pub(crate) use curve::{ellipse_foot, nurbs_curve};
pub(crate) use surface::nurbs_surface;

use crate::point::Point;
use mf_math::DVec3;

/// Result of projecting a point on a curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurveProjection<P> {
    /// Parameter of the closest point.
    pub t: f64,
    /// The closest point.
    pub point: P,
    /// Distance from the query point.
    pub distance: f64,
}

impl<P: Point> CurveProjection<P> {
    pub(crate) fn new(t: f64, point: P, query: P) -> Self {
        Self {
            t,
            point,
            distance: (point - query).length(),
        }
    }
}

/// Result of projecting a point on a surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceProjection {
    /// First parameter of the closest point.
    pub u: f64,
    /// Second parameter of the closest point.
    pub v: f64,
    /// The closest point.
    pub point: DVec3,
    /// Distance from the query point.
    pub distance: f64,
}

impl SurfaceProjection {
    pub(crate) fn new(u: f64, v: f64, point: DVec3, query: DVec3) -> Self {
        Self {
            u,
            v,
            point,
            distance: point.distance(query),
        }
    }
}
