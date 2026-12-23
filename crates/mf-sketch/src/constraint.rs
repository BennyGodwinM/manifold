//! Geometric and dimensional constraints.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::entity::EntityId;

/// Stable identifier of a constraint; never reused within a sketch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ConstraintId(pub u64);

impl fmt::Display for ConstraintId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// What a constraint demands. Fields name entities; `value` makes a dimension.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ConstraintKind {
    /// Two points together, or a point on a line, circle, arc or ellipse.
    Coincident {
        /// A point (or the curve, if `b` is the point).
        a: EntityId,
        /// The other point or curve.
        b: EntityId,
    },
    /// Line parallel to the x axis.
    Horizontal {
        /// The line.
        line: EntityId,
    },
    /// Line parallel to the y axis.
    Vertical {
        /// The line.
        line: EntityId,
    },
    /// Two lines parallel (either sense).
    Parallel {
        /// First line.
        a: EntityId,
        /// Second line.
        b: EntityId,
    },
    /// Two lines at right angles.
    Perpendicular {
        /// First line.
        a: EntityId,
        /// Second line.
        b: EntityId,
    },
    /// Two lines on one straight line.
    Collinear {
        /// Line that carries the constraint.
        a: EntityId,
        /// Line brought onto it.
        b: EntityId,
    },
    /// Line with circle or arc, or two circles or arcs, touching.
    Tangent {
        /// First curve.
        a: EntityId,
        /// Second curve.
        b: EntityId,
    },
    /// Circles, arcs or ellipses sharing a centre.
    Concentric {
        /// First curve.
        a: EntityId,
        /// Second curve.
        b: EntityId,
    },
    /// Two lines of equal length.
    EqualLength {
        /// First line.
        a: EntityId,
        /// Second line.
        b: EntityId,
    },
    /// Two circles or arcs of equal radius.
    EqualRadius {
        /// First curve.
        a: EntityId,
        /// Second curve.
        b: EntityId,
    },
    /// Two points mirrored about a line.
    Symmetric {
        /// First point.
        a: EntityId,
        /// Second point.
        b: EntityId,
        /// Mirror line.
        line: EntityId,
    },
    /// Point at the middle of a line.
    Midpoint {
        /// The point.
        point: EntityId,
        /// The line.
        line: EntityId,
    },
    /// Holds an entity where it was when the constraint was added.
    Fix {
        /// The entity.
        entity: EntityId,
        /// Held values; leave empty to capture the current ones.
        values: Vec<f64>,
    },
    /// Distance between two points.
    Distance {
        /// First point.
        a: EntityId,
        /// Second point.
        b: EntityId,
        /// Millimetres.
        value: f64,
    },
    /// Distance from a point to the infinite line through a segment.
    PointLineDistance {
        /// The point.
        point: EntityId,
        /// The line.
        line: EntityId,
        /// Millimetres; the point stays on its side.
        value: f64,
    },
    /// Distance along x between two points.
    HorizontalDistance {
        /// First point.
        a: EntityId,
        /// Second point.
        b: EntityId,
        /// Millimetres; the points keep their order.
        value: f64,
    },
    /// Distance along y between two points.
    VerticalDistance {
        /// First point.
        a: EntityId,
        /// Second point.
        b: EntityId,
        /// Millimetres; the points keep their order.
        value: f64,
    },
    /// Length of a line.
    Length {
        /// The line.
        line: EntityId,
        /// Millimetres.
        value: f64,
    },
    /// Counter-clockwise angle from the direction of `a` to that of `b`.
    Angle {
        /// First line.
        a: EntityId,
        /// Second line.
        b: EntityId,
        /// Radians.
        value: f64,
    },
    /// Radius of a circle or arc.
    Radius {
        /// The curve.
        curve: EntityId,
        /// Millimetres.
        value: f64,
    },
    /// Diameter of a circle or arc.
    Diameter {
        /// The curve.
        curve: EntityId,
        /// Millimetres.
        value: f64,
    },
    /// Semi-axis of an ellipse or elliptic arc.
    SemiAxis {
        /// The curve.
        curve: EntityId,
        /// `radius_y` instead of `radius_x`.
        y: bool,
        /// Millimetres.
        value: f64,
    },
}

