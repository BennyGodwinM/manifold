//! Face names of swept solids.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod sweep_common;

use std::collections::BTreeSet;
use std::f64::consts::TAU;

use mf_math::DVec2;
use mf_ops::sweep::{Profile, extrude, revolve};
use mf_topo::{Body, FaceName, Role};
use sweep_common::*;

fn names(b: &Body) -> BTreeSet<FaceName> {
    assert_body(b);
    b.face_ids()
        .map(|f| b.face(f).unwrap().name.unwrap())
        .collect()
}

fn sides(b: &Body) -> Vec<u64> {
    names(b)
        .iter()
        .filter(|n| n.origin.role == Role::Side)
        .map(|n| n.origin.element)
        .collect()
}

fn part(s: f64) -> Profile {
    let mut p = slot(6.0 * s, 2.0 * s);
    p.holes.push(circle(v(3.0 * s, 0.0), 0.5 * s, 40));
    p.holes.push(chain(&rect(0.0, -s * 0.5, s, s * 0.5), 50));
    p
}

#[test]
fn extrusion_names_follow_the_elements() {
    let f = tilted();
    let t = tol();
    let reference = names(&extrude(&part(1.0), f, 0.0, 2.0, None, 0.0, &t).unwrap());
    let keyed: Vec<u64> = reference
        .iter()
        .filter(|n| n.origin.role == Role::Side)
        .map(|n| n.origin.element)
        .collect();
    assert_eq!(keyed, [1, 2, 3, 4, 40, 50, 51, 52, 53]);
    assert!(reference.contains(&FaceName::new(0, Role::StartCap, 0)));
    assert!(reference.contains(&FaceName::new(0, Role::EndCap, 0)));
    for (s, a, b, draft) in [
        (3.0, 0.0, 2.0, 0.0),
        (1.0, -5.0, 1.0, 0.0),
        (2.0, 1.0, 1.5, 0.05),
    ] {
        let body = extrude(&part(s), f, a, b, None, draft, &t).unwrap();
        assert_eq!(names(&body), reference);
    }
}

#[test]
fn revolution_names_follow_the_elements() {
    let f = tilted();
    let t = tol();
    let shaft = |s: f64| {
        polygon(&[
            v(0.0, 0.0),
            v(4.0 * s, 0.0),
            v(4.0 * s, s),
            v(2.0 * s, s),
            v(2.0 * s, 3.0 * s),
            v(0.0, 3.0 * s),
        ])
    };
    let turn =
        |s: f64, angle: f64| revolve(&shaft(s), f, DVec2::ZERO, DVec2::Y, 0.0, angle, &t).unwrap();
    // The last curve lies on the axis and sweeps no face.
    assert_eq!(sides(&turn(1.0, TAU)), [1, 2, 3, 4, 5]);
    assert_eq!(names(&turn(1.0, TAU)), names(&turn(5.0, TAU)));
    assert_eq!(names(&turn(1.0, 1.0)), names(&turn(0.2, 4.0)));
    let partial = names(&turn(1.0, 1.0));
    assert_eq!(partial.len(), 7);
    assert!(partial.is_superset(&names(&turn(1.0, TAU))));
}

#[test]
fn a_shared_element_gets_pieces() {
    let mut p = polygon(&rect(0.0, 0.0, 4.0, 4.0));
    for c in &mut p.outer {
        c.element = 7;
    }
    let body = extrude(&p, tilted(), 0.0, 1.0, None, 0.0, &tol()).unwrap();
    let pieces: Vec<u32> = names(&body)
        .iter()
        .filter(|n| n.origin.role == Role::Side)
        .map(|n| n.piece)
        .collect();
    assert_eq!(pieces, [1, 2, 3, 4]);
}
