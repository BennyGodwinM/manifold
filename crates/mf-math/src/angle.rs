//! Angle normalisation and direction helpers.

use std::f64::consts::{PI, TAU};

use glam::DVec3;

/// Wraps an angle into `[0, 2π)`.
pub fn normalize_positive(a: f64) -> f64 {
    let r = a.rem_euclid(TAU);
    // rem_euclid may round a tiny negative input up to TAU itself.
    if r >= TAU { 0.0 } else { r }
}

/// Wraps an angle into `(-π, π]`.
pub fn normalize_signed(a: f64) -> f64 {
    let r = normalize_positive(a);
    if r > PI { r - TAU } else { r }
}

/// Unit vector along `v`, safe against overflow and underflow.
/// `None` for a zero or non-finite vector.
pub(crate) fn unit_scaled(v: DVec3) -> Option<DVec3> {
    let m = v.abs().max_element();
    if !v.is_finite() || m == 0.0 {
        return None;
    }
    // Divide per component: 1/m would overflow for subnormal m.
    Some(DVec3::new(v.x / m, v.y / m, v.z / m).normalize())
}

/// Angle in `(-π, π]` that rotates `a` onto `b` counterclockwise about `axis`,
/// measured between their projections on the plane normal to `axis`.
/// Returns zero if the axis or either projection vanishes.
pub fn signed_angle(a: DVec3, b: DVec3, axis: DVec3) -> f64 {
    let (Some(a), Some(b), Some(n)) = (unit_scaled(a), unit_scaled(b), unit_scaled(axis)) else {
        return 0.0;
    };
    let pa = a - n * a.dot(n);
    let pb = b - n * b.dot(n);
    let r = pa.cross(pb).dot(n).atan2(pa.dot(pb));
    if r <= -PI { PI } else { r }
}

/// A unit vector perpendicular to `v`, chosen deterministically: the world
/// axis least aligned with `v` (ties prefer X, then Y) projected onto the plane
/// normal to `v`. `None` for a zero or non-finite vector.
pub fn any_perpendicular(v: DVec3) -> Option<DVec3> {
    let n = unit_scaled(v)?;
    let a = n.abs();
    let axis = if a.x <= a.y && a.x <= a.z {
        DVec3::X
    } else if a.y <= a.z {
        DVec3::Y
    } else {
        DVec3::Z
    };
    unit_scaled(axis - n * axis.dot(n))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use approx::assert_abs_diff_eq;
    use proptest::prelude::*;
    use std::f64::consts::FRAC_PI_2;

    #[test]
    fn normalisation_edges() {
        assert_eq!(normalize_positive(TAU), 0.0);
        assert_eq!(normalize_positive(-1e-300), 0.0);
        assert_eq!(normalize_signed(PI), PI);
        assert_eq!(normalize_signed(-PI), PI);
        assert_abs_diff_eq!(normalize_signed(3.0 * FRAC_PI_2), -FRAC_PI_2);
    }

    #[test]
    fn signed_angle_follows_axis() {
        let q = signed_angle(DVec3::X, DVec3::Y, DVec3::Z);
        assert_abs_diff_eq!(q, FRAC_PI_2);
        assert_abs_diff_eq!(signed_angle(DVec3::X, DVec3::Y, -DVec3::Z), -FRAC_PI_2);
        assert_eq!(signed_angle(DVec3::X, -DVec3::X, DVec3::Z), PI);
        assert_eq!(signed_angle(DVec3::Z, DVec3::X, DVec3::Z), 0.0);
    }

    #[test]
    fn perpendicular_of_axes() {
        assert_eq!(any_perpendicular(DVec3::Z), Some(DVec3::X));
        assert_eq!(any_perpendicular(DVec3::X), Some(DVec3::Y));
        assert_eq!(any_perpendicular(DVec3::ZERO), None);
        assert!(any_perpendicular(DVec3::new(0.0, 0.0, 5e-324)).is_some());
    }

    proptest! {
        #[test]
        fn ranges(a in -1e6f64..1e6) {
            let p = normalize_positive(a);
            let s = normalize_signed(a);
            prop_assert!((0.0..TAU).contains(&p));
            prop_assert!(s > -PI && s <= PI);
        }
    }
}
