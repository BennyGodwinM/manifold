//! Topology of every primitive over random sizes and placements, and input
//! validation.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::f64::consts::TAU;

use common::*;
use mf_math::{DVec2, DVec3, Frame, Tol};
use mf_ops::{OpsError, edge_length, primitives};
use mf_topo::{Body, BodyKind, EdgeId, ShellId};
use proptest::prelude::*;

/// Valid, one outer shell, and the given `(V, E, F, L)` and genus.
fn expect(b: &Body, counts: (usize, usize, usize, usize), genus: u32) {
    assert_eq!(b.check(&tol()), vec![]);
    assert_eq!(b.kind(), BodyKind::Solid);
    assert_eq!(b.shell_ids().len(), 1);
    let s = ShellId(0);
    assert!(!b.shell(s).unwrap().void);
    assert_eq!(b.shell_counts(s), counts);
    assert_eq!(b.shell_euler(s), 2 - 2 * i64::from(genus));
    assert_eq!(b.shell_genus(s), Some(genus));
    for f in b.face_ids() {
        assert!(b.face(f).unwrap().name.is_some());
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn block(f in frames(), a in sizes(), b in sizes(), c in sizes()) {
        expect(&primitives::block(f, a, b, c, &tol()).unwrap(), (8, 12, 6, 6), 0);
    }

    #[test]
    fn cylinder(f in frames(), r in sizes(), h in sizes()) {
        expect(&primitives::cylinder(f, r, h, &tol()).unwrap(), (2, 3, 3, 3), 0);
    }

    #[test]
    fn frustum(f in frames(), r in sizes(), s in sizes(), h in sizes()) {
        prop_assume!((r - s).abs() > 1e-3);
        expect(&primitives::cone(f, r, s, h, &tol()).unwrap(), (2, 3, 3, 3), 0);
    }

    #[test]
    fn pointed_cone(f in frames(), r in sizes(), h in sizes()) {
        expect(&primitives::cone(f, r, 0.0, h, &tol()).unwrap(), (2, 2, 2, 2), 0);
    }

    #[test]
    fn cone_on_its_point(f in frames(), r in sizes(), h in sizes()) {
        expect(&primitives::cone(f, 0.0, r, h, &tol()).unwrap(), (2, 2, 2, 2), 0);
    }

    #[test]
    fn flat_and_needle_cones(f in frames(), big in 100.0f64..1000.0, small in 0.01f64..0.1) {
        expect(&primitives::cone(f, big, 0.0, small, &tol()).unwrap(), (2, 2, 2, 2), 0);
        expect(&primitives::cone(f, 0.0, small, big, &tol()).unwrap(), (2, 2, 2, 2), 0);
    }

    #[test]
    fn sphere(f in frames(), r in sizes()) {
        expect(&primitives::sphere(f, r, &tol()).unwrap(), (2, 1, 1, 1), 0);
    }

    #[test]
    fn torus(f in frames(), major in 2.0f64..80.0, ratio in 0.01f64..0.95) {
        expect(&primitives::torus(f, major, major * ratio, &tol()).unwrap(), (1, 2, 1, 1), 1);
    }

    #[test]
    fn ell_prism(f in frames(), a in 2.0f64..50.0, b in 2.0f64..50.0, h in sizes()) {
        let p = primitives::prism(f, &ell(a, b, 1.0), h, &tol()).unwrap();
        expect(&p, (12, 18, 8, 8), 0);
    }

    #[test]
    fn star_prism_either_winding(
        f in frames(),
        radii in prop::collection::vec(1.0f64..20.0, 3..24),
        h in sizes(),
        backwards in any::<bool>(),
    ) {
        // Vertices at increasing angles about the origin never cross.
        let n = radii.len();
        let mut p: Vec<DVec2> = radii
            .iter()
            .enumerate()
            .map(|(i, &r)| DVec2::from_angle(TAU * i as f64 / n as f64) * r)
            .collect();
        if n == 3 {
            p = vec![DVec2::ZERO, DVec2::new(radii[0], 0.0), DVec2::new(0.0, radii[1])];
        }
        if backwards {
            p.reverse();
        }
        match primitives::prism(f, &p, h, &tol()) {
            Ok(body) => expect(&body, (2 * n, 3 * n, n + 2, n + 2), 0),
            // A long chord can pass through the centre onto another vertex.
            Err(e) => prop_assert!(matches!(e, OpsError::InvalidInput { .. }), "{e}"),
        }
    }
}

#[test]
fn one_of_each_is_valid_far_from_the_origin() {
    let mut f = Frame::world();
    f.origin = DVec3::new(1e5, -2e5, 3e5);
    for (name, b) in all(f) {
        assert_eq!(b.check(&tol()), vec![], "{name}");
    }
}

#[test]
fn construction_is_deterministic() {
    let text =
        || serde_json::to_string(&all(Frame::world()).iter().map(|x| &x.1).collect::<Vec<_>>());
    assert_eq!(text().unwrap(), text().unwrap());
}

#[test]
fn equal_radii_make_a_cylinder() {
    let b = primitives::cone(Frame::world(), 2.0, 2.0, 1.0, &tol()).unwrap();
    assert_eq!(
        b,
        primitives::cylinder(Frame::world(), 2.0, 1.0, &tol()).unwrap()
    );
}

#[test]
fn edge_lengths() {
    let b = primitives::cylinder(Frame::world(), 2.0, 5.0, &tol()).unwrap();
    let mut got: Vec<f64> = b
        .edge_ids()
        .map(|e| edge_length(&b, e, &tol()).unwrap())
        .collect();
    got.sort_by(f64::total_cmp);
    let want = [5.0, 2.0 * TAU, 2.0 * TAU];
    assert!(got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-12));
    assert!(edge_length(&b, EdgeId(99), &tol()).is_err());
}

