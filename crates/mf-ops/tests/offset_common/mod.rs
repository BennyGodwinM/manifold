//! Shapes and checks shared by the thickness, shell and draft tests.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use mf_geom::{ParamCurve, ParamSurface, Surface};
use mf_math::{DVec3, Frame, Tol};
use mf_ops::{OffsetOptions, OpsError, mass_properties, primitives};
use mf_topo::{Body, FaceId, NameIndex, Resolution, SubShapeId, SubShapeName};

pub fn tol() -> Tol {
    Tol::default()
}

pub fn options() -> OffsetOptions {
    OffsetOptions {
        feature: 9,
        ..OffsetOptions::default()
    }
}

pub fn at(origin: [f64; 3]) -> Frame {
    Frame {
        origin: DVec3::from_array(origin),
        x: DVec3::X,
        y: DVec3::Y,
        z: DVec3::Z,
    }
}

pub fn block(origin: [f64; 3], size: [f64; 3]) -> Body {
    primitives::block(at(origin), size[0], size[1], size[2], &tol()).unwrap()
}

/// The 40 x 30 x 20 box.
pub fn box_body() -> Body {
    block([0.0; 3], [40.0, 30.0, 20.0])
}

pub fn cyl(origin: [f64; 3], r: f64, h: f64) -> Body {
    primitives::cylinder(at(origin), r, h, &tol()).unwrap()
}

/// The planar face with outward normal `n` passing through `p`.
pub fn plane_face(body: &Body, n: [f64; 3], p: [f64; 3]) -> FaceId {
    let (n, p) = (DVec3::from_array(n), DVec3::from_array(p));
    let found: Vec<FaceId> = body
        .face_ids()
        .filter(|&id| {
            let f = body.face(id).unwrap();
            let Surface::Plane(s) = &f.surface else {
                return false;
            };
            let z = if f.reversed {
                -s.frame().z
            } else {
                s.frame().z
            };
            z.distance(n) < 1e-9 && (p - s.frame().origin).dot(z).abs() < 1e-6
        })
        .collect();
    assert_eq!(found.len(), 1, "planes {n} at {p}: {found:?}");
    found[0]
}

/// Every face that is not a plane.
pub fn curved_faces(body: &Body) -> Vec<FaceId> {
    body.face_ids()
        .filter(|&id| !matches!(body.face(id).unwrap().surface, Surface::Plane(_)))
        .collect()
}

/// Planar faces whose normal is square to z.
pub fn upright_planes(body: &Body) -> Vec<FaceId> {
    body.face_ids()
        .filter(|&id| match &body.face(id).unwrap().surface {
            Surface::Plane(s) => s.frame().z.z.abs() < 1e-9,
            _ => false,
        })
        .collect()
}

/// The face holding the surface point nearest `p`, among curved faces.
pub fn curved_at(body: &Body, p: [f64; 3]) -> FaceId {
    let p = DVec3::from_array(p);
    curved_faces(body)
        .into_iter()
        .find(|&f| {
            body.face(f)
                .unwrap()
                .surface
                .closest_point(p, &tol())
                .distance
                < 1e-6
        })
        .expect("no curved face there")
}

pub fn edge_at(body: &Body, p: [f64; 3]) -> mf_topo::EdgeId {
    let p = DVec3::from_array(p);
    body.edge_ids()
        .find(|&id| {
            let e = body.edge(id).unwrap();
            e.curve.eval(e.range.mid()).distance(p) < 1e-6
        })
        .expect("no edge there")
}

pub fn checked(r: Result<Body, OpsError>) -> Body {
    let body = r.unwrap_or_else(|e| panic!("{e}"));
    let defects = body.check(&tol());
    assert!(defects.is_empty(), "{defects:?}");
    body
}

pub fn close(what: &str, body: &Body, volume: f64, area: Option<f64>) {
    let p = mass_properties(body, 1e-11).unwrap();
    println!(
        "{what}: volume {} (expected {volume}), area {} (expected {area:?})",
        p.volume, p.area
    );
    assert!(
        (p.volume - volume).abs() <= 1e-9 * volume.abs(),
        "{what}: volume {} expected {volume}",
        p.volume
    );
    if let Some(area) = area {
        assert!(
            (p.area - area).abs() <= 1e-9 * area,
            "{what}: area {} expected {area}",
            p.area
        );
    }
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
            Resolution::Exact(SubShapeId::Edge(e))
        );
    }
    for v in body.vertex_ids() {
        let name = index.name_of_vertex(v).expect("vertex without a name");
        assert_eq!(index.vertex_by_name(name), Some(v));
    }
}

pub fn refused(r: Result<Body, OpsError>, words: &str) {
    match r {
        Ok(_) => panic!("accepted; expected an error about {words:?}"),
        Err(e) => {
            let text = e.to_string();
            println!("refused: {text}");
            assert!(text.contains(words), "{text:?} lacks {words:?}");
        }
    }
}
