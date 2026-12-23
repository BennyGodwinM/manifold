//! The input of a sweep and its validation.

use mf_geom::{Curve2, Line2};
use mf_math::{DVec2, Interval};

use crate::error::OpsError;
use crate::primitives::{geom, span};

/// Most curves accepted in one profile.
pub const MAX_CURVES: usize = 10_000;

/// One piece of a profile loop, in the sketch plane.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileCurve {
    /// Line, circle, ellipse or NURBS curve.
    pub curve: Curve2,
    /// The part used, with `lo < hi`. Circles and ellipses take at most one
    /// turn; NURBS ranges lie in the curve's domain.
    pub range: Interval,
    /// Whether the loop runs from `range.hi` to `range.lo`.
    pub reversed: bool,
    /// Caller's id of the sketch element; names the face swept by this curve.
    pub element: u64,
}

impl ProfileCurve {
    /// The part `range` of `curve`, traversed forwards.
    pub fn new(curve: Curve2, range: Interval, element: u64) -> Self {
        ProfileCurve {
            curve,
            range,
            reversed: false,
            element,
        }
    }

    /// The straight segment from `a` to `b`.
    pub fn segment(a: DVec2, b: DVec2, element: u64) -> Result<Self, OpsError> {
        let line = geom("profile", Line2::through(a, b))?;
        Ok(Self::new(
            Curve2::Line(line),
            span(0.0, a.distance(b)),
            element,
        ))
    }
}

/// A plane region: one outer loop and any number of holes, each a closed chain
/// of curves in order. Either winding is accepted; a sweep turns the outer loop
/// counter-clockwise and the holes clockwise.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Profile {
    /// Outer boundary.
    pub outer: Vec<ProfileCurve>,
    /// Boundaries of the holes.
    pub holes: Vec<Vec<ProfileCurve>>,
}
