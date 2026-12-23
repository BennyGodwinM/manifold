//! Checks shared by the surface-surface tests.

use mf_geom::*;
use mf_math::{DVec2, DVec3, Frame, Interval, Tol};
use std::f64::consts::TAU;

pub fn all(s: &Surface) -> (Interval, Interval) {
    s.domain()
}

pub fn run(a: &Surface, b: &Surface) -> SurfaceSurface {
    run_in(a, all(a), b, all(b))
}

pub fn run_in(
    a: &Surface,
    uva: (Interval, Interval),
    b: &Surface,
    uvb: (Interval, Interval),
) -> SurfaceSurface {
    let tol = Tol::default();
    let r = surface_surface(a, uva, b, uvb, &tol, &SolveOptions::default()).unwrap();
    check(&r, a, uva, b, uvb);
    r
}

pub fn general(a: &Surface, b: &Surface) -> SurfaceSurface {
    general_in(a, all(a), b, all(b))
}

pub fn general_in(
    a: &Surface,
    uva: (Interval, Interval),
    b: &Surface,
    uvb: (Interval, Interval),
) -> SurfaceSurface {
    let tol = Tol::default();
    let r = surface_surface_general(a, uva, b, uvb, &tol, &SolveOptions::default()).unwrap();
    check(&r, a, uva, b, uvb);
    r
}

/// Parameters to sample a curve at; infinite lines are cut.
pub fn samples(c: &IntersectionCurve, n: usize) -> Vec<f64> {
    let lo = c.range.lo.max(-50.0);
    let hi = c.range.hi.min(50.0);
    (0..=n)
        .map(|i| lo + (hi - lo) * i as f64 / n as f64)
        .collect()
}

pub fn point(c: &IntersectionCurve, t: f64) -> DVec3 {
    c.curve.eval(t)
}

fn inside(x: f64, r: Interval) -> bool {
    x >= r.lo - 1e-4 && x <= r.hi + 1e-4
}

/// Every sampled point lies on both surfaces, equals both pcurves mapped
/// through them, and the pcurves stay in their rectangles.
pub fn check(
    r: &SurfaceSurface,
    a: &Surface,
    uva: (Interval, Interval),
    b: &Surface,
    uvb: (Interval, Interval),
) {
    let tol = Tol::default();
    for c in &r.curves {
        for t in samples(c, 97) {
            let p = c.curve.eval(t);
            let f = if c.range.length().is_finite() {
                (t - c.range.lo) / c.range.length()
            } else {
                f64::NAN
            };
            for (s, uv, pc, range) in [
                (a, uva, &c.pcurve_a, c.range_a),
                (b, uvb, &c.pcurve_b, c.range_b),
            ] {
                let d = s.closest_point(p, &tol).distance;
                assert!(d <= tol.linear, "curve {d} off a surface at {p:?}");
                let u: DVec2 = pc.eval(if f.is_nan() {
                    t
                } else {
                    range.lo + f * range.length()
                });
                let q = s.eval(u.x, u.y);
                assert!(
                    q.distance(p) <= tol.linear,
                    "pcurve off by {} at {p:?} uv {u:?}",
                    q.distance(p)
                );
                assert!(
                    inside(u.x, uv.0) && inside(u.y, uv.1),
                    "uv {u:?} outside {uv:?}"
                );
            }
        }
        if c.closed {
            assert!(point(c, c.range.lo).distance(point(c, c.range.hi)) <= tol.linear);
        }
    }
    for q in &r.points {
        for (s, u) in [(a, q.uv_a), (b, q.uv_b)] {
            assert!(s.eval(u.0, u.1).distance(q.point) <= 2.0 * tol.linear);
        }
    }
}

pub fn frame(o: [f64; 3], z: [f64; 3], x: [f64; 3]) -> Frame {
    Frame::from_origin_zx(
        DVec3::from_array(o),
        DVec3::from_array(z),
        DVec3::from_array(x),
        &Tol::default(),
    )
    .unwrap()
}

pub fn iv(a: f64, b: f64) -> Interval {
    Interval::new(a, b)
}

pub fn plane(o: [f64; 3], n: [f64; 3]) -> Surface {
    Surface::Plane(Plane::new(
        Frame::from_origin_z(DVec3::from_array(o), DVec3::from_array(n)).unwrap(),
    ))
}

pub fn cylinder(o: [f64; 3], z: [f64; 3], r: f64) -> Surface {
    let f = Frame::from_origin_z(DVec3::from_array(o), DVec3::from_array(z)).unwrap();
    Surface::Cylinder(Cylinder::new(f, r).unwrap())
}

pub fn cone(o: [f64; 3], z: [f64; 3], r: f64, half: f64) -> Surface {
    let f = Frame::from_origin_z(DVec3::from_array(o), DVec3::from_array(z)).unwrap();
    Surface::Cone(Cone::new(f, r, half).unwrap())
}

pub fn sphere(o: [f64; 3], r: f64) -> Surface {
    let f = Frame::from_origin_z(DVec3::from_array(o), DVec3::Z).unwrap();
    Surface::Sphere(Sphere::new(f, r).unwrap())
}

pub fn torus(o: [f64; 3], z: [f64; 3], major: f64, minor: f64) -> Surface {
    let f = Frame::from_origin_z(DVec3::from_array(o), DVec3::from_array(z)).unwrap();
    Surface::Torus(Torus::new(f, major, minor).unwrap())
}

pub fn full() -> Interval {
    iv(0.0, TAU)
}

pub fn summary(r: &SurfaceSurface) -> String {
    let mut s = format!(
        "curves {} points {} coincidence {:?}",
        r.curves.len(),
        r.points.len(),
        r.coincidence
    );
    for c in &r.curves {
        s += &format!(
            "\n  [{:.3},{:.3}] closed {} tangent {} from {:.5?} to {:.5?}",
            c.range.lo,
            c.range.hi,
            c.closed,
            c.tangent,
            c.curve.eval(c.range.lo.max(-9.0)).to_array(),
            c.curve.eval(c.range.hi.min(9.0)).to_array(),
        );
    }
    s
}

/// Number of connected pieces of the union of the curves.
pub fn components(r: &SurfaceSurface) -> usize {
    let ends: Vec<[DVec3; 2]> = r
        .curves
        .iter()
        .map(|c| [c.curve.eval(c.range.lo), c.curve.eval(c.range.hi)])
        .collect();
    let mut group: Vec<usize> = (0..ends.len()).collect();
    for i in 0..ends.len() {
        for j in 0..i {
            let meet = ends[i]
                .iter()
                .any(|a| ends[j].iter().any(|b| a.distance(*b) < 1e-4));
            if meet {
                let (from, to) = (group[i], group[j]);
                for g in &mut group {
                    if *g == from {
                        *g = to;
                    }
                }
            }
        }
    }
    group.sort();
    group.dedup();
    group.len()
}

/// Curve ends at a point.
pub fn ends_at(r: &SurfaceSurface, p: [f64; 3]) -> usize {
    let p = DVec3::from_array(p);
    r.curves
        .iter()
        .flat_map(|c| [c.curve.eval(c.range.lo), c.curve.eval(c.range.hi)])
        .filter(|q| q.distance(p) < 1e-4)
        .count()
}

pub fn every_point(r: &SurfaceSurface, mut f: impl FnMut(DVec3)) {
    for c in &r.curves {
        for t in samples(c, 200) {
            f(c.curve.eval(t));
        }
    }
}
