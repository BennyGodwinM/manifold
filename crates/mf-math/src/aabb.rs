//! Axis-aligned bounding boxes.
//!
//! An empty box has `min > max` on every axis. Points with a NaN coordinate
//! are ignored when growing a box.

use glam::{DMat4, DVec2, DVec3};

macro_rules! aabb {
    ($(#[$doc:meta])* $name:ident, $vec:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct $name {
            /// Minimum corner.
            pub min: $vec,
            /// Maximum corner.
            pub max: $vec,
        }

        impl Default for $name {
            fn default() -> Self {
                Self::EMPTY
            }
        }

        impl $name {
            /// The empty box, identity of `union`.
            pub const EMPTY: Self = Self {
                min: $vec::INFINITY,
                max: $vec::NEG_INFINITY,
            };

            /// Smallest box holding all the points.
            pub fn from_points<I: IntoIterator<Item = $vec>>(points: I) -> Self {
                let mut b = Self::EMPTY;
                for p in points {
                    b.expand(p);
                }
                b
            }

            /// Whether the box holds no point.
            pub fn is_empty(&self) -> bool {
                !self.min.cmple(self.max).all()
            }

            /// Grows the box to include `p`.
            pub fn expand(&mut self, p: $vec) {
                if !p.is_nan() {
                    self.min = self.min.min(p);
                    self.max = self.max.max(p);
                }
            }

            /// Smallest box holding both.
            pub fn union(&self, o: &Self) -> Self {
                if self.is_empty() {
                    *o
                } else if o.is_empty() {
                    *self
                } else {
                    Self {
                        min: self.min.min(o.min),
                        max: self.max.max(o.max),
                    }
                }
            }

            /// Whether the boxes share at least one point (touching counts).
            pub fn intersects(&self, o: &Self) -> bool {
                !self.is_empty()
                    && !o.is_empty()
                    && self.min.cmple(o.max).all()
                    && o.min.cmple(self.max).all()
            }

            /// Whether `p` is inside or on the boundary.
            pub fn contains(&self, p: $vec) -> bool {
                self.min.cmple(p).all() && p.cmple(self.max).all()
            }

            /// Centre point; the origin for an empty box.
            pub fn center(&self) -> $vec {
                if self.is_empty() {
                    $vec::ZERO
                } else {
                    self.min * 0.5 + self.max * 0.5
                }
            }

            /// Vector from `min` to `max`; zero for an empty box.
            pub fn diagonal(&self) -> $vec {
                if self.is_empty() {
                    $vec::ZERO
                } else {
                    self.max - self.min
                }
            }

            /// Box widened by `d` on every side. A negative `d` shrinks it,
            /// possibly to empty. An empty box stays empty.
            pub fn inflate(&self, d: f64) -> Self {
                if self.is_empty() {
                    return Self::EMPTY;
                }
                let r = Self {
                    min: self.min - $vec::splat(d),
                    max: self.max + $vec::splat(d),
                };
                if r.is_empty() { Self::EMPTY } else { r }
            }
        }
    };
}

aabb!(
    /// Two-dimensional axis-aligned box.
    Aabb2,
    DVec2
);
aabb!(
    /// Three-dimensional axis-aligned box.
    Aabb3,
    DVec3
);

impl Aabb3 {
    /// The eight corners (meaningless for an empty box).
    pub fn corners(&self) -> [DVec3; 8] {
        std::array::from_fn(|i| {
            DVec3::new(
                if i & 1 == 0 { self.min.x } else { self.max.x },
                if i & 2 == 0 { self.min.y } else { self.max.y },
                if i & 4 == 0 { self.min.z } else { self.max.z },
            )
        })
    }

    /// Box around the image of this box under the affine matrix `m`.
    /// Projective matrices are not supported.
    pub fn transformed(&self, m: &DMat4) -> Self {
        if self.is_empty() {
            return Self::EMPTY;
        }
        Self::from_points(self.corners().into_iter().map(|p| m.transform_point3(p)))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use approx::assert_abs_diff_eq;
    use proptest::prelude::*;

    #[test]
    fn empty_box() {
        let e = Aabb3::EMPTY;
        assert!(e.is_empty());
        assert_eq!(e.center(), DVec3::ZERO);
        assert_eq!(e.diagonal(), DVec3::ZERO);
        assert!(e.inflate(1.0).is_empty());
        assert!(e.transformed(&DMat4::IDENTITY).is_empty());
        assert!(!e.intersects(&e));
        assert!(!e.contains(DVec3::ZERO));
    }

    #[test]
    fn build_and_query() {
        let b = Aabb3::from_points([DVec3::ZERO, DVec3::new(2.0, 4.0, 6.0)]);
        assert_eq!(b.center(), DVec3::new(1.0, 2.0, 3.0));
        assert_eq!(b.diagonal(), DVec3::new(2.0, 4.0, 6.0));
        assert!(b.contains(b.max) && !b.contains(DVec3::splat(-0.1)));
    }

    #[test]
    fn two_dimensional() {
        let a = Aabb2::from_points([DVec2::ZERO, DVec2::ONE]);
        let b = Aabb2::from_points([DVec2::ONE, DVec2::splat(2.0)]);
        assert!(a.intersects(&b));
        assert!(!a.intersects(&b.inflate(-0.1)));
        assert_eq!(a.union(&b).max, DVec2::splat(2.0));
        assert!(a.inflate(-1.0).is_empty());
    }

    #[test]
    fn nan_points_ignored() {
        let b = Aabb3::from_points([DVec3::ZERO, DVec3::new(f64::NAN, 1.0, 1.0)]);
        assert_eq!(b.max, DVec3::ZERO);
    }

    #[test]
    fn rotation_grows_box() {
        let b = Aabb3::from_points([DVec3::splat(-1.0), DVec3::ONE]);
        let r = b.transformed(&DMat4::from_rotation_z(std::f64::consts::FRAC_PI_4));
        assert_abs_diff_eq!(r.max.x, std::f64::consts::SQRT_2, epsilon = 1e-12);
    }

    proptest! {
        #[test]
        fn union_contains_points(v in proptest::collection::vec(prop::array::uniform3(-1e3f64..1e3), 2..20)) {
            let pts: Vec<DVec3> = v.iter().map(|a| DVec3::from_array(*a)).collect();
            let (a, b) = pts.split_at(pts.len() / 2);
            let u = Aabb3::from_points(a.iter().copied()).union(&Aabb3::from_points(b.iter().copied()));
            prop_assert!(pts.iter().all(|p| u.contains(*p)));
        }
    }
}
