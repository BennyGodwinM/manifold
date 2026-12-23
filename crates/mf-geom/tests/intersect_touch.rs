//! Randomly placed tangencies and overlaps: exactly one hit or one overlap.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{frame, iv, tol, v2};
use mf_geom::*;
use mf_math::{DVec2, DVec3, Interval};
use proptest::prelude::*;
use std::f64::consts::TAU;

fn touches(
    a: &Curve2,
    ra: Interval,
    b: &Curve2,
    rb: Interval,
    at: DVec2,
) -> Result<(), TestCaseError> {
    let o = SolveOptions::default();
    for r in [
        curve_curve_2d(a, ra, b, rb, &tol(), &o).unwrap(),
        curve_curve_2d_general(a, ra, b, rb, &tol(), &o).unwrap(),
    ] {
        prop_assert_eq!(r.points.len(), 1, "{:?}", &r);
        prop_assert!(r.overlaps.is_empty(), "{:?}", &r);
        prop_assert_eq!(r.points[0].kind, HitKind::Tangent, "{:?}", &r);
        prop_assert!(r.points[0].point.distance(at) < 0.05, "{:?} {}", &r, at);
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn tangent_lines_and_circles(
        c in v2(20.0),
        r in 0.5..20.0f64,
        r2 in 0.5..20.0f64,
        angle in 0.0..TAU,
        turn in 0.0..TAU,
    ) {
        let n = DVec2::from_angle(angle);
        let at = c + n * r;
        let circle = Curve2::Circle(Circle2::new(c, DVec2::from_angle(turn), r, false).unwrap());
        let d = n.perp();
        let line = Curve2::Line(Line2::new(at - d * 7.0, d).unwrap());
        touches(&line, iv(0.0, 20.0), &circle, iv(0.0, TAU), at)?;
        let outer = Circle2::new(at + n * r2, DVec2::X, r2, true).unwrap();
        touches(&circle, iv(0.0, TAU), &Curve2::Circle(outer), iv(-TAU, 0.0), at)?;
    }

    #[test]
    fn tangent_line_and_ellipse(
        c in v2(20.0),
        a in 2.0..10.0f64,
        b in 0.5..2.0f64,
        dir in 0.0..TAU,
        t in 0.0..TAU,
    ) {
        let e = Curve2::Ellipse(Ellipse2::new(c, DVec2::from_angle(dir), a, b, false).unwrap());
        let (at, d) = (e.eval(t), e.tangent(t));
        let line = Curve2::Line(Line2::new(at - d * 9.0, d).unwrap());
        touches(&line, iv(0.0, 20.0), &e, iv(0.0, TAU), at)?;
    }

    #[test]
    fn lines_touching_surfaces(f in frame(), big in 2.0..9.0f64, small in 0.3..1.5f64,
        u in 0.0..TAU, lean in 0.0..TAU) {
        let surfaces = [
            Surface::Cylinder(Cylinder::new(f, big).unwrap()),
            Surface::Sphere(Sphere::new(f, big).unwrap()),
            Surface::Torus(Torus::new(f, big, small).unwrap()),
        ];
        for s in &surfaces {
            // A tangent direction at the outer equator, leaning out of the axis.
            let d = s.derivs(u, 0.0);
            let dir = d.du.normalize() * lean.cos() + d.dv.normalize() * lean.sin();
            // A cylinder's ruling is an overlap, not a touch.
            prop_assume!(lean.cos().abs() > 0.1);
            let line = Curve3::Line(Line3::new(d.p - dir * 6.0, dir).unwrap());
            let uv = (s.domain().0, s.domain().1.intersect(&iv(-50.0, 50.0)));
            let o = SolveOptions::default();
            for r in [
                curve_surface(&line, iv(0.0, 12.0), s, uv, &tol(), &o).unwrap(),
                curve_surface_general(&line, iv(0.0, 12.0), s, uv, &tol(), &o).unwrap(),
            ] {
                let near: Vec<_> = r.points.iter().filter(|h| h.point.distance(d.p) < 0.5).collect();
                prop_assert_eq!(near.len(), 1, "{:?} {:?}", s, &r);
                prop_assert_eq!(near[0].kind, HitKind::Tangent, "{:?}", &r);
            }
        }
    }

    #[test]
    fn shared_parts_of_a_nurbs_curve_overlap(
        pts in prop::collection::vec(v2(8.0), 6),
        lo in 0.0..1.0f64,
        hi in 2.0..3.0f64,
        cut in 1.2..1.8f64,
    ) {
        let k = vec![0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 3.0, 3.0, 3.0];
        let n = NurbsCurve2::new(3, k, pts, None).unwrap();
        let whole = Curve2::Nurbs(n.clone());
        let part = Curve2::Nurbs(n.sub_curve(iv(lo, hi)).unwrap().insert_knot(cut, 1).unwrap());
        let o = SolveOptions::default();
        let r = curve_curve_2d(&whole, iv(0.0, 3.0), &part, iv(lo, hi), &tol(), &o).unwrap();
        let shared: f64 = r.overlaps.iter().map(|o| o.a.length()).sum();
        prop_assert!((shared - (hi - lo)).abs() < 1e-3, "{:?}", &r);
        for h in &r.points {
            // Only genuine self-crossings remain.
            prop_assert!((h.t_a - h.t_b).abs() > 1e-4, "{:?}", &r);
        }
    }

    #[test]
    fn iso_curves_overlap_their_surface(
        z in prop::collection::vec(-2.0..2.0f64, 16),
        x in 0.1..0.9f64,
    ) {
        let k = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
        let pts = (0..16)
            .map(|i| DVec3::new((i / 4) as f64 * 2.0, (i % 4) as f64 * 2.0, z[i]))
            .collect();
        let n = NurbsSurface::new((3, 3), k.clone(), k, pts, None).unwrap();
        let s = Surface::Nurbs(n.clone());
        let c = s.iso_curve_u(x).unwrap();
        let o = SolveOptions::default();
        let r = curve_surface(&c, c.domain(), &s, s.domain(), &tol(), &o).unwrap();
        prop_assert!(r.points.is_empty(), "{:?}", &r);
        prop_assert_eq!(r.overlaps.len(), 1, "{:?}", &r);
    }
}
