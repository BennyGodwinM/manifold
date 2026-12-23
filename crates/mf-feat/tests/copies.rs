//! Rigid and mirrored copies of bodies keep what a copy must keep.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::mem::discriminant;

use mf_geom::{Curve2, NurbsCurve2};
use mf_math::{DVec2, DVec3, Frame, Interval, Tol, Transform};
use mf_ops::blend::BlendOptions;
use mf_ops::sweep::{Profile, ProfileCurve, extrude};
use mf_ops::{BooleanOptions, fillet_edges, mass_properties, primitives, subtract, union};
use mf_topo::{Body, reflection};

fn tol() -> Tol {
    Tol::default()
}

fn at(x: f64, y: f64, z: f64) -> Frame {
    Frame {
        origin: DVec3::new(x, y, z),
        ..Frame::world()
    }
}

/// An extrusion with a spline side, so that a NURBS surface is copied.
fn spline_prism() -> Body {
    let points = [(10.0, 0.0), (8.0, 9.0), (2.0, 7.0), (0.0, 0.0)].map(|(x, y)| DVec2::new(x, y));
    let spline = NurbsCurve2::new(
        3,
        vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        points.to_vec(),
        None,
    )
    .unwrap();
    let outer = vec![
        ProfileCurve::segment(points[3], points[0], 1).unwrap(),
        ProfileCurve::new(Curve2::Nurbs(spline), Interval { lo: 0.0, hi: 1.0 }, 2),
    ];
    let profile = Profile {
        outer,
        holes: Vec::new(),
    };
    extrude(&profile, Frame::world(), 0.0, 4.0, None, 0.0, &tol()).unwrap()
}

fn bodies() -> Vec<(&'static str, Body)> {
    let t = tol();
    let block = primitives::block(at(1.0, 2.0, 3.0), 10.0, 8.0, 6.0, &t)
        .unwrap()
        .with_feature(1);
    let edge = block.edge_ids().next().unwrap();
    let filleted = fillet_edges(&block, &[edge], 1.5, &t, &BlendOptions::default()).unwrap();
    let cylinder = primitives::cylinder(at(5.0, 6.0, 1.0), 2.0, 12.0, &t)
        .unwrap()
        .with_feature(2);
    let options = BooleanOptions::default();
    let joined = union(&block, &cylinder, &t, &options).unwrap();
    let drilled = subtract(&block, &cylinder, &t, &options).unwrap();
    vec![
        ("block", block),
        ("filleted", filleted),
        ("union", joined),
        ("difference", drilled),
        ("spline", spline_prism()),
        (
            "cylinder",
            primitives::cylinder(at(1.0, 0.0, 0.0), 3.0, 7.0, &t).unwrap(),
        ),
        (
            "cone",
            primitives::cone(at(0.0, 2.0, 0.0), 4.0, 1.0, 5.0, &t).unwrap(),
        ),
        (
            "sphere",
            primitives::sphere(at(0.0, 0.0, 3.0), 4.0, &t).unwrap(),
        ),
        (
            "torus",
            primitives::torus(at(2.0, 2.0, 2.0), 8.0, 2.0, &t).unwrap(),
        ),
        (
            "prism",
            primitives::prism(
                at(1.0, 1.0, 1.0),
                &[DVec2::ZERO, DVec2::new(6.0, 0.0), DVec2::new(2.0, 5.0)],
                3.0,
                &t,
            )
            .unwrap(),
        ),
    ]
}

/// `copy` is the image of `body` under `map`.
#[track_caller]
fn same(name: &str, body: &Body, copy: &Body, map: &Transform) {
    let t = tol();
    assert!(copy.check(&t).is_empty(), "{name}: {:?}", copy.check(&t));
    let a = mass_properties(body, 1e-12).unwrap();
    let b = mass_properties(copy, 1e-12).unwrap();
    assert!(b.volume > 0.0, "{name}");
    assert!((a.volume - b.volume).abs() <= 1e-9 * a.volume, "{name}");
    assert!((a.area - b.area).abs() <= 1e-9 * a.area, "{name}");
    let centroid = map.point(a.centroid);
    assert!(
        centroid.distance(b.centroid) <= 1e-9 * a.volume.cbrt().max(1.0),
        "{name}: {centroid} {}",
        b.centroid
    );
    for (f, g) in body.face_ids().zip(copy.face_ids()) {
        let (f, g) = (body.face(f).unwrap(), copy.face(g).unwrap());
        assert_eq!(discriminant(&f.surface), discriminant(&g.surface), "{name}");
        assert_eq!(f.name, g.name, "{name}");
    }
}

#[test]
fn moved_and_mirrored_copies() {
    let t = tol();
    let turn = Transform::rotation(DVec3::new(1.0, 2.0, 3.0), 0.7)
        .unwrap()
        .then(&Transform::translation(DVec3::new(11.0, -4.0, 2.5)));
    let (point, normal) = (DVec3::new(2.0, -1.0, 4.0), DVec3::new(0.3, 1.0, -0.6));
    for (name, body) in bodies() {
        let moved = body.transformed(&turn, &t).unwrap();
        same(name, &body, &moved, &turn);
        for n in [DVec3::X, DVec3::Z, normal] {
            let map = reflection(point, n, &t).unwrap();
            let image = body.mirrored(point, n, &t).unwrap();
            same(name, &body, &image, &map);
            // Twice is the original.
            let back = image.mirrored(point, n, &t).unwrap();
            same(name, &body, &back, &Transform::IDENTITY);
            assert_eq!(back.vertex_ids().len(), body.vertex_ids().len());
            for (a, b) in body.vertex_ids().zip(back.vertex_ids()) {
                let (a, b) = (body.vertex(a).unwrap(), back.vertex(b).unwrap());
                assert!(a.point.distance(b.point) < 1e-9, "{name}");
            }
        }
    }
}
