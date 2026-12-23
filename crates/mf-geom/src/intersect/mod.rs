//! Curve-curve (2-D and 3-D), curve-surface and surface-surface intersection.
//! For the last see [`surface_surface`].
//!
//! # Semantics
//!
//! * Two things intersect where they come within `tol.linear` of each other.
//! * Parameters lie inside the requested ranges. A range longer than the period
//!   of a periodic curve is cut to one period, and a NURBS range is cut to the
//!   domain.
//! * Contacts that stay within tolerance from one hit to the next are one hit.
//!   Hits at a range end, and at the seam of a closed curve, are reported once.
//! * A hit is [`HitKind::Tangent`] when the two cannot be told apart from
//!   touching at this tolerance.
//! * Stretches within tolerance over a whole smooth piece are overlaps, not
//!   points. An overlap running across a seam of either operand is reported as
//!   two overlaps.
//! * When a limit of [`SolveOptions`] is reached the result is
//!   [`GeomError::Undecided`], never a partial list.
//!
//! The plain functions use closed forms where they exist; the `_general`
//! variants always use subdivision.

mod arc;
mod cc_closed;
mod cc_finish;
mod cc_general;
mod cc_overlap;
mod cs_closed;
mod cs_finish;
mod cs_general;
mod cs_nurbs;
mod cs_overlap;
mod implicit;
mod patch;
mod piece;
mod solve;
mod ssi;
mod trig;

pub use ssi::{
    Coincidence, ContactPoint, IntersectionCurve, SurfaceSurface, surface_surface,
    surface_surface_general,
};

use mf_math::{DVec2, DVec3, Interval, Tol};

use crate::curve::{Curve2, Curve3};
use crate::error::GeomError;
use crate::limits::SolveOptions;
use crate::surface::Surface;

/// How two things meet at a point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitKind {
    /// They cross at an angle.
    Transversal,
    /// They touch tangentially within tolerance.
    Tangent,
}

/// An isolated intersection of two curves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurveHit<P> {
    /// Point midway between the two curves at the reported parameters.
    pub point: P,
    /// Parameter on the first curve.
    pub t_a: f64,
    /// Parameter on the second curve.
    pub t_b: f64,
    /// Crossing or touching.
    pub kind: HitKind,
}

/// A stretch where two curves coincide.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurveOverlap {
    /// Parameter interval on the first curve.
    pub a: Interval,
    /// Parameter interval on the second curve.
    pub b: Interval,
    /// Whether both parameters increase the same way: `a.lo` then meets `b.lo`,
    /// otherwise `b.hi`.
    pub same_direction: bool,
}

/// Result of a curve-curve intersection.
#[derive(Debug, Clone, PartialEq)]
pub struct CurveCurve<P> {
    /// Isolated hits sorted by `t_a`, then `t_b`.
    pub points: Vec<CurveHit<P>>,
    /// Coincident stretches sorted by their start on the first curve.
    pub overlaps: Vec<CurveOverlap>,
}

/// An isolated intersection of a curve and a surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceHit {
    /// Point on the curve.
    pub point: DVec3,
    /// Curve parameter.
    pub t: f64,
    /// First surface parameter.
    pub u: f64,
    /// Second surface parameter.
    pub v: f64,
    /// Crossing or touching.
    pub kind: HitKind,
}

/// Result of a curve-surface intersection.
#[derive(Debug, Clone, PartialEq)]
pub struct CurveSurface {
    /// Isolated hits sorted by `t`.
    pub points: Vec<SurfaceHit>,
    /// Curve intervals lying in the surface (inside the parameter bounds).
    pub overlaps: Vec<Interval>,
}

/// Intersects two curves of a face's parameter space.
pub fn curve_curve_2d(
    a: &Curve2,
    range_a: Interval,
    b: &Curve2,
    range_b: Interval,
    tol: &Tol,
    opts: &SolveOptions,
) -> Result<CurveCurve<DVec2>, GeomError> {
    cc_finish::intersect(a, range_a, b, range_b, tol, opts, true)
}

/// [`curve_curve_2d`] by subdivision only.
pub fn curve_curve_2d_general(
    a: &Curve2,
    range_a: Interval,
    b: &Curve2,
    range_b: Interval,
    tol: &Tol,
    opts: &SolveOptions,
) -> Result<CurveCurve<DVec2>, GeomError> {
    cc_finish::intersect(a, range_a, b, range_b, tol, opts, false)
}

/// Intersects two 3-D curves.
pub fn curve_curve_3d(
    a: &Curve3,
    range_a: Interval,
    b: &Curve3,
    range_b: Interval,
    tol: &Tol,
    opts: &SolveOptions,
) -> Result<CurveCurve<DVec3>, GeomError> {
    cc_finish::intersect(a, range_a, b, range_b, tol, opts, true)
}

/// [`curve_curve_3d`] by subdivision only.
pub fn curve_curve_3d_general(
    a: &Curve3,
    range_a: Interval,
    b: &Curve3,
    range_b: Interval,
    tol: &Tol,
    opts: &SolveOptions,
) -> Result<CurveCurve<DVec3>, GeomError> {
    cc_finish::intersect(a, range_a, b, range_b, tol, opts, false)
}

/// Intersects a curve with the part of a surface inside `uv_bounds`. Bounds of
/// analytic surfaces may be infinite.
pub fn curve_surface(
    curve: &Curve3,
    range: Interval,
    surface: &Surface,
    uv_bounds: (Interval, Interval),
    tol: &Tol,
    opts: &SolveOptions,
) -> Result<CurveSurface, GeomError> {
    cs_finish::intersect(curve, range, surface, uv_bounds, tol, opts, true)
}

/// [`curve_surface`] by subdivision only.
pub fn curve_surface_general(
    curve: &Curve3,
    range: Interval,
    surface: &Surface,
    uv_bounds: (Interval, Interval),
    tol: &Tol,
    opts: &SolveOptions,
) -> Result<CurveSurface, GeomError> {
    cs_finish::intersect(curve, range, surface, uv_bounds, tol, opts, false)
}
