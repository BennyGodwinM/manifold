//! Profiles and independent numerical oracles for the sweep tests.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::{FRAC_PI_2, TAU};

use mf_geom::{Circle2, Curve2, Ellipse2, NurbsCurve2, ParamCurve};
use mf_math::{DVec2, DVec3, Frame, Interval, Tol};
use mf_ops::sweep::{Profile, ProfileCurve, extrude, revolve};
use mf_ops::{MassProps, mass_properties};
use mf_topo::{Body, NameIndex, Role};

pub fn tol() -> Tol {
    Tol::default()
}

pub fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

pub fn tilted() -> Frame {
    Frame::from_origin_zx(
        DVec3::new(3.0, -2.0, 5.0),
        DVec3::new(1.0, 2.0, 2.0) / 3.0,
        DVec3::new(2.0, 1.0, -2.0) / 3.0,
        &tol(),
    )
    .unwrap()
}

/// Segments through `points`, closed, with elements from `first`.
pub fn chain(points: &[DVec2], first: u64) -> Vec<ProfileCurve> {
    let n = points.len();
    (0..n)
        .map(|i| ProfileCurve::segment(points[i], points[(i + 1) % n], first + i as u64).unwrap())
        .collect()
}

pub fn polygon(points: &[DVec2]) -> Profile {
    Profile {
        outer: chain(points, 1),
        holes: Vec::new(),
    }
}

pub fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<DVec2> {
    vec![v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)]
}

/// Arc about `c` from angle `a` to `b`, counter-clockwise if `b > a`.
pub fn arc(c: DVec2, r: f64, a: f64, b: f64, element: u64) -> ProfileCurve {
    let circle = Circle2::new(c, DVec2::X, r, false).unwrap();
    ProfileCurve {
        curve: Curve2::Circle(circle),
        range: Interval::new(a.min(b), a.max(b)),
        reversed: b < a,
        element,
    }
}

pub fn circle(c: DVec2, r: f64, element: u64) -> Vec<ProfileCurve> {
    vec![arc(c, r, 0.0, TAU, element)]
}

pub fn ellipse(c: DVec2, a: f64, b: f64, turn: f64, element: u64) -> Vec<ProfileCurve> {
    let e = Ellipse2::new(c, DVec2::from_angle(turn), a, b, false).unwrap();
    vec![ProfileCurve::new(
        Curve2::Ellipse(e),
        Interval::new(0.0, TAU),
        element,
    )]
}

/// A smooth closed cubic spline around `c`.
pub fn spline(c: DVec2, r: f64, element: u64) -> Vec<ProfileCurve> {
    let mut data: Vec<DVec2> = (0..8)
        .map(|i| {
            let a = TAU * f64::from(i) / 8.0;
            let k = if i % 2 == 0 { 1.0 } else { 0.8 };
            c + DVec2::from_angle(a) * r * k
        })
        .collect();
    data.push(data[0]);
    let n = NurbsCurve2::interpolate(&data, 3, &tol()).unwrap();
    let d = n.domain();
    vec![ProfileCurve::new(Curve2::Nurbs(n), d, element)]
}

pub fn slot(l: f64, r: f64) -> Profile {
    Profile {
        outer: vec![
            ProfileCurve::segment(v(0.0, -r), v(l, -r), 1).unwrap(),
            arc(v(l, 0.0), r, -FRAC_PI_2, FRAC_PI_2, 2),
            ProfileCurve::segment(v(l, r), v(0.0, r), 3).unwrap(),
            arc(v(0.0, 0.0), r, FRAC_PI_2, 3.0 * FRAC_PI_2, 4),
        ],
        holes: Vec::new(),
    }
}

/// Integrals over a region and its boundary by composite Simpson quadrature,
/// independent of the kernel's own integration.
#[derive(Debug, Default, Clone, Copy)]
pub struct Region {
    pub area: f64,
    pub mx: f64,
    pub my: f64,
    pub length: f64,
    /// Integral of `x` along the boundary.
    pub length_x: f64,
}

