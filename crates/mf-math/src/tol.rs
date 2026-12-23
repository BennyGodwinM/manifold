//! Modelling tolerances.

use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

use crate::angle::{normalize_signed, unit_scaled};

/// Linear and angular tolerances of a document.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Tol {
    /// Distance below which two points coincide, in millimetres.
    pub linear: f64,
    /// Angle below which two directions coincide, in radians.
    pub angular: f64,
}

impl Default for Tol {
    /// `linear = 1e-5` mm, `angular = 1e-11` rad.
    fn default() -> Self {
        Self {
            linear: 1e-5,
            angular: 1e-11,
        }
    }
}

impl Tol {
    /// Creates a tolerance pair.
    pub const fn new(linear: f64, angular: f64) -> Self {
        Self { linear, angular }
    }

    /// Whether two lengths are equal within [`Tol::linear`].
    pub fn eq_len(&self, a: f64, b: f64) -> bool {
        (a - b).abs() <= self.linear
    }

    /// Whether a length is zero within [`Tol::linear`].
    pub fn is_zero_len(&self, a: f64) -> bool {
        a.abs() <= self.linear
    }

    /// Whether two 3-D points are no further apart than [`Tol::linear`].
    pub fn eq_point(&self, a: DVec3, b: DVec3) -> bool {
        a.distance(b) <= self.linear
    }

    /// Whether two 2-D points are no further apart than [`Tol::linear`].
    pub fn eq_point2(&self, a: DVec2, b: DVec2) -> bool {
        a.distance(b) <= self.linear
    }

    /// Whether two directions are parallel or anti-parallel within
    /// [`Tol::angular`]. A zero or non-finite vector is never parallel.
    pub fn parallel(&self, a: DVec3, b: DVec3) -> bool {
        match (unit_scaled(a), unit_scaled(b)) {
            (Some(a), Some(b)) => a.cross(b).length().atan2(a.dot(b).abs()) <= self.angular,
            _ => false,
        }
    }

    /// Whether two directions are at right angles within [`Tol::angular`].
    /// A zero or non-finite vector is never perpendicular.
    pub fn perpendicular(&self, a: DVec3, b: DVec3) -> bool {
        match (unit_scaled(a), unit_scaled(b)) {
            (Some(a), Some(b)) => a.dot(b).abs().atan2(a.cross(b).length()) <= self.angular,
            _ => false,
        }
    }

    /// Whether two angles are equal modulo a full turn, within [`Tol::angular`].
    pub fn eq_angle(&self, a: f64, b: f64) -> bool {
        normalize_signed(a - b).abs() <= self.angular
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use std::f64::consts::{PI, TAU};

    #[test]
    fn default_values() {
        let t = Tol::default();
        assert_eq!((t.linear, t.angular), (1e-5, 1e-11));
    }

    #[test]
    fn lengths_and_points() {
        let t = Tol::new(0.1, 0.01);
        assert!(t.eq_len(1.0, 1.05) && !t.eq_len(1.0, 1.2));
        assert!(t.is_zero_len(-0.1) && !t.is_zero_len(0.11));
        assert!(t.eq_point(DVec3::ZERO, DVec3::new(0.05, 0.05, 0.05)));
        assert!(!t.eq_point2(DVec2::ZERO, DVec2::new(0.1, 0.1)));
    }

    #[test]
    fn parallel_and_perpendicular() {
        let t = Tol::default();
        assert!(t.parallel(DVec3::X * 1e200, DVec3::X * -1e-200));
        assert!(!t.parallel(DVec3::X, DVec3::new(1.0, 1e-9, 0.0)));
        assert!(t.perpendicular(DVec3::X, DVec3::Y * 5.0));
        assert!(!t.perpendicular(DVec3::X, DVec3::new(1e-9, 1.0, 0.0)));
        assert!(!t.parallel(DVec3::ZERO, DVec3::X));
        assert!(!t.perpendicular(DVec3::ZERO, DVec3::X));
    }

    #[test]
    fn angles_wrap() {
        let t = Tol::default();
        assert!(t.eq_angle(0.0, TAU));
        assert!(t.eq_angle(-PI, PI));
        assert!(!t.eq_angle(0.0, PI));
    }

    #[test]
    fn serde_round_trip() {
        let t = Tol::new(0.25, 0.5);
        let s = serde_json::to_string(&t).unwrap();
        assert_eq!(serde_json::from_str::<Tol>(&s).unwrap(), t);
    }
}
