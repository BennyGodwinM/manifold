//! How far a sketch reaches, for checking it against a modelling range.

use crate::constraint::ConstraintKind;
use crate::entity::Geometry;
use crate::sketch::Sketch;

impl Sketch {
    /// The largest magnitude of any coordinate, radius, semi-axis or length
    /// dimension (mm); 0 for an empty sketch.
    pub fn extent(&self) -> f64 {
        let mut most = 0.0_f64;
        let mut see = |v: f64| {
            // A value that is not a number reaches past everything.
            most = most.max(if v.is_nan() { f64::INFINITY } else { v.abs() });
        };
        for (_, e) in self.entities() {
            match e.geometry {
                Geometry::Point { at } => {
                    see(at.x);
                    see(at.y);
                }
                Geometry::Circle { radius, .. } => see(radius),
                Geometry::Ellipse {
                    radius_x, radius_y, ..
                }
                | Geometry::EllipseArc {
                    radius_x, radius_y, ..
                } => {
                    see(radius_x);
                    see(radius_y);
                }
                _ => {}
            }
        }
        for (_, c) in self.constraints() {
            // Angles are radians and never near a length range.
            if !matches!(c.kind, ConstraintKind::Angle { .. })
                && let Some(v) = c.kind.value()
            {
                see(v);
            }
        }
        most
    }
}
