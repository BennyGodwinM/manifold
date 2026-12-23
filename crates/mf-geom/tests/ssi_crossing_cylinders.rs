//! Equal cylinders with crossing axes meet in two ellipses, given exactly as
//! four halves between the points where the surfaces touch.
#![allow(clippy::unwrap_used)]

use mf_geom::{Curve3, Cylinder, ParamCurve, ParamSurface, SolveOptions, Surface, surface_surface};
use mf_math::{DVec3, Frame, Interval, Tol};

#[test]
fn four_half_ellipses() {
    let tol = Tol::default();
    let cylinder = |z: DVec3| {
        let frame = Frame::from_origin_zx(DVec3::ZERO, z, DVec3::Y, &tol).unwrap();
        Surface::Cylinder(Cylinder::new(frame, 3.0).unwrap())
    };
    let window = (
        Interval::new(0.0, std::f64::consts::TAU),
        Interval::new(-20.0, 20.0),
    );
    for axis in [DVec3::Z, DVec3::new(0.6, 0.0, -0.8)] {
        let (a, b) = (cylinder(DVec3::X), cylinder(axis));
        let found =
            surface_surface(&a, window, &b, window, &tol, &SolveOptions::default()).unwrap();
        // No piece runs through a crossing; the seams may cut pieces further.
        assert!(found.curves.len() >= 4);
        for c in &found.curves {
            assert!(matches!(c.curve, Curve3::Ellipse(_)) && !c.tangent);
            for i in 0..=8 {
                let p = c.curve.eval(c.range.lerp(f64::from(i) / 8.0));
                for s in [&a, &b] {
                    let foot = s.closest_point(p, &tol);
                    assert!(s.eval(foot.u, foot.v).distance(p) < 1e-9);
                }
            }
            for i in 1..8 {
                let p = c.curve.eval(c.range.lerp(f64::from(i) / 8.0));
                assert!(p.distance(DVec3::Y * 3.0) > 0.1 && p.distance(DVec3::Y * -3.0) > 0.1);
            }
        }
    }
}
