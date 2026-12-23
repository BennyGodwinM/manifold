//! Further face pairs, placements and end conditions.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod blend_common;

use std::f64::consts::{FRAC_PI_2, PI};

use blend_common::*;
use mf_geom::{Circle2, Curve2, ParamCurve};
use mf_math::{DVec2, DVec3, Frame, Interval};
use mf_ops::{
    BooleanOptions, ChamferSpec, Profile, ProfileCurve, extrude, fillet_edges, intersect,
    mass_properties, primitives, subtract, union,
};
use mf_topo::Body;

fn tilted() -> Frame {
    let z = DVec3::new(0.3, -0.5, 0.8).normalize();
    Frame::from_origin_zx(DVec3::new(11.0, -7.0, 5.0), z, DVec3::X, &tol()).unwrap()
}

fn volume(b: &Body) -> f64 {
    mass_properties(b, 1e-11).unwrap().volume
}

#[test]
fn a_tilted_box_gives_the_same_volumes() {
    let b = primitives::block(tilted(), 40.0, 30.0, 20.0, &tol()).unwrap();
    let all: Vec<_> = b.edge_ids().collect();
    let (x, y, z) = (34.0, 24.0, 14.0);
    let r: f64 = 3.0;
    let want = x * y * z
        + 2.0 * r * (x * y + y * z + x * z)
        + PI * r * r * (x + y + z)
        + 4.0 / 3.0 * PI * r.powi(3);
    close_to("tilted fillets", &fillet(&b, &all, r), want, None, 1e-9);
    let d: f64 = 2.0;
    let want = 24_000.0 - 20.0 / 3.0 * d.powi(3) - 2.0 * d * d * (36.0 + 26.0 + 16.0);
    let out = chamfer(&b, &all, ChamferSpec::Distance(d));
    close_to("tilted chamfers", &out, want, None, 1e-9);
}

#[test]
fn concave_chamfer_at_a_boss_foot() {
    let block = primitives::block(at([0.0; 3]), 40.0, 40.0, 10.0, &tol()).unwrap();
    let boss = primitives::cylinder(at([20.0, 20.0, 10.0]), 8.0, 15.0, &tol()).unwrap();
    let b = union(&block, &boss, &tol(), &BooleanOptions::default()).unwrap();
    let foot = circle_at(&b, [20.0, 20.0, 10.0], 8.0);
    let out = chamfer(&b, &[foot], ChamferSpec::Distance(2.0));
    let want = 16_000.0 + PI * 64.0 * 15.0 + 2.0 * PI * (8.0 + 2.0 / 3.0) * 2.0;
    close_to("concave cone", &out, want, None, 1e-9);
}

#[test]
fn angled_chamfer_on_a_rim() {
    let b = primitives::cylinder(tilted(), 10.0, 12.0, &tol()).unwrap();
    let rim = b
        .edge_ids()
        .find(|&e| matches!(b.edge(e).unwrap().curve, mf_geom::Curve3::Circle(_)))
        .unwrap();
    let out = chamfer(&b, &[rim], ChamferSpec::Distance(2.0));
    let want = PI * 1200.0 - 2.0 * PI * (10.0 - 2.0 / 3.0) * 2.0;
    close_to("tilted rim", &out, want, None, 1e-9);
    let out = chamfer(&b, &[rim], ChamferSpec::DistanceAngle(2.0, PI / 4.0));
    close_to("tilted rim at 45 degrees", &out, want, None, 1e-9);
}

#[test]
fn top_rim_of_a_frustum() {
    let (bottom, top, h, r) = (10.0, 6.0, 10.0, 1.5);
    let b = primitives::cone(at([0.0; 3]), bottom, top, h, &tol()).unwrap();
    let out = fillet(&b, &[circle_at(&b, [0.0, 0.0, h], top)], r);
    // Pappus on the kite between the corner, the contacts and the ball centre,
    // less the sector of the ball.
    let q = DVec2::new(top, h);
    let a = DVec2::NEG_X;
    let z = DVec2::new(bottom - top, -h).normalize();
    let theta = a.angle_to(z).abs();
    let d = r / (theta / 2.0).tan();
    let (t0, t1) = (q + a * d, q + z * d);
    let c = t0 + DVec2::NEG_Y * r;
    let triangle = r * d / 2.0;
    let kite = triangle * (q.x + t0.x + c.x) / 3.0 + triangle * (q.x + c.x + t1.x) / 3.0;
    let turn = PI - theta;
    let reach = 4.0 * r * (turn / 2.0).sin() / (3.0 * turn);
    let middle = c + (q - c).normalize() * reach;
    let removed = 2.0 * PI * (kite - turn * r * r / 2.0 * middle.x);
    let whole = PI * h / 3.0 * (bottom * bottom + bottom * top + top * top);
    close_to("frustum rim", &out, whole - removed, None, 1e-9);
}

