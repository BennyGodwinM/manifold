//! Fillets whose ends run onto a curved face, or out through faces that lie on
//! one plane. Volumes are derived by hand or integrated here.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::{FRAC_PI_2, PI};

use mf_geom::ParamCurve;
use mf_math::{DVec2, DVec3, Frame, Tol};
use mf_ops::{
    BlendOptions, BooleanOptions, ChamferSpec, MassProps, chamfer_edges, fillet_edges, intersect,
    mass_properties, primitives, subtract, union,
};
use mf_topo::{Body, EdgeId};

fn tol() -> Tol {
    Tol::default()
}

fn frame(o: [f64; 3], x: DVec3, z: DVec3) -> Frame {
    Frame {
        origin: DVec3::from_array(o),
        x,
        y: z.cross(x),
        z,
    }
}

fn block(o: [f64; 3], d: [f64; 3]) -> Body {
    let f = frame(o, DVec3::X, DVec3::Z);
    primitives::block(f, d[0], d[1], d[2], &tol()).unwrap()
}

fn join(a: &Body, b: &Body) -> Body {
    union(a, b, &tol(), &BooleanOptions::default()).unwrap()
}

fn cut(a: &Body, b: &Body) -> Body {
    subtract(a, b, &tol(), &BooleanOptions::default()).unwrap()
}

/// The straight edges along `axis` whose middle satisfies `at`.
fn straight(body: &Body, axis: DVec3, at: impl Fn(DVec3) -> bool) -> Vec<EdgeId> {
    body.edge_ids()
        .filter(|&id| {
            let e = body.edge(id).unwrap();
            matches!(e.curve, mf_geom::Curve3::Line(_))
                && e.curve.tangent(e.range.lo).cross(axis).length() < 1e-9
                && at(e.curve.eval(e.range.mid()))
        })
        .collect()
}

fn mass(body: &Body) -> MassProps {
    mass_properties(body, 1e-11).unwrap()
}

/// Faces, edges, vertices.
fn counts(b: &Body) -> [usize; 3] {
    [b.face_ids().len(), b.edge_ids().len(), b.vertex_ids().len()]
}

/// Fillets `edges` and checks the result, the counts it gains and its volume.
#[track_caller]
fn rounded(
    what: &str,
    body: &Body,
    edges: &[EdgeId],
    r: f64,
    gained: [usize; 3],
    volume: f64,
) -> Body {
    let made = fillet_edges(body, edges, r, &tol(), &BlendOptions::default())
        .unwrap_or_else(|e| panic!("{what}: {e}"));
    let defects = made.check(&tol());
    assert!(defects.is_empty(), "{what}: {defects:?}");
    let was = counts(body);
    let want = [was[0] + gained[0], was[1] + gained[1], was[2] + gained[2]];
    assert_eq!(counts(&made), want, "{what}: faces, edges, vertices");
    let got = mass(&made).volume;
    println!("{what}: volume {got} (expected {volume})");
    assert!(
        (got - volume).abs() <= 1e-8 * volume,
        "{what}: volume {got}, expected {volume}"
    );
    made
}

/// Simpson's rule with `n` (even) intervals.
fn simpson(a: f64, b: f64, n: u32, f: impl Fn(f64) -> f64) -> f64 {
    let h = (b - a) / f64::from(n);
    let sum: f64 = (0..=n)
        .map(|i| {
            let weight = match i {
                _ if i == 0 || i == n => 1.0,
                _ if i % 2 == 1 => 4.0,
                _ => 2.0,
            };
            weight * f(a + h * f64::from(i))
        })
        .sum();
    sum * h / 3.0
}

/// The integral of `h(u, v)` over the square `[0, r]^2` less the quarter disc
/// about the origin: what a fillet of an upright corner holds under the height
/// `h`. `u` and `v` run from the ball's axis towards the two walls.
fn over_corner(r: f64, h: impl Fn(f64, f64) -> f64) -> f64 {
    simpson(0.0, FRAC_PI_2, 600, |t| {
        let v = r * t.sin();
        r * t.cos() * simpson(r * t.cos(), r, 200, |u| h(u, v))
    })
}

// Finding 7: a keyseat in a shaft along x.

const BIG: f64 = 17.5;
const HALF: f64 = 4.0;
const FLOOR: f64 = 13.5;

/// `seam` is the direction of the shaft's seam from its axis.
fn keyseat(seam: DVec3) -> Body {
    let shaft = primitives::cylinder(frame([0.0; 3], seam, DVec3::X), BIG, 50.0, &tol()).unwrap();
    cut(
        &shaft,
        &block([10.0, -HALF, FLOOR], [22.0, 2.0 * HALF, 10.0]),
    )
}

fn keyseat_volume() -> f64 {
    let segment = HALF * (BIG * BIG - HALF * HALF).sqrt() + BIG * BIG * (HALF / BIG).asin();
    PI * BIG * BIG * 50.0 - (segment - 2.0 * HALF * FLOOR) * 22.0
}

/// What one corner fillet of the slot adds.
fn keyseat_corner(r: f64) -> f64 {
    over_corner(r, |_, v| {
        let y = HALF - r + v;
        (BIG * BIG - y * y).sqrt() - FLOOR
    })
}

