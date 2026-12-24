//! Extrusion against closed forms.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod sweep_common;

use std::f64::consts::{PI, TAU};

use mf_geom::Surface;
use mf_math::DVec3;
use mf_ops::Cause;
use mf_ops::OpsError;
use mf_ops::sweep::{Profile, ProfileCurve, extrude};
use mf_topo::{Body, Role};
use sweep_common::*;

fn kinds(b: &Body) -> [usize; 4] {
    let mut n = [0; 4];
    for f in b.face_ids() {
        n[match b.face(f).unwrap().surface {
            Surface::Plane(_) => 0,
            Surface::Cylinder(_) => 1,
            Surface::Cone(_) => 2,
            _ => 3,
        }] += 1;
    }
    n
}

#[test]
fn polygons_and_holes() {
    let (block, volume, _) = check_prism(&polygon(&rect(0.0, 0.0, 4.0, 3.0)), 0.0, 5.0);
    close("block", volume, 60.0, 1e-12);
    assert_eq!(kinds(&block), [6, 0, 0, 0]);
    assert_eq!(count(&block, Role::Side), 4);
    assert_eq!(count(&block, Role::StartCap), 1);

    let ell = [(0., 0.), (6., 0.), (6., 2.), (2., 2.), (2., 5.), (0., 5.)];
    let ell: Vec<_> = ell.iter().map(|&(x, y)| v(x, y)).collect();
    check_prism(&polygon(&ell), 0.0, 2.5);

    let mut holed = polygon(&rect(0.0, 0.0, 10.0, 8.0));
    holed.holes.push(circle(v(3.0, 4.0), 1.5, 10));
    let (b, got, want) = check_prism(&holed, 0.0, 3.0);
    close("holed", want, (80.0 - PI * 2.25) * 3.0, 1e-10);
    println!("holed block: {got} vs {want}: {:e}", (got - want) / want);
    assert_eq!(kinds(&b), [6, 1, 0, 0]);
    holed.holes.push(chain(&rect(6.0, 2.0, 8.0, 6.0), 20));
    check_prism(&holed, 0.0, 3.0);
}

#[test]
fn arcs_circles_ellipses_and_splines() {
    let (b, ..) = check_prism(&slot(5.0, 2.0), 0.0, 4.0);
    assert_eq!(kinds(&b), [4, 2, 0, 0]);
    let disc = Profile {
        outer: circle(v(1.0, 2.0), 3.0, 7),
        holes: Vec::new(),
    };
    let (b, volume, _) = check_prism(&disc, 0.0, 4.0);
    close("cylinder", volume, PI * 36.0, 1e-12);
    assert_eq!(kinds(&b), [2, 1, 0, 0]);

    let e = Profile {
        outer: ellipse(v(1.0, 1.0), 5.0, 2.0, 0.4, 3),
        holes: Vec::new(),
    };
    let (b, volume, _) = check_prism(&e, -1.0, 2.0);
    close("ellipse", volume, PI * 10.0 * 3.0, 1e-9);
    assert_eq!(kinds(&b), [2, 0, 0, 1]);

    let s = Profile {
        outer: spline(v(2.0, -1.0), 4.0, 5),
        holes: vec![spline(v(2.0, -1.0), 1.5, 6)],
    };
    let (_, got, want) = check_prism(&s, 0.0, 2.0);
    println!("spline ring: {got} vs {want}: {:e}", (got - want) / want);
}

#[test]
fn extents_and_reversed_input() {
    let p = slot(3.0, 1.0);
    check_prism(&p, -2.0, 2.0);
    check_prism(&p, 3.0, 7.5);
    check_prism(&p, -9.0, -4.0);
    // A clockwise outer loop is turned round.
    let mut cw = polygon(&[v(0.0, 0.0), v(0.0, 2.0), v(3.0, 2.0), v(3.0, 0.0)]);
    check_prism(&cw, 0.0, 1.0);
    cw.holes.push(circle(v(1.0, 1.0), 0.5, 9));
    check_prism(&cw, 0.0, 1.0);
}

#[test]
fn oblique_direction_keeps_the_normal_height() {
    let f = tilted();
    let d = f.z + f.x * 0.5 - f.y * 0.25;
    let mut curved = slot(4.0, 1.5);
    curved.holes.push(circle(v(2.0, 0.0), 0.5, 9));
    for p in [polygon(&rect(0.0, 0.0, 4.0, 3.0)), curved] {
        // Either sense of the direction means the same.
        for d in [d, -d] {
            let b = extrude(&p, f, 1.0, 3.0, Some(d), 0.0, &tol()).unwrap();
            let m = mass(&b);
            let r = region(&p);
            close("volume", m.volume, 2.0 * r.area, 1e-9);
            let base = f.point_to_world(DVec3::new(r.mx / r.area, r.my / r.area, 0.0));
            let c = base + (f.z + f.x * 0.5 - f.y * 0.25) * 2.0;
            assert!(m.centroid.distance(c) < 1e-9 * c.length(), "{}", m.centroid);
        }
    }
    let flat = extrude(&slot(1.0, 1.0), f, 0.0, 1.0, Some(f.x), 0.0, &tol());
    assert!(matches!(flat, Err(OpsError::InvalidInput { .. })));
}