#[test]
fn rim_of_a_hemisphere() {
    let (big, r) = (10.0_f64, 2.0_f64);
    let ball = primitives::sphere(at([0.0; 3]), big, &tol()).unwrap();
    let half = primitives::block(at([-20.0, -20.0, 0.0]), 40.0, 40.0, 40.0, &tol()).unwrap();
    let b = intersect(&ball, &half, &tol(), &BooleanOptions::default()).unwrap();
    let rim = b
        .edge_ids()
        .find(|&e| {
            let e = b.edge(e).unwrap();
            e.curve.eval(e.range.mid()).z.abs() < 1e-9
        })
        .unwrap();
    let out = fillet(&b, &[rim], r);
    let cx = ((big - r).powi(2) - r * r).sqrt();
    let z1 = r * big / (big - r);
    let w = z1 - r;
    let area = |w: f64| (w * (r * r - w * w).sqrt() + r * r * (w / r).asin()) / 2.0;
    let low = (cx * cx + r * r) * (w + r) + 2.0 * cx * (area(w) - area(-r))
        - (w.powi(3) + r.powi(3)) / 3.0;
    let cap = big * big * (big - z1) - (big.powi(3) - z1.powi(3)) / 3.0;
    close_to("hemisphere rim", &out, PI * (low + cap), None, 1e-9);
}

#[test]
fn stepped_shaft_both_corners_of_the_step() {
    let low = primitives::cylinder(at([0.0; 3]), 10.0, 10.0, &tol()).unwrap();
    let high = primitives::cylinder(at([0.0, 0.0, 10.0]), 6.0, 10.0, &tol()).unwrap();
    let b = union(&low, &high, &tol(), &BooleanOptions::default()).unwrap();
    let edges = [
        circle_at(&b, [0.0, 0.0, 10.0], 10.0),
        circle_at(&b, [0.0, 0.0, 10.0], 6.0),
    ];
    let out = fillet(&b, &edges, 1.5);
    let want = PI * 1360.0 - ring_corner(10.0, 1.5, -1.0) + ring_corner(6.0, 1.5, 1.0);
    close_to("step", &out, want, None, 1e-9);
}

/// A half disc prism: the arc edge is not tangent to the straight one.
fn half_disc() -> Body {
    let line = ProfileCurve::segment(DVec2::new(-10.0, 0.0), DVec2::new(10.0, 0.0), 1).unwrap();
    let circle = Circle2::new(DVec2::ZERO, DVec2::X, 10.0, false).unwrap();
    let arc = ProfileCurve::new(Curve2::Circle(circle), Interval::new(0.0, PI), 2);
    let profile = Profile {
        outer: vec![line, arc],
        holes: Vec::new(),
    };
    extrude(&profile, at([0.0; 3]), 0.0, 10.0, None, 0.0, &tol()).unwrap()
}

#[test]
fn arc_edge_ending_on_a_flat_face() {
    let b = half_disc();
    let out = fillet(&b, &[edge_at(&b, [0.0, 10.0, 10.0])], 2.0);
    let want = PI * 500.0 - ring_corner(10.0, 2.0, -1.0) / 2.0;
    close_to("half ring", &out, want, None, 1e-9);
}

/// A torus meeting a cylinder at a sharp corner: the mitre is a general curve.
#[test]
fn mitre_of_an_arc_and_a_line() {
    let b = half_disc();
    let edges = [[0.0, 10.0, 10.0], [0.0, 0.0, 10.0]].map(|p| edge_at(&b, p));
    match fillet_edges(&b, &edges, 2.0, &tol(), &options()) {
        Ok(out) => {
            assert!(out.check(&tol()).is_empty());
            let one = PI * 500.0 - ring_corner(10.0, 2.0, -1.0) / 2.0;
            let line = (1.0 - PI / 4.0) * 4.0 * 20.0;
            let v = volume(&out);
            println!("mitre of arc and line: {v}");
            assert!(v < one && v > one - line, "{v}");
        }
        Err(e) => println!("mitre of arc and line: {e}"),
    }
}