fn slot_corners(body: &Body) -> Vec<EdgeId> {
    straight(body, DVec3::Z, |p| (p.y.abs() - HALF).abs() < 1e-6)
}

#[test]
fn keyseat_corners_on_a_shaft() {
    // The seam away from the slot, opposite to it and running through it.
    for (name, seam) in [
        ("side", DVec3::Y),
        ("under", -DVec3::Z),
        ("through", DVec3::Z),
    ] {
        let body = keyseat(seam);
        let edges = slot_corners(&body);
        assert_eq!(edges.len(), 4, "{name}");
        let want = keyseat_volume() + 4.0 * keyseat_corner(2.0);
        let made = rounded(name, &body, &edges, 2.0, [4, 12, 8], want);
        let c = mass(&made).centroid;
        assert!(c.y.abs() < 1e-7, "{name}: not symmetric, centroid {c}");
    }
}

#[test]
fn one_keyseat_corner() {
    let body = keyseat(DVec3::Y);
    for edge in slot_corners(&body) {
        for r in [0.5, 2.0, 3.5] {
            let want = keyseat_volume() + keyseat_corner(r);
            rounded("one corner", &body, &[edge], r, [1, 3, 2], want);
        }
    }
}

/// Fillets the upright edge of `body` at `(x, y)` whose walls face away from
/// the material, under the height `h(x, y)` above the plane `z = 0`.
#[track_caller]
fn upright(what: &str, body: &Body, at: [f64; 2], r: f64, h: impl Fn(f64, f64) -> f64) {
    let at = DVec2::from_array(at);
    let edges = straight(body, DVec3::Z, |p| p.truncate().distance(at) < 1e-6);
    assert_eq!(edges.len(), 1, "{what}");
    // From the ball's axis towards the walls.
    let out = DVec2::new(
        if at.x > 0.0 { 1.0 } else { -1.0 },
        if at.y > 0.0 { 1.0 } else { -1.0 },
    );
    let axis = at - out * r;
    let removed = over_corner(r, |u, v| {
        let p = axis + out * DVec2::new(u, v);
        h(p.x, p.y)
    });
    let want = mass(body).volume - removed;
    rounded(what, body, &edges, r, [1, 3, 2], want);
}

#[test]
fn pad_edge_ending_on_a_sphere() {
    let ball = primitives::sphere(frame([0.0; 3], DVec3::X, DVec3::Z), 12.0, &tol()).unwrap();
    let pad = block([-5.0, -5.0, 0.0], [10.0, 10.0, 15.0]);
    let body = intersect(&pad, &ball, &tol(), &BooleanOptions::default()).unwrap();
    let h = |x: f64, y: f64| (144.0 - x * x - y * y).sqrt();
    for at in [[5.0, 5.0], [-5.0, 5.0], [-5.0, -5.0], [5.0, -5.0]] {
        upright("sphere top", &body, at, 1.5, h);
    }
}

#[test]
fn pad_edge_ending_on_a_cone() {
    let f = frame([0.0; 3], DVec3::X, DVec3::Z);
    let cone = primitives::cone(f, 12.0, 2.0, 12.0, &tol()).unwrap();
    let pad = block([-3.0, -3.0, 0.0], [6.0, 6.0, 20.0]);
    let body = intersect(&pad, &cone, &tol(), &BooleanOptions::default()).unwrap();
    let h = |x: f64, y: f64| (12.0 - x.hypot(y)) * 1.2;
    upright("cone top", &body, [3.0, 3.0], 1.0, h);
    upright("cone top", &body, [-3.0, -3.0], 1.0, h);
}

#[test]
fn block_edge_ending_on_a_cylindrical_cut() {
    let tool = primitives::cylinder(
        frame([0.0, -5.0, 12.0], DVec3::X, DVec3::Y),
        5.0,
        30.0,
        &tol(),
    )
    .unwrap();
    // The block spans x, y in [0, 20]; the cut crosses its top along y.
    let body = cut(&block([0.0; 3], [20.0, 20.0, 10.0]), &tool);
    let h = |x: f64, _: f64| 12.0 - (25.0 - x * x).sqrt();
    let edges = straight(&body, DVec3::Z, |p| p.x.abs() < 1e-6 && p.y.abs() < 1e-6);
    assert_eq!(edges.len(), 1);
    let r = 2.0;
    let removed = over_corner(r, |u, v| h(r - u, r - v));
    let want = mass(&body).volume - removed;
    rounded("cylindrical cut", &body, &edges, r, [1, 3, 2], want);
}

// Finding 8: ends that run out through faces on one plane.

/// Area between a square of side `r` and its inscribed quarter circle.
fn spandrel(r: f64) -> f64 {
    (1.0 - PI / 4.0) * r * r
}

/// A 2 wide rib along y on a 40 x 20 x 5 plate, flush at both ends.
fn ribbed() -> Body {
    join(
        &block([0.0; 3], [40.0, 20.0, 5.0]),
        &block([10.0, 0.0, 5.0], [2.0, 20.0, 10.0]),
    )
}