macro_rules! rejected {
    ($name:ident, $call:expr) => {
        #[test]
        fn $name() {
            let f = Frame::world();
            let t = tol();
            let r: Result<Body, OpsError> = $call(f, &t);
            assert!(matches!(r, Err(OpsError::InvalidInput { .. })), "{r:?}");
        }
    };
}

use primitives as p;

rejected!(block_zero_width, |f, t| p::block(f, 0.0, 1.0, 1.0, t));
rejected!(block_negative_depth, |f, t| p::block(f, 1.0, -1.0, 1.0, t));
rejected!(block_below_tolerance, |f, t| p::block(f, 1.0, 1.0, 1e-6, t));
rejected!(block_nan, |f, t| p::block(f, f64::NAN, 1.0, 1.0, t));
rejected!(cylinder_zero_radius, |f, t| p::cylinder(f, 0.0, 1.0, t));
rejected!(cylinder_infinite_height, |f, t| p::cylinder(
    f,
    1.0,
    f64::INFINITY,
    t
));
rejected!(cone_two_apexes, |f, t| p::cone(f, 0.0, 0.0, 1.0, t));
rejected!(cone_negative_radius, |f, t| p::cone(f, -1.0, 1.0, 1.0, t));
rejected!(cone_tiny_radius, |f, t| p::cone(f, 1e-7, 1.0, 1.0, t));
rejected!(cone_zero_height, |f, t| p::cone(f, 2.0, 1.0, 0.0, t));
rejected!(sphere_negative, |f, t| p::sphere(f, -1.0, t));
rejected!(torus_spindle, |f, t| p::torus(f, 1.0, 2.0, t));
rejected!(torus_horn, |f, t| p::torus(f, 1.0, 1.0, t));
rejected!(torus_zero_tube, |f, t| p::torus(f, 1.0, 0.0, t));
rejected!(skewed_frame, |mut f: Frame, t| {
    f.x = DVec3::new(1.0, 0.1, 0.0);
    p::sphere(f, 1.0, t)
});
rejected!(left_handed_frame, |mut f: Frame, t| {
    f.z = -f.z;
    p::block(f, 1.0, 1.0, 1.0, t)
});
rejected!(non_finite_frame, |mut f: Frame, t| {
    f.origin.x = f64::NAN;
    p::cylinder(f, 1.0, 1.0, t)
});
rejected!(bad_tolerance, |f, _t| p::sphere(
    f,
    1.0,
    &Tol::new(0.0, 0.0)
));

fn poly(f: Frame, t: &Tol, points: &[[f64; 2]]) -> Result<Body, OpsError> {
    let v: Vec<DVec2> = points.iter().map(|&q| DVec2::from_array(q)).collect();
    p::prism(f, &v, 1.0, t)
}

rejected!(polygon_two_points, |f, t| poly(f, t, &[[0., 0.], [1., 0.]]));
rejected!(polygon_bow_tie, |f, t| poly(
    f,
    t,
    &[[0., 0.], [2., 2.], [2., 0.], [0., 2.]]
));
rejected!(polygon_repeated_point, |f, t| poly(
    f,
    t,
    &[[0., 0.], [1., 0.], [1., 0.], [0., 1.]]
));
rejected!(polygon_collinear, |f, t| poly(
    f,
    t,
    &[[0., 0.], [1., 0.], [2., 0.]]
));
rejected!(polygon_spike, |f, t| poly(
    f,
    t,
    &[[0., 0.], [3., 0.], [1., 0.], [1., 1.]]
));
rejected!(polygon_touching_vertex, |f, t| poly(
    f,
    t,
    &[[0., 0.], [4., 0.], [4., 4.], [2., 0.], [0., 4.]]
));
rejected!(polygon_nan, |f, t| poly(
    f,
    t,
    &[[0., 0.], [f64::NAN, 0.], [0., 1.]]
));
rejected!(polygon_too_long, |f, t| p::prism(
    f,
    &vec![DVec2::ZERO; p::MAX_POLYGON + 1],
    1.0,
    t
));
rejected!(prism_flat, |f, t| p::prism(f, &ell(2.0, 2.0, 1.0), 0.0, t));

#[test]
fn straight_vertices_are_allowed() {
    let square = [[0., 0.], [1., 0.], [2., 0.], [2., 2.], [0., 2.]];
    let b = poly(Frame::world(), &tol(), &square).unwrap();
    assert_eq!(b.check(&tol()), vec![]);
}

#[test]
fn errors_say_which_operation() {
    let e = p::torus(Frame::world(), 1.0, 3.0, &tol()).unwrap_err();
    assert!(e.to_string().starts_with("torus: "), "{e}");
}

#[test]
fn a_prism_with_thousands_of_sides() {
    let n = 2000;
    let p: Vec<DVec2> = (0..n)
        .map(|i| DVec2::from_angle(TAU * f64::from(i) / f64::from(n)) * 500.0)
        .collect();
    let b = p::prism(Frame::world(), &p, 10.0, &tol()).unwrap();
    assert_eq!(b.face_ids().len(), 2002);
}
