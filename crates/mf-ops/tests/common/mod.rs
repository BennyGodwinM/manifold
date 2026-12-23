//! Shared random shapes and placements.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use mf_math::{DQuat, DVec2, DVec3, Frame, Tol};
use mf_ops::primitives;
use mf_topo::Body;
use proptest::prelude::*;

pub fn tol() -> Tol {
    Tol::default()
}

pub fn frames() -> impl Strategy<Value = Frame> {
    (
        prop::array::uniform3(-500.0f64..500.0),
        prop::array::uniform4(-1.0f64..1.0),
    )
        .prop_map(|(o, q)| {
            let q = DQuat::from_xyzw(q[0], q[1], q[2], q[3]);
            let q = if q.length() > 0.1 {
                q.normalize()
            } else {
                DQuat::IDENTITY
            };
            let x = (q * DVec3::X).normalize();
            let y0 = q * DVec3::Y;
            let y = (y0 - x * y0.dot(x)).normalize();
            Frame {
                origin: DVec3::from_array(o),
                x,
                y,
                z: x.cross(y),
            }
        })
}

pub fn sizes() -> impl Strategy<Value = f64> {
    0.5f64..80.0
}

/// An L-shaped section: a `a x t` foot and a `t x b` leg.
pub fn ell(a: f64, b: f64, t: f64) -> [DVec2; 6] {
    [
        DVec2::ZERO,
        DVec2::new(a, 0.0),
        DVec2::new(a, t),
        DVec2::new(t, t),
        DVec2::new(t, b),
        DVec2::new(0.0, b),
    ]
}

/// One of every primitive, in the given frame.
pub fn all(f: Frame) -> Vec<(&'static str, Body)> {
    let t = tol();
    vec![
        ("block", primitives::block(f, 2.0, 3.0, 4.0, &t).unwrap()),
        ("cylinder", primitives::cylinder(f, 2.0, 5.0, &t).unwrap()),
        ("frustum", primitives::cone(f, 3.0, 1.0, 4.0, &t).unwrap()),
        ("cone", primitives::cone(f, 3.0, 0.0, 4.0, &t).unwrap()),
        (
            "inverted cone",
            primitives::cone(f, 0.0, 3.0, 4.0, &t).unwrap(),
        ),
        ("sphere", primitives::sphere(f, 2.5, &t).unwrap()),
        ("torus", primitives::torus(f, 5.0, 1.5, &t).unwrap()),
        (
            "prism",
            primitives::prism(f, &ell(4.0, 5.0, 1.0), 2.0, &t).unwrap(),
        ),
    ]
}