fn roots(body: &Body, z: f64, at: impl Fn(f64) -> bool) -> Vec<EdgeId> {
    straight(body, DVec3::Y, |p| (p.z - z).abs() < 1e-6 && at(p.x))
}

#[test]
fn flush_rib_root() {
    let body = ribbed();
    let one = roots(&body, 5.0, |x| (x - 10.0).abs() < 1e-6);
    let want = 4400.0 + spandrel(1.0) * 20.0;
    rounded("one root", &body, &one, 1.0, [1, 3, 2], want);

    let both = roots(&body, 5.0, |x| (10.0..=12.0).contains(&x));
    assert_eq!(both.len(), 2);
    let want = 4400.0 + 2.0 * spandrel(3.0) * 20.0;
    let made = rounded("both roots", &body, &both, 3.0, [2, 6, 4], want);
    let c = mass(&made).centroid;
    assert!((c.y - 10.0).abs() < 1e-8, "not symmetric, centroid {c}");
}

#[test]
fn flush_rib_root_chamfer() {
    let body = ribbed();
    let one = roots(&body, 5.0, |x| (x - 10.0).abs() < 1e-6);
    let spec = ChamferSpec::Distance(1.0);
    let made = chamfer_edges(&body, &one, spec, &tol(), &BlendOptions::default()).unwrap();
    assert!(made.check(&tol()).is_empty());
    assert!((mass(&made).volume - 4410.0).abs() < 1e-8);
}

#[test]
fn every_fin_root_of_a_heat_sink() {
    let pitch = (100.0 - 1.5) / 19.0;
    let mut body = block([-50.0, -30.0, 0.0], [100.0, 60.0, 5.0]);
    for i in 0..20 {
        let x = -50.0 + f64::from(i) * pitch;
        body = join(&body, &block([x, -30.0, 5.0], [1.5, 60.0, 25.0]));
    }
    let edges = roots(&body, 5.0, |x| x.abs() < 49.9);
    assert_eq!(edges.len(), 38);
    let want = 30_000.0 + 20.0 * 1.5 * 60.0 * 25.0 + 38.0 * spandrel(1.0) * 60.0;
    let made = rounded("fin roots", &body, &edges, 1.0, [38, 114, 76], want);
    let c = mass(&made).centroid;
    assert!(c.x.abs() < 1e-8 && c.y.abs() < 1e-8, "centroid {c}");
}

#[test]
fn step_riser_on_flush_sides() {
    // Flush at both ends and at the far end of the plate.
    let body = join(
        &block([0.0; 3], [40.0, 20.0, 5.0]),
        &block([10.0, 0.0, 5.0], [30.0, 20.0, 10.0]),
    );
    let edges = roots(&body, 5.0, |x| (x - 10.0).abs() < 1e-6);
    assert_eq!(edges.len(), 1);
    let want = 10_000.0 + spandrel(2.0) * 20.0;
    rounded("step riser", &body, &edges, 2.0, [1, 3, 2], want);
}

/// A 10 x 20 x 10 box made of two triangular prisms along y, so that each end
/// is two faces on one plane divided along a diagonal through the corner
/// `(x, z) = (0, 10)`.
fn split_box() -> Body {
    // Local coordinates are (z, x).
    let f = frame([0.0; 3], DVec3::Z, DVec3::Y);
    let prism =
        |p: [[f64; 2]; 3]| primitives::prism(f, &p.map(DVec2::from_array), 20.0, &tol()).unwrap();
    join(
        &prism([[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]]),
        &prism([[10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]),
    )
}

#[test]
fn convex_edge_cutting_through_the_dividing_edge() {
    let body = split_box();
    assert_eq!(counts(&body)[0], 8, "the ends stay divided");
    let edges = straight(&body, DVec3::Y, |p| {
        p.x.abs() < 1e-6 && (p.z - 10.0).abs() < 1e-6
    });
    assert_eq!(edges.len(), 1);
    // Each end curve is divided in two.
    let want = 2000.0 - spandrel(2.0) * 20.0;
    let made = rounded("divided ends", &body, &edges, 2.0, [1, 5, 4], want);
    let c = mass(&made).centroid;
    assert!((c.y - 10.0).abs() < 1e-8, "not symmetric, centroid {c}");
    let spec = ChamferSpec::Distance(2.0);
    let made = chamfer_edges(&body, &edges, spec, &tol(), &BlendOptions::default()).unwrap();
    assert!(made.check(&tol()).is_empty());
    assert!((mass(&made).volume - (2000.0 - 2.0 * 20.0)).abs() < 1e-8);
}

#[test]
#[ignore = "not supported: the seam of the curved end face starts at the corner, so four edges meet there"]
fn keyseat_corner_on_the_shaft_seam() {
    let body = keyseat(DVec3::new(0.0, HALF, (BIG * BIG - HALF * HALF).sqrt()).normalize());
    let edges = slot_corners(&body);
    let want = keyseat_volume() + 4.0 * keyseat_corner(2.0);
    rounded("on the seam", &body, &edges, 2.0, [4, 12, 8], want);
}
