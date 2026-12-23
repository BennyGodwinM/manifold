//! Closed profiles of a sketch, for Pad, Pocket and Shaft features.
//!
//! Curves join where their end points are within `tol.linear`. A loop with a
//! curve that crosses, touches or overlaps another away from shared ends (or
//! itself) is reported in [`Profiles::invalid`], not as a region.

mod curves;
mod nest;

use std::collections::BTreeSet;

use mf_geom::Curve2;
use mf_math::{DVec2, Interval, Tol};

use crate::crossing::{self, Crossing};
use crate::entity::EntityId;
use crate::error::SketchError;
use crate::sketch::Sketch;

/// One curve of a loop, in traversal order.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileEdge {
    /// The geometry.
    pub curve: Curve2,
    /// Parameter range used, `lo < hi`.
    pub range: Interval,
    /// Traversed from `range.hi` down to `range.lo`.
    pub reversed: bool,
    /// Entity the curve came from.
    pub source: EntityId,
}

/// A closed chain of curves.
#[derive(Debug, Clone, PartialEq)]
pub struct Loop {
    /// Curves head to tail.
    pub edges: Vec<ProfileEdge>,
    /// Enclosed area, positive when counter-clockwise.
    pub area: f64,
}

/// An outer loop (counter-clockwise) and the holes in it (clockwise).
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    /// Boundary.
    pub outer: Loop,
    /// Holes directly inside the boundary.
    pub holes: Vec<Loop>,
}

/// Why something is not part of any loop.
#[derive(Debug, Clone, PartialEq)]
pub enum Diagnostic {
    /// Curves with a loose end.
    OpenChain {
        /// The curves of the chain.
        entities: Vec<EntityId>,
    },
    /// Three or more curve ends at one place.
    Branch {
        /// Where.
        at: DVec2,
        /// The curves meeting there.
        entities: Vec<EntityId>,
    },
    /// Two curves (or a spline and itself) meet other than end to end.
    Crossing(Crossing),
    /// Whether two curves meet could not be decided.
    Undecided {
        /// First curve.
        a: EntityId,
        /// Second curve.
        b: EntityId,
    },
    /// A curve without length or radius.
    ZeroLength {
        /// The curve.
        entity: EntityId,
    },
    /// A curve that could not be built (arc ends not on one circle, coincident
    /// spline points, non-finite size).
    Invalid {
        /// The curve.
        entity: EntityId,
    },
}

/// Result of [`Sketch::profiles`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Profiles {
    /// Regions, ordered by the smallest entity id of their boundary.
    pub profiles: Vec<Profile>,
    /// Everything that could not be used.
    pub diagnostics: Vec<Diagnostic>,
    /// Closed loops that have a crossing and so bound no region.
    pub invalid: Vec<Loop>,
}

impl Sketch {
    /// Builds the closed loops of all non-construction curves, nests them and
    /// orients them.
    pub fn profiles(&self, tol: &Tol) -> Result<Profiles, SketchError> {
        let mut out = Profiles::default();
        let pieces = curves::pieces(self, tol, &mut out.diagnostics)?;
        let loops = curves::chain(pieces, tol, &mut out.diagnostics);
        let (found, failed) = crossing::find(&crossing::subjects(self, tol)?, tol);
        let mut bad = BTreeSet::new();
        for c in found {
            bad.extend([c.a, c.b]);
            out.diagnostics.push(Diagnostic::Crossing(c));
        }
        for e in failed {
            if let SketchError::Intersection { a, b, .. } = e {
                bad.extend([a, b]);
                out.diagnostics.push(Diagnostic::Undecided { a, b });
            }
        }
        let (broken, sound): (Vec<_>, Vec<_>) = loops
            .into_iter()
            .partition(|l| l.iter().any(|e| bad.contains(&e.source)));
        out.profiles = nest::nest(sound);
        out.invalid = broken.into_iter().map(nest::as_is).collect();
        Ok(out)
    }
}

/// One drawable curve of a sketch.
#[derive(Debug, Clone, PartialEq)]
pub struct SketchCurve {
    /// Entity the curve came from.
    pub entity: EntityId,
    /// The geometry.
    pub curve: Curve2,
    /// Parameter range used, `lo < hi`.
    pub range: Interval,
    /// Helper geometry.
    pub construction: bool,
}

impl Sketch {
    /// Every curve with a length, construction geometry included, in id order:
    /// what a display draws.
    pub fn curves(&self, tol: &Tol) -> Result<Vec<SketchCurve>, SketchError> {
        let mut out = Vec::new();
        for (id, e) in self.entities() {
            if matches!(e.geometry, crate::entity::Geometry::Point { .. }) {
                continue;
            }
            if let crate::shape::Built::Curve(c) = crate::shape::build(self, &e.geometry, tol)? {
                out.push(SketchCurve {
                    entity: id,
                    curve: c.curve,
                    range: c.range,
                    construction: e.construction,
                });
            }
        }
        Ok(out)
    }
}
