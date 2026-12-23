//! Sketch entities.

use std::fmt;

use mf_math::DVec2;
use serde::{Deserialize, Serialize};

/// Stable identifier of an entity; never reused within a sketch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EntityId(pub u64);

impl fmt::Display for EntityId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// Shape of an entity. Curves are defined by point entities.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Geometry {
    /// A point.
    Point {
        /// Position.
        at: DVec2,
    },
    /// Straight segment between two points.
    Line {
        /// First end.
        start: EntityId,
        /// Second end.
        end: EntityId,
    },
    /// Full circle.
    Circle {
        /// Centre point.
        center: EntityId,
        /// Radius.
        radius: f64,
    },
    /// Circular arc from `start` to `end`; its radius is the distance from the
    /// centre to `start`, and the solver keeps `end` on it.
    Arc {
        /// Centre point.
        center: EntityId,
        /// Start point.
        start: EntityId,
        /// End point.
        end: EntityId,
        /// Counter-clockwise from start to end.
        ccw: bool,
    },
    /// Full ellipse.
    Ellipse {
        /// Centre point.
        center: EntityId,
        /// Semi-axis along the rotated x direction.
        radius_x: f64,
        /// Semi-axis along the rotated y direction.
        radius_y: f64,
        /// Rotation of the x axis, counter-clockwise from the sketch x axis.
        angle: f64,
    },
    /// Cubic (or lower, for few points) curve through the points.
    Spline {
        /// Interpolation points in order. A closed spline repeats the first.
        points: Vec<EntityId>,
    },
    /// Part of an ellipse, counter-clockwise from `start` to `end`, both of
    /// which the solver keeps on the ellipse.
    EllipseArc {
        /// Centre point.
        center: EntityId,
        /// Semi-axis along the rotated x direction.
        radius_x: f64,
        /// Semi-axis along the rotated y direction.
        radius_y: f64,
        /// Rotation of the x axis, counter-clockwise from the sketch x axis.
        angle: f64,
        /// Start point.
        start: EntityId,
        /// End point.
        end: EntityId,
    },
    /// Clamped B-spline given by control points: what is left when a spline is
    /// trimmed or split, with exactly the shape it had there. The curve starts
    /// and ends at the first and last control points.
    ControlSpline {
        /// Control points in order.
        control: Vec<EntityId>,
        /// Clamped knot vector.
        knots: Vec<f64>,
        /// Degree of the polynomial pieces.
        degree: usize,
    },
}

impl Geometry {
    /// Ids of the points that define a curve (empty for a point).
    pub fn points(&self) -> Vec<EntityId> {
        match self {
            Geometry::Point { .. } => Vec::new(),
            Geometry::Line { start, end } => vec![*start, *end],
            Geometry::Circle { center, .. } | Geometry::Ellipse { center, .. } => vec![*center],
            Geometry::Arc {
                center, start, end, ..
            } => vec![*center, *start, *end],
            Geometry::Spline { points } => points.clone(),
            Geometry::EllipseArc {
                center, start, end, ..
            } => vec![*center, *start, *end],
            Geometry::ControlSpline { control, .. } => control.clone(),
        }
    }

    /// Start and end points of a curve that has ends.
    pub fn end_points(&self) -> Option<[EntityId; 2]> {
        match self {
            Geometry::Line { start, end }
            | Geometry::Arc { start, end, .. }
            | Geometry::EllipseArc { start, end, .. } => Some([*start, *end]),
            Geometry::Spline { points: p } | Geometry::ControlSpline { control: p, .. } => {
                Some([*p.first()?, *p.last()?])
            }
            _ => None,
        }
    }

    /// Makes `id` the start (`which == 0`) or end point of a curve with ends.
    pub(crate) fn set_end_point(&mut self, which: usize, id: EntityId) {
        match self {
            Geometry::Line { start, end }
            | Geometry::Arc { start, end, .. }
            | Geometry::EllipseArc { start, end, .. } => {
                *(if which == 0 { start } else { end }) = id;
            }
            Geometry::Spline { points: p } | Geometry::ControlSpline { control: p, .. } => {
                let slot = if which == 0 {
                    p.first_mut()
                } else {
                    p.last_mut()
                };
                if let Some(slot) = slot {
                    *slot = id;
                }
            }
            _ => {}
        }
    }
}

/// An entity of a sketch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entity {
    /// Shape.
    pub geometry: Geometry,
    /// Helper geometry, ignored by profile extraction.
    pub construction: bool,
    /// Fixed reference geometry (projected from 3-D): the solver never moves it.
    pub reference: bool,
}