impl ConstraintKind {
    /// Entities the constraint refers to.
    pub fn entities(&self) -> Vec<EntityId> {
        use ConstraintKind as K;
        match *self {
            K::Coincident { a, b }
            | K::Parallel { a, b }
            | K::Perpendicular { a, b }
            | K::Collinear { a, b }
            | K::Tangent { a, b }
            | K::Concentric { a, b }
            | K::EqualLength { a, b }
            | K::EqualRadius { a, b }
            | K::Distance { a, b, .. }
            | K::HorizontalDistance { a, b, .. }
            | K::VerticalDistance { a, b, .. }
            | K::Angle { a, b, .. } => vec![a, b],
            K::Symmetric { a, b, line } => vec![a, b, line],
            K::Midpoint { point, line } | K::PointLineDistance { point, line, .. } => {
                vec![point, line]
            }
            K::Horizontal { line } | K::Vertical { line } | K::Length { line, .. } => vec![line],
            K::Fix { entity, .. } => vec![entity],
            K::Radius { curve, .. } | K::Diameter { curve, .. } | K::SemiAxis { curve, .. } => {
                vec![curve]
            }
        }
    }

    /// The dimension value, if this is a dimension.
    pub fn value(&self) -> Option<f64> {
        use ConstraintKind as K;
        match *self {
            K::Distance { value, .. }
            | K::PointLineDistance { value, .. }
            | K::HorizontalDistance { value, .. }
            | K::VerticalDistance { value, .. }
            | K::Length { value, .. }
            | K::Angle { value, .. }
            | K::Radius { value, .. }
            | K::Diameter { value, .. }
            | K::SemiAxis { value, .. } => Some(value),
            _ => None,
        }
    }

    /// Entity fields, for rewriting references.
    pub(crate) fn entities_mut(&mut self) -> Vec<&mut EntityId> {
        use ConstraintKind as K;
        match self {
            K::Coincident { a, b }
            | K::Parallel { a, b }
            | K::Perpendicular { a, b }
            | K::Collinear { a, b }
            | K::Tangent { a, b }
            | K::Concentric { a, b }
            | K::EqualLength { a, b }
            | K::EqualRadius { a, b }
            | K::Distance { a, b, .. }
            | K::HorizontalDistance { a, b, .. }
            | K::VerticalDistance { a, b, .. }
            | K::Angle { a, b, .. } => vec![a, b],
            K::Symmetric { a, b, line } => vec![a, b, line],
            K::Midpoint { point, line } | K::PointLineDistance { point, line, .. } => {
                vec![point, line]
            }
            K::Horizontal { line } | K::Vertical { line } | K::Length { line, .. } => vec![line],
            K::Fix { entity, .. } => vec![entity],
            K::Radius { curve, .. } | K::Diameter { curve, .. } | K::SemiAxis { curve, .. } => {
                vec![curve]
            }
        }
    }

    pub(crate) fn retarget(&mut self, from: EntityId, to: EntityId) {
        for e in self.entities_mut() {
            if *e == from {
                *e = to;
            }
        }
    }

    pub(crate) fn value_mut(&mut self) -> Option<&mut f64> {
        use ConstraintKind as K;
        match self {
            K::Distance { value, .. }
            | K::PointLineDistance { value, .. }
            | K::HorizontalDistance { value, .. }
            | K::VerticalDistance { value, .. }
            | K::Length { value, .. }
            | K::Angle { value, .. }
            | K::Radius { value, .. }
            | K::Diameter { value, .. }
            | K::SemiAxis { value, .. } => Some(value),
            _ => None,
        }
    }
}

/// A constraint of a sketch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Constraint {
    /// What it demands.
    pub kind: ConstraintKind,
    /// `false` for a reference dimension, which is measured and not enforced.
    /// Geometric constraints are always driving.
    pub driving: bool,
}
