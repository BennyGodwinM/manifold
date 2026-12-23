//! Shapes and checks shared by the boolean tests.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use mf_math::{DVec3, Frame, Tol};
use mf_ops::{BooleanOptions, OpsError, mass_properties, primitives};
use mf_topo::Body;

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

pub fn block(origin: [f64; 3], size: [f64; 3]) -> Body {
    primitives::block(at(origin), size[0], size[1], size[2], &tol()).unwrap()
}

pub fn cyl_z(origin: [f64; 3], r: f64, h: f64) -> Body {
    primitives::cylinder(at(origin), r, h, &tol()).unwrap()
}

pub fn cyl(origin: [f64; 3], axis: DVec3, r: f64, h: f64) -> Body {
    let x = if axis.x.abs() < 0.9 {
        DVec3::X
    } else {
        DVec3::Y
    };
    let f = Frame::from_origin_zx(DVec3::from_array(origin), axis, x, &tol()).unwrap();
    primitives::cylinder(f, r, h, &tol()).unwrap()
}

pub fn sphere(origin: [f64; 3], r: f64) -> Body {
    primitives::sphere(at(origin), r, &tol()).unwrap()
}

pub fn torus(origin: [f64; 3], major: f64, minor: f64) -> Body {
    primitives::torus(at(origin), major, minor, &tol()).unwrap()
}

type Operation = fn(&Body, &Body, &Tol, &BooleanOptions) -> Result<Body, OpsError>;

pub fn run(op: Operation, a: &Body, b: &Body) -> Body {
    let r = op(a, b, &tol(), &BooleanOptions::default()).unwrap_or_else(|e| panic!("{e}"));
    let defects = r.check(&tol());
    assert!(defects.is_empty(), "{defects:?}");
    r
}

pub fn close_to(what: &str, body: &Body, volume: f64, area: f64, rel: f64) {
    let p = mass_properties(body, 1e-11).unwrap();
    println!(
        "{what}: volume {} (expected {volume}), area {} (expected {area})",
        p.volume, p.area
    );
    assert!(
        (p.volume - volume).abs() <= rel * volume.abs(),
        "{what}: volume {} expected {volume}, relative {:e}",
        p.volume,
        (p.volume - volume) / volume
    );
    assert!(
        (p.area - area).abs() <= rel * area.abs(),
        "{what}: area {} expected {area}, relative {:e}",
        p.area,
        (p.area - area) / area
    );
}

pub fn close(what: &str, body: &Body, volume: f64, area: f64) {
    close_to(what, body, volume, area, 1e-9);
}