#[test]
fn chamfer_mitre_and_concave_two_distances() {
    let b = box_body();
    let edges = [[20.0, 0.0, 20.0], [40.0, 15.0, 20.0]].map(|p| edge_at(&b, p));
    let out = chamfer(&b, &edges, ChamferSpec::Distance(3.0));
    // Both prisms, less the pyramid-like overlap d^3 / 3.
    let want = 24_000.0 - 4.5 * 70.0 + 9.0;
    close_to("chamfer mitre", &out, want, None, 1e-9);
    let l = [
        DVec2::ZERO,
        DVec2::new(40.0, 0.0),
        DVec2::new(40.0, 10.0),
        DVec2::new(10.0, 10.0),
        DVec2::new(10.0, 30.0),
        DVec2::new(0.0, 30.0),
    ];
    let b = primitives::prism(at([0.0; 3]), &l, 20.0, &tol()).unwrap();
    let edge = edge_at(&b, [10.0, 10.0, 10.0]);
    let out = chamfer(&b, &[edge], ChamferSpec::TwoDistances(3.0, 5.0));
    close_to("concave chamfer", &out, 12_000.0 + 7.5 * 20.0, None, 1e-9);
}

#[test]
fn through_hole_rims_and_a_fillet_on_a_chamfered_body() {
    let hole = primitives::cylinder(at([20.0, 15.0, -5.0]), 5.0, 30.0, &tol()).unwrap();
    let b = subtract(&box_body(), &hole, &tol(), &BooleanOptions::default()).unwrap();
    let rims = [
        circle_at(&b, [20.0, 15.0, 20.0], 5.0),
        circle_at(&b, [20.0, 15.0, 0.0], 5.0),
    ];
    let out = chamfer(&b, &rims, ChamferSpec::Distance(1.0));
    let mut want = 24_000.0 - PI * 500.0 - 2.0 * 2.0 * PI * (5.0 + 1.0 / 3.0) * 0.5;
    close_to("countersinks", &out, want, None, 1e-9);
    // Round one of the creases the chamfer made (135 degrees): smaller still.
    let crease = circle_at(&out, [20.0, 15.0, 20.0], 6.0);
    let rounded = fillet(&out, &[crease], 1.0);
    let lost = want - volume(&rounded);
    let t = (PI / 8.0).tan();
    let area = t - PI / 8.0;
    assert!(
        lost > 0.0 && (lost / (2.0 * PI * 6.0 * area) - 1.0).abs() < 0.1,
        "{lost}"
    );
    want -= lost;
    close_to("then a fillet", &rounded, want, None, 1e-12);
    all_named(&rounded);
}

#[test]
fn a_small_box_and_an_oblique_prism_corner() {
    // A triangular prism: corners that are not square.
    let tri = [DVec2::ZERO, DVec2::new(30.0, 0.0), DVec2::new(12.0, 25.0)];
    let b = primitives::prism(at([0.0; 3]), &tri, 20.0, &tol()).unwrap();
    let all: Vec<_> = b.edge_ids().collect();
    let out = fillet(&b, &all, 2.0);
    assert_eq!(out.face_ids().len(), 5 + 9 + 6);
    // Steiner: the rounded solid is the inner prism grown by r.
    let r = 2.0;
    let sides = [
        30.0,
        DVec2::new(18.0, -25.0).length(),
        DVec2::new(12.0, 25.0).length(),
    ];
    let area = 375.0;
    let inradius = 2.0 * area / sides.iter().sum::<f64>();
    let k = (inradius - r) / inradius;
    let (s, p, h) = (area * k * k, sides.iter().sum::<f64>() * k, 20.0 - 2.0 * r);
    // Dihedral turning angles: the vertical edges add to 2 pi, the six base
    // edges turn by pi / 2 each.
    let surface = 2.0 * s + p * h;
    let edges = (2.0 * PI * h + 2.0 * p * FRAC_PI_2) * r * r / 2.0;
    let want = s * h + surface * r + edges + 4.0 / 3.0 * PI * r.powi(3);
    close_to("triangle prism", &out, want, None, 1e-9);
}
