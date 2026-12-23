//! Validation of constraints: entity kinds and values.

use crate::constraint::ConstraintKind;
use crate::entity::{EntityId, Geometry};
use crate::error::SketchError;
use crate::sketch::{Sketch, positive};

impl Sketch {
    /// Checks entity kinds and values of a constraint.
    pub(crate) fn check_constraint(&self, kind: &ConstraintKind) -> Result<(), SketchError> {
        use ConstraintKind as K;
        use Geometry as G;
        let geom = |id: EntityId| self.entity(id).map(|e| &e.geometry);
        let want = |id: EntityId, ok: fn(&G) -> bool, expected: &'static str| {
            if ok(geom(id)?) {
                Ok(())
            } else {
                Err(SketchError::WrongKind { id, expected })
            }
        };
        let point = |id| want(id, |g| matches!(g, G::Point { .. }), "a point");
        let line = |id| want(id, |g| matches!(g, G::Line { .. }), "a line");
        let round = |id| {
            want(
                id,
                |g| matches!(g, G::Circle { .. } | G::Arc { .. }),
                "a circle or arc",
            )
        };
        let centred = |id| {
            want(
                id,
                |g| {
                    matches!(
                        g,
                        G::Circle { .. } | G::Arc { .. } | G::Ellipse { .. } | G::EllipseArc { .. }
                    )
                },
                "a circle, arc or ellipse",
            )
        };
        let length = |v: f64| {
            if v >= 0.0 && v.is_finite() {
                Ok(())
            } else {
                Err(SketchError::Invalid("dimension must be finite and >= 0"))
            }
        };
        let distinct = |a: EntityId, b: EntityId| {
            if a != b {
                Ok(())
            } else {
                Err(SketchError::Invalid("constraint needs two entities"))
            }
        };
        match *kind {
            K::Coincident { a, b } => {
                distinct(a, b)?;
                let (p, other) = if matches!(geom(a)?, G::Point { .. }) {
                    (a, b)
                } else {
                    (b, a)
                };
                point(p)?;
                want(
                    other,
                    |g| !matches!(g, G::Spline { .. } | G::ControlSpline { .. }),
                    "a point, line, circle, arc or ellipse",
                )
            }
            K::Horizontal { line: l } | K::Vertical { line: l } => line(l),
            K::Parallel { a, b }
            | K::Perpendicular { a, b }
            | K::Collinear { a, b }
            | K::EqualLength { a, b } => {
                distinct(a, b)?;
                line(a)?;
                line(b)
            }
            K::Angle { a, b, value } => {
                distinct(a, b)?;
                line(a)?;
                line(b)?;
                if value.is_finite() {
                    Ok(())
                } else {
                    Err(SketchError::Invalid("angle is not finite"))
                }
            }
            K::Tangent { a, b } => {
                distinct(a, b)?;
                if matches!(geom(a)?, G::Line { .. }) {
                    round(b)
                } else if matches!(geom(b)?, G::Line { .. }) {
                    round(a)
                } else {
                    round(a)?;
                    round(b)
                }
            }
            K::Concentric { a, b } => {
                distinct(a, b)?;
                centred(a)?;
                centred(b)
            }
            K::EqualRadius { a, b } => {
                distinct(a, b)?;
                round(a)?;
                round(b)
            }
            K::Symmetric { a, b, line: l } => {
                distinct(a, b)?;
                point(a)?;
                point(b)?;
                line(l)
            }
            K::Midpoint { point: p, line: l } => {
                point(p)?;
                line(l)
            }
            K::Fix { entity, ref values } => {
                if values.len() != self.held_values(entity)?.len() {
                    Err(SketchError::Invalid("wrong number of fixed values"))
                } else if values.iter().any(|v| !v.is_finite()) {
                    Err(SketchError::Invalid("fixed value is not finite"))
                } else {
                    Ok(())
                }
            }
            K::Distance { a, b, value }
            | K::HorizontalDistance { a, b, value }
            | K::VerticalDistance { a, b, value } => {
                distinct(a, b)?;
                point(a)?;
                point(b)?;
                length(value)
            }
            K::PointLineDistance {
                point: p,
                line: l,
                value,
            } => {
                point(p)?;
                line(l)?;
                length(value)
            }
            K::Length { line: l, value } => {
                line(l)?;
                length(value)
            }
            K::Radius { curve, value } | K::Diameter { curve, value } => {
                round(curve)?;
                positive(value)
            }
            K::SemiAxis { curve, value, .. } => {
                want(
                    curve,
                    |g| matches!(g, G::Ellipse { .. } | G::EllipseArc { .. }),
                    "an ellipse",
                )?;
                positive(value)
            }
        }
    }
}
