//! Surface-surface intersection.
//!
//! # Semantics
//!
//! * Two surfaces intersect where they come within `tol.linear` of each other.
//! * Curves are clipped to both parameter rectangles. In periodic directions a
//!   curve is cut at the seam (the ends of the rectangle), so each pcurve stays
//!   inside its rectangle. Cuts are also made at sphere poles, cone apexes and
//!   branch points.
//! * For every curve, the parameter `t` of `range` corresponds to
//!   `range_a.lo + (t - range.lo) / range.length() * range_a.length()` on
//!   `pcurve_a` (the same for `b`); both then give the same point within
//!   `tol.linear`.
//! * Analytic answers are exact (`Line3`, `Circle3`, `Ellipse3`, rational
//!   NURBS for parabolas and hyperbolas). Lines may have infinite ranges when
//!   both rectangles leave them unbounded.
//! * [`Coincidence`] is reported when the two are the same surface; the curve
//!   and point lists are then empty.
//! * When a limit of [`SolveOptions`] is reached, or the contact is too flat to
//!   resolve, the result is [`GeomError::Undecided`], never a partial list.

mod clip;
mod coaxial;
mod conic;
mod driver;
mod edges;
mod fit;
mod newton;
mod output;
mod pair;
mod pcurve;
mod plane;
mod seed;
mod side;
mod touch;
mod trace;
mod tracer;

use mf_math::{DVec3, Interval, Tol};

use crate::curve::{Curve2, Curve3};
use crate::error::GeomError;
use crate::limits::SolveOptions;
use crate::surface::Surface;

/// One connected piece of the intersection of two surfaces.
#[derive(Debug, Clone, PartialEq)]
pub struct IntersectionCurve {
    /// The curve in space.
    pub curve: Curve3,
    /// Part of `curve` that belongs to the intersection.
    pub range: Interval,
    /// Whether the two ends of that part meet.
    pub closed: bool,
    /// Curve in the parameter space of the first surface.
    pub pcurve_a: Curve2,
    /// Range on `pcurve_a`, running the same way as `range`.
    pub range_a: Interval,
    /// Curve in the parameter space of the second surface.
    pub pcurve_b: Curve2,
    /// Range on `pcurve_b`, running the same way as `range`.
    pub range_b: Interval,
    /// Whether the surfaces are tangent along the whole curve.
    pub tangent: bool,
}

/// An isolated point where the surfaces touch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContactPoint {
    /// Point in space.
    pub point: DVec3,
    /// Parameters on the first surface.
    pub uv_a: (f64, f64),
    /// Parameters on the second surface.
    pub uv_b: (f64, f64),
}

/// The two surfaces are the same surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Coincidence {
    /// Whether their normals point the same way.
    pub same_orientation: bool,
}

/// Result of a surface-surface intersection.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SurfaceSurface {
    /// Intersection curves.
    pub curves: Vec<IntersectionCurve>,
    /// Isolated contact points.
    pub points: Vec<ContactPoint>,
    /// Set when the surfaces coincide.
    pub coincidence: Option<Coincidence>,
}

/// Intersects the parts of two surfaces inside their parameter rectangles,
/// using closed forms where they exist.
pub fn surface_surface(
    a: &Surface,
    uv_a: (Interval, Interval),
    b: &Surface,
    uv_b: (Interval, Interval),
    tol: &Tol,
    opts: &SolveOptions,
) -> Result<SurfaceSurface, GeomError> {
    driver::intersect((a, uv_a), (b, uv_b), tol, opts, true)
}

/// [`surface_surface`] by the marching method only.
pub fn surface_surface_general(
    a: &Surface,
    uv_a: (Interval, Interval),
    b: &Surface,
    uv_b: (Interval, Interval),
    tol: &Tol,
    opts: &SolveOptions,
) -> Result<SurfaceSurface, GeomError> {
    driver::intersect((a, uv_a), (b, uv_b), tol, opts, false)
}