#[test]
fn draft_makes_frusta() {
    let f = tilted();
    let (s, h, angle) = (10.0, 4.0, 0.2_f64);
    let square = polygon(&rect(0.0, 0.0, s, s));
    let b = extrude(&square, f, 0.0, h, None, angle, &tol()).unwrap();
    let t = s - 2.0 * h * angle.tan();
    let want = h / 3.0 * (s * s + t * t + s * t);
    let got = mass(&b).volume;
    close("pyramid", got, want, 1e-9);
    println!("drafted square: {got} vs {want}: {:e}", (got - want) / want);

    let r = 5.0;
    let disc = Profile {
        outer: circle(v(0.0, 0.0), r, 1),
        holes: Vec::new(),
    };
    for angle in [0.3_f64, -0.3] {
        let b = extrude(&disc, f, 0.0, h, None, angle, &tol()).unwrap();
        let t = r - h * angle.tan();
        close(
            "cone",
            mass(&b).volume,
            PI * h / 3.0 * (r * r + r * t + t * t),
            1e-9,
        );
        assert_eq!(kinds(&b), [2, 0, 1, 0]);
    }
    // Both sides of the neutral plane.
    let b = extrude(&disc, f, -h, h, None, 0.1, &tol()).unwrap();
    let (a, z) = (r + h * 0.1_f64.tan(), r - h * 0.1_f64.tan());
    close(
        "two sided",
        mass(&b).volume,
        TAU * h / 3.0 * (a * a + a * z + z * z),
        1e-9,
    );

    // A slot with a hole: tangent junctions give planes and cones.
    let mut p = slot(6.0, 2.0);
    p.holes.push(circle(v(3.0, 0.0), 0.5, 9));
    let (l, r, k) = (6.0, 2.0, 0.15_f64);
    let b = extrude(&p, f, 0.0, 3.0, None, k, &tol()).unwrap();
    assert_eq!(kinds(&b), [4, 0, 3, 0]);
    // Simpson is exact for the quadratic section area.
    let area = |z: f64| {
        let d = z * k.tan();
        2.0 * l * (r - d) + PI * (r - d).powi(2) - PI * (0.5 + d).powi(2)
    };
    close(
        "slot",
        mass(&b).volume,
        0.5 * (area(0.0) + 4.0 * area(1.5) + area(3.0)),
        1e-9,
    );
}

#[test]
fn draft_errors() {
    let f = tilted();
    let t = tol();
    let square = polygon(&rect(0.0, 0.0, 2.0, 2.0));
    let disc = Profile {
        outer: circle(v(0.0, 0.0), 1.0, 1),
        holes: Vec::new(),
    };
    for p in [&square, &disc] {
        let e = extrude(p, f, 0.0, 10.0, None, 0.5, &t).unwrap_err();
        assert!(
            matches!(
                Cause::ops(&e).code(),
                "ops.draft.collapses_curve" | "ops.profile.no_area" | "ops.profile.curves_cross"
            ),
            "{e}"
        );
    }
    let e = Profile {
        outer: ellipse(v(0.0, 0.0), 2.0, 1.0, 0.0, 1),
        holes: Vec::new(),
    };
    assert!(matches!(
        extrude(&e, f, 0.0, 1.0, None, 0.1, &t),
        Err(OpsError::Unsupported { .. })
    ));
    // Half disc: sharp corners on an arc.
    let half = Profile {
        outer: vec![
            arc(v(0.0, 0.0), 2.0, 0.0, PI, 1),
            ProfileCurve::segment(v(-2.0, 0.0), v(2.0, 0.0), 2).unwrap(),
        ],
        holes: Vec::new(),
    };
    check_prism(&half, 0.0, 1.0);
    assert!(matches!(
        extrude(&half, f, 0.0, 1.0, None, 0.1, &t),
        Err(OpsError::Unsupported { .. })
    ));
}

#[test]
fn bad_profiles_are_errors() {
    let f = tilted();
    let t = tol();
    let reject = |p: &Profile, word: &str| {
        let e = extrude(p, f, 0.0, 1.0, None, 0.0, &t).unwrap_err();
        assert!(e.to_string().contains(word), "{word}: {e}");
    };
    let square = rect(0.0, 0.0, 4.0, 4.0);
    reject(&Profile::default(), "empty");
    let mut open = polygon(&square);
    open.outer.pop();
    reject(&open, "not closed");
    reject(
        &polygon(&[v(0.0, 0.0), v(2.0, 2.0), v(2.0, 0.0), v(0.0, 1.0)]),
        "cross",
    );
    let with = |holes: Vec<Vec<ProfileCurve>>| Profile {
        outer: chain(&square, 1),
        holes,
    };
    reject(&with(vec![circle(v(4.0, 2.0), 1.0, 9)]), "cross");
    reject(&with(vec![circle(v(3.0, 2.0), 1.0, 9)]), "cross");
    reject(&with(vec![circle(v(9.0, 2.0), 1.0, 9)]), "not inside");
    reject(
        &with(vec![
            circle(v(2.0, 2.0), 1.5, 9),
            circle(v(2.0, 2.0), 0.5, 8),
        ]),
        "inside hole",
    );
    let mut zero = polygon(&square);
    zero.outer[0].range = mf_math::Interval::new(0.0, 0.0);
    reject(&zero, "range");
    let p = polygon(&square);
    assert!(extrude(&p, f, 1.0, 1.0, None, 0.0, &t).is_err());
    assert!(extrude(&p, f, 0.0, f64::NAN, None, 0.0, &t).is_err());
    assert!(extrude(&p, f, 0.0, 1.0, Some(DVec3::ZERO), 0.0, &t).is_err());
}
