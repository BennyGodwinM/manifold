//! Option validation and errors.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use mf_math::Frame;
use mf_tess::{LodSet, TessError, TessOptions, tessellate};

fn refused(o: TessOptions) {
    let body = primitive(0, Frame::world(), 1.0, 0.5, 0.5);
    assert!(matches!(
        tessellate(&body, &o),
        Err(TessError::InvalidOptions(_))
    ));
}

#[test]
fn bad_options_are_refused() {
    let d = TessOptions::default();
    for x in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        refused(TessOptions { chord_tol: x, ..d });
        refused(TessOptions { angle_tol: x, ..d });
        refused(TessOptions {
            max_edge_len: Some(x),
            ..d
        });
    }
    refused(TessOptions {
        angle_tol: 4.0,
        ..d
    });
    refused(TessOptions {
        min_segments_per_circle: 2,
        ..d
    });
    refused(TessOptions {
        max_points_per_face: 3,
        ..d
    });
}

#[test]
fn tiny_edge_limit_is_bounded_by_the_cap() {
    let body = primitive(0, Frame::world(), 100.0, 0.5, 0.5);
    let o = TessOptions {
        max_edge_len: Some(1e-9),
        max_points_per_face: 256,
        ..TessOptions::default()
    };
    let m = tessellate(&body, &o).unwrap();
    assert_solid(&m, &body);
}

#[test]
fn lod_sets_are_checked() {
    assert!(LodSet::new(Vec::new()).is_err());
    assert!(LodSet::new(vec![options(1.0), options(0.1)]).is_err());
    assert!(LodSet::new(vec![options(-1.0)]).is_err());
    let set = LodSet::new(vec![options(0.1), options(1.0)]).unwrap();
    assert_eq!(set.levels().len(), 2);
    assert_eq!(LodSet::default().levels().len(), 3);
    TessOptions::default().validate().unwrap();
}
