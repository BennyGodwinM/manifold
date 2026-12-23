//! Shapes and checks shared by the fillet and chamfer tests.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::{FRAC_PI_2, PI};

use mf_geom::{Circle2, Curve2, ParamCurve};
use mf_math::{DVec2, DVec3, Frame, Interval, Tol};
use mf_ops::{
    BlendOptions, ChamferSpec, OpsError, Profile, ProfileCurve, chamfer_edges, extrude,
    fillet_edges, mass_properties, primitives,
};
use mf_topo::{Body, EdgeId, NameIndex, SubShapeName};

pub fn tol() -> Tol {
    Tol::default()
}

pub fn at(origin: [f64; 3]) -> Frame {
    Frame {
        origin: DVec3::from_array(origin),
        x: DVec3::X,
        y: DVec3::Y,
        z: DVec3::Z,
    }
}

/// The 40 x 30 x 20 box.
pub fn box_body() -> Body {
    primitives::block(at([0.0; 3]), 40.0, 30.0, 20.0, &tol()).unwrap()
}

/// The edge whose middle point is at `p`.
pub fn edge_at(body: &Body, p: [f64; 3]) -> EdgeId {
    let p = DVec3::from_array(p);
    let found: Vec<EdgeId> = body
        .edge_ids()
        .filter(|&id| {
            let e = body.edge(id).unwrap();
            e.curve.eval(e.range.mid()).distance(p) < 1e-6
        })
        .collect();
    assert_eq!(found.len(), 1, "edges with middle at {p}: {found:?}");
    found[0]
}

/// A full circular edge of radius `r` about the z axis through `centre`.
pub fn circle_at(body: &Body, centre: [f64; 3], r: f64) -> EdgeId {
    let c = DVec3::from_array(centre);
    body.edge_ids()
        .find(|&id| {
            let e = body.edge(id).unwrap();
            match &e.curve {
                mf_geom::Curve3::Circle(k) => {
                    k.frame().origin.distance(c) < 1e-6 && (k.radius() - r).abs() < 1e-6
                }
                _ => false,
            }
        })
        .expect("no such circle")
}

/// The twelve edges of [`box_body`].
pub fn box_edges(body: &Body) -> Vec<EdgeId> {
    body.edge_ids().collect()
}

pub fn options() -> BlendOptions {
    BlendOptions {
        feature: 7,
        ..BlendOptions::default()
    }
}

pub fn checked(r: Result<Body, OpsError>) -> Body {
    let body = r.unwrap_or_else(|e| panic!("{e}"));
    let defects = body.check(&tol());
    assert!(defects.is_empty(), "{defects:?}");
    body
}

pub fn fillet(body: &Body, edges: &[EdgeId], r: f64) -> Body {
    checked(fillet_edges(body, edges, r, &tol(), &options()))
}

pub fn chamfer(body: &Body, edges: &[EdgeId], spec: ChamferSpec) -> Body {
    checked(chamfer_edges(body, edges, spec, &tol(), &options()))
}

pub fn close_to(what: &str, body: &Body, volume: f64, area: Option<f64>, rel: f64) {
    let p = mass_properties(body, 1e-11).unwrap();
    println!(
        "{what}: volume {} (expected {volume}), area {} (expected {area:?})",
        p.volume, p.area
    );
    assert!(
        (p.volume - volume).abs() <= rel * volume.abs(),
        "{what}: volume {} expected {volume}, relative {:e}",
        p.volume,
        (p.volume - volume) / volume
    );
    if let Some(area) = area {
        assert!(
            (p.area - area).abs() <= rel * area.abs(),
            "{what}: area {} expected {area}, relative {:e}",
            p.area,
            (p.area - area) / area
        );
    }
}

pub fn close(what: &str, body: &Body, volume: f64, area: f64) {
    close_to(what, body, volume, Some(area), 1e-9);
}

/// Every face, edge and vertex has a name that resolves back to it.
pub fn all_named(body: &Body) {
    let index = NameIndex::new(body, &tol());
    for f in body.face_ids() {
        let name = *index.name_of_face(f).expect("face without a name");
        assert_eq!(index.face_by_name(&name), Some(f));
    }
    for e in body.edge_ids() {
        let name = index.name_of_edge(e).expect("edge without a name").clone();
        assert_eq!(
            index.resolve(&SubShapeName::Edge(name)),
            mf_topo::Resolution::Exact(mf_topo::SubShapeId::Edge(e))
        );
    }
    for v in body.vertex_ids() {
        let name = index.name_of_vertex(v).expect("vertex without a name");
        assert_eq!(index.vertex_by_name(name), Some(v));
    }
}

/// Volume swept by a full turn of the corner left outside a quarter disc: the
/// square of side `r` at radius `edge` (on the side `sign` of the edge) less
/// the quarter disc centred at its inner corner (Pappus).
pub fn ring_corner(edge: f64, r: f64, sign: f64) -> f64 {
    let square = r * r * (edge + sign * r / 2.0);
    let disc = PI * r * r / 4.0 * (edge + sign * r - sign * 4.0 * r / (3.0 * PI));
    2.0 * PI * (square - disc)
}

/// Area of a full turn of a quarter circle of radius `r` whose centre is
/// `centre` from the axis and which bulges by `sign`.
pub fn ring_arc(centre: f64, r: f64, sign: f64) -> f64 {
    2.0 * PI * (centre + sign * 2.0 * r / PI) * (PI * r / 2.0)
}

/// Prism of height `h` over a `w` x `d` rectangle with corners of radius `r`.
pub fn rounded_prism(w: f64, d: f64, r: f64, h: f64) -> Body {
    let line = |a: [f64; 2], b: [f64; 2], id: u64| {
        ProfileCurve::segment(DVec2::from(a), DVec2::from(b), id).unwrap()
    };
    let arc = |c: [f64; 2], from: f64, id: u64| {
        let circle = Circle2::new(DVec2::from(c), DVec2::X, r, false).unwrap();
        ProfileCurve::new(
            Curve2::Circle(circle),
            Interval::new(from, from + FRAC_PI_2),
            id,
        )
    };
    let profile = Profile {
        outer: vec![
            line([r, 0.0], [w - r, 0.0], 1),
            arc([w - r, r], 3.0 * FRAC_PI_2, 2),
            line([w, r], [w, d - r], 3),
            arc([w - r, d - r], 0.0, 4),
            line([w - r, d], [r, d], 5),
            arc([r, d - r], FRAC_PI_2, 6),
            line([0.0, d - r], [0.0, r], 7),
            arc([r, r], PI, 8),
        ],
        holes: Vec::new(),
    };
    extrude(&profile, at([0.0; 3]), 0.0, h, None, 0.0, &tol()).unwrap()
}
