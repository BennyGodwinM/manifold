//! The point abstraction shared by 2-D and 3-D geometry.

use std::fmt::Debug;
use std::ops::{Add, Div, Mul, Neg, Sub};

use mf_math::{Aabb2, Aabb3, DVec2, DVec3};
use serde::Serialize;
use serde::de::DeserializeOwned;

mod sealed {
    pub trait Sealed {}
    impl Sealed for mf_math::DVec2 {}
    impl Sealed for mf_math::DVec3 {}
}

/// A 2-D or 3-D point / vector (`DVec2` or `DVec3`). Sealed.
pub trait Point:
    sealed::Sealed
    + Copy
    + Debug
    + Default
    + PartialEq
    + Send
    + Sync
    + Add<Output = Self>
    + Sub<Output = Self>
    + Neg<Output = Self>
    + Mul<f64, Output = Self>
    + Div<f64, Output = Self>
    + Serialize
    + DeserializeOwned
    + 'static
{
    /// The bounding box type of this dimension.
    type Bounds: Copy + Debug + PartialEq;
    /// The zero vector.
    const ZERO: Self;
    /// Dot product.
    fn dot(self, o: Self) -> f64;
    /// Euclidean length.
    fn length(self) -> f64;
    /// Whether every coordinate is finite.
    fn is_finite(self) -> bool;
    /// Coordinates as three values (`z = 0` in 2-D).
    fn coords(self) -> [f64; 3];
    /// Number of coordinates.
    const DIM: usize;
    /// Signed cross product in 2-D (positive for a left turn); magnitude of the
    /// cross product in 3-D.
    fn turn(self, o: Self) -> f64;
    /// Bounding box of the points.
    fn bounds<I: IntoIterator<Item = Self>>(points: I) -> Self::Bounds;
    /// Unit vector, or `None` if zero or not finite.
    fn unit(self) -> Option<Self> {
        let l = self.length();
        (l > 0.0 && l.is_finite()).then(|| self / l)
    }
}

impl Point for DVec2 {
    type Bounds = Aabb2;
    const ZERO: Self = DVec2::ZERO;
    const DIM: usize = 2;
    fn dot(self, o: Self) -> f64 {
        DVec2::dot(self, o)
    }
    fn length(self) -> f64 {
        DVec2::length(self)
    }
    fn is_finite(self) -> bool {
        DVec2::is_finite(self)
    }
    fn coords(self) -> [f64; 3] {
        [self.x, self.y, 0.0]
    }
    fn turn(self, o: Self) -> f64 {
        self.perp_dot(o)
    }
    fn bounds<I: IntoIterator<Item = Self>>(points: I) -> Aabb2 {
        Aabb2::from_points(points)
    }
}

impl Point for DVec3 {
    type Bounds = Aabb3;
    const ZERO: Self = DVec3::ZERO;
    const DIM: usize = 3;
    fn dot(self, o: Self) -> f64 {
        DVec3::dot(self, o)
    }
    fn length(self) -> f64 {
        DVec3::length(self)
    }
    fn is_finite(self) -> bool {
        DVec3::is_finite(self)
    }
    fn coords(self) -> [f64; 3] {
        self.to_array()
    }
    fn turn(self, o: Self) -> f64 {
        self.cross(o).length()
    }
    fn bounds<I: IntoIterator<Item = Self>>(points: I) -> Aabb3 {
        Aabb3::from_points(points)
    }
}

/// Distance from `p` to the segment `a`-`b`.
pub(crate) fn segment_distance<P: Point>(p: P, a: P, b: P) -> f64 {
    let d = b - a;
    let l2 = d.dot(d);
    let s = if l2 > 0.0 {
        ((p - a).dot(d) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p - a - d * s).length()
}

/// Angle between two vectors in `[0, π]`; zero if either vanishes.
pub(crate) fn angle_between<P: Point>(a: P, b: P) -> f64 {
    match (a.unit(), b.unit()) {
        (Some(a), Some(b)) => a.turn(b).abs().atan2(a.dot(b)),
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_distance_clamps_to_the_ends() {
        let (a, b) = (DVec2::ZERO, DVec2::X);
        assert_eq!(segment_distance(DVec2::new(0.5, 2.0), a, b), 2.0);
        assert_eq!(segment_distance(DVec2::new(4.0, 4.0), a, b), 5.0);
        assert_eq!(segment_distance(DVec2::Y, a, a), 1.0);
    }

    #[test]
    fn angles_and_units() {
        let half = std::f64::consts::FRAC_PI_2;
        assert_eq!(angle_between(DVec3::X, DVec3::Y), half);
        assert_eq!(angle_between(DVec2::X, -DVec2::Y), half);
        assert_eq!(angle_between(DVec2::ZERO, DVec2::X), 0.0);
        assert_eq!(Point::unit(DVec3::ZERO), None);
    }
}
