//! Shared parts of the surfaces of revolution.

use std::f64::consts::{PI, TAU};

use mf_math::{Aabb3, DVec3, Frame, Interval};

use super::NurbsSurface;
use crate::curve::circle::Circle3;
use crate::curve::conic::Conic;
use crate::curve::{Curve3, ParamCurve};
use crate::error::GeomError;
use crate::nurbs::arc::unit_arc;
use crate::reasons::Reason;

/// Quarter-turn break points of an angular range.
pub(crate) fn angle_breaks(range: Interval) -> Vec<f64> {
    Conic {
        center: DVec3::ZERO,
        ax: DVec3::X,
        ay: DVec3::Y,
    }
    .breaks(range)
}

/// Radial direction at longitude `u`.
pub(crate) fn radial(frame: &Frame, u: f64) -> DVec3 {
    let (s, c) = u.sin_cos();
    frame.x * c + frame.y * s
}

/// Circle at signed radius `r` and height `h`, parametrised by longitude. A
/// negative radius turns the frame half a turn.
pub(crate) fn parallel(frame: &Frame, r: f64, h: f64) -> Result<Curve3, GeomError> {
    if r == 0.0 {
        return Err(GeomError::Degenerate(Reason::IsoAtAxis));
    }
    let sign = r.signum();
    let placed = Frame {
        origin: frame.origin + frame.z * h,
        x: frame.x * sign,
        y: frame.y * sign,
        z: frame.z,
    };
    Ok(Curve3::Circle(Circle3::new(placed, r.abs())?))
}

/// Meridian circle of radius `r` centred `(offset, 0)` in the half plane at
/// longitude `u`, parametrised by latitude.
pub(crate) fn meridian(frame: &Frame, u: f64, offset: f64, r: f64) -> Result<Curve3, GeomError> {
    let e = radial(frame, u);
    let placed = Frame {
        origin: frame.origin + e * offset,
        x: e,
        y: frame.z,
        z: e.cross(frame.z),
    };
    Ok(Curve3::Circle(Circle3::new(placed, r)?))
}

/// Tensor product of an arc in `u` and a meridian profile in `v` given as
/// `(radius, height, weight)` control points.
pub(crate) fn revolve(
    frame: &Frame,
    u_range: Interval,
    v_degree: usize,
    v_knots: Vec<f64>,
    profile: &[(f64, f64, f64)],
) -> Result<NurbsSurface, GeomError> {
    let (u_knots, arc) = unit_arc(u_range.lo, u_range.hi)?;
    let mut points = Vec::with_capacity(arc.len() * profile.len());
    let mut weights = Vec::with_capacity(arc.len() * profile.len());
    for &(c, s, wu) in &arc {
        for &(r, h, wv) in profile {
            points.push(frame.origin + (frame.x * c + frame.y * s) * r + frame.z * h);
            weights.push(wu * wv);
        }
    }
    NurbsSurface::new((2, v_degree), u_knots, v_knots, points, Some(weights))
}

/// Whether `x` or a whole-turn shift of it lies in `range`; returns that value.
pub(crate) fn angle_in(x: f64, range: Interval) -> Option<f64> {
    let y = x + ((range.lo - x) / TAU).ceil() * TAU;
    (y <= range.hi).then_some(y)
}

/// Longitudes at which coordinate `i` can be extreme.
pub(crate) fn longitudes(frame: &Frame, i: usize) -> [f64; 2] {
    let a = frame.y[i].atan2(frame.x[i]);
    [a, a + PI]
}

/// Iso curve restricted to its own box, for the boundary of a patch.
pub(crate) fn expand_curve(
    bounds: &mut Aabb3,
    curve: Result<Curve3, GeomError>,
    range: Interval,
    point: DVec3,
) -> Result<(), GeomError> {
    match curve {
        Ok(c) => *bounds = bounds.union(&c.bounding_box(range)?),
        Err(GeomError::Degenerate(_)) => bounds.expand(point),
        Err(e) => return Err(e),
    }
    Ok(())
}