pub fn region(p: &Profile) -> Region {
    let mut total = Region::default();
    for (i, ring) in std::iter::once(&p.outer).chain(&p.holes).enumerate() {
        let mut part = Region::default();
        for c in ring {
            let sense = if c.reversed { -1.0 } else { 1.0 };
            let breaks = c.curve.breaks(c.range);
            for w in breaks.windows(2) {
                const N: usize = 4000;
                let h = (w[1] - w[0]) / N as f64;
                for k in 0..=N {
                    let weight = if k == 0 || k == N {
                        1.0
                    } else if k % 2 == 1 {
                        4.0
                    } else {
                        2.0
                    } * h
                        / 3.0;
                    // Stay inside the knot span for one-sided derivatives.
                    let t = (w[0] + h * k as f64).clamp(w[0] + 1e-12, w[1] - 1e-12);
                    let [q, d, ..] = c.curve.derivs(t);
                    part.area += sense * weight * q.x * d.y;
                    part.mx += sense * weight * 0.5 * q.x * q.x * d.y;
                    part.my -= sense * weight * 0.5 * q.y * q.y * d.x;
                    part.length += weight * d.length();
                    part.length_x += weight * q.x * d.length();
                }
            }
        }
        // The outer loop counts positive, holes negative, whatever their winding.
        let flip = if (part.area > 0.0) == (i == 0) {
            1.0
        } else {
            -1.0
        };
        total.area += flip * part.area;
        total.mx += flip * part.mx;
        total.my += flip * part.my;
        total.length += part.length;
        total.length_x += part.length_x;
    }
    total
}

#[track_caller]
pub fn close(what: &str, got: f64, want: f64, rel: f64) {
    let err = (got - want).abs() / want.abs().max(1.0);
    assert!(err <= rel, "{what}: got {got}, want {want}, error {err:e}");
}

/// Valid, fully and uniquely named, and every name resolving back.
#[track_caller]
pub fn assert_body(body: &Body) {
    let defects = body.check(&tol());
    assert!(defects.is_empty(), "{defects:?}");
    let index = NameIndex::new(body, &tol());
    for f in body.face_ids() {
        let name = index.name_of_face(f).expect("unnamed face");
        assert_eq!(index.face_by_name(name), Some(f));
    }
    for e in body.edge_ids() {
        let name = index.name_of_edge(e).expect("unnamed edge");
        assert_eq!(index.edge_by_name(name), Some(e));
    }
    for x in body.vertex_ids() {
        let name = index.name_of_vertex(x).expect("unnamed vertex");
        assert_eq!(index.vertex_by_name(name), Some(x));
    }
}

pub fn count(body: &Body, role: Role) -> usize {
    body.face_ids()
        .filter(|&f| body.face(f).unwrap().name.unwrap().origin.role == role)
        .count()
}

#[track_caller]
pub fn mass(body: &Body) -> MassProps {
    assert_body(body);
    mass_properties(body, 1e-12).unwrap()
}

/// Extrudes along the normal and compares volume, area and centroid with the
/// prism formulas.
#[track_caller]
pub fn check_prism(p: &Profile, start: f64, end: f64) -> (Body, f64, f64) {
    let f = tilted();
    let body = extrude(p, f, start, end, None, 0.0, &tol()).unwrap();
    let m = mass(&body);
    let r = region(p);
    let h = end - start;
    close("volume", m.volume, r.area * h, 1e-9);
    close("area", m.area, 2.0 * r.area + r.length * h, 1e-9);
    let c = f.point_to_world(DVec3::new(
        r.mx / r.area,
        r.my / r.area,
        0.5 * (start + end),
    ));
    let off = m.centroid.distance(c) / c.length().max(1.0);
    assert!(off < 1e-9, "centroid {} want {c}", m.centroid);
    (body, m.volume, r.area * h)
}

/// Revolves about the sketch `y` axis and compares with Pappus.
#[track_caller]
pub fn check_turn(p: &Profile, start: f64, angle: f64) -> (Body, f64, f64) {
    let f = tilted();
    let body = revolve(p, f, DVec2::ZERO, DVec2::Y, start, start + angle, &tol()).unwrap();
    let m = mass(&body);
    let r = region(p);
    let full = angle >= TAU - 1e-9;
    close("volume", m.volume, angle * r.mx, 1e-9);
    let caps = if full { 0.0 } else { 2.0 * r.area };
    close("area", m.area, angle * r.length_x + caps, 1e-9);
    if full {
        // On the axis.
        let off = m.centroid - f.origin;
        assert!(off.cross(f.y).length() < 1e-8 * off.length().max(1.0));
    }
    (body, m.volume, angle * r.mx)
}
