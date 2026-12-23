//! Round trips of every primitive, hostile contents, and the checker on
//! corrupted curved bodies.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use mf_math::{DAffine2, DVec2, Frame};
use mf_topo::{Body, BodyData, DefectKind};
use proptest::prelude::*;

fn kinds(d: BodyData) -> Vec<DefectKind> {
    Body::try_from(d)
        .unwrap()
        .check(&tol())
        .into_iter()
        .map(|d| d.kind)
        .collect()
}

#[test]
fn flipped_sense_on_every_face_of_every_primitive() {
    for (name, b) in all(Frame::world()) {
        for i in 0..b.face_ids().len() {
            let mut d = b.data().clone();
            d.faces[i].reversed = true;
            assert!(kinds(d).contains(&DefectKind::LoopOrientation), "{name}");
        }
    }
}

#[test]
fn moved_vertex_on_every_primitive() {
    for (name, b) in all(Frame::world()) {
        let mut d = b.data().clone();
        d.vertices[0].point.x += 0.01;
        assert!(!kinds(d).is_empty(), "{name}");
    }
}

#[test]
fn shifted_pcurve_on_every_coedge() {
    let shift = DAffine2::from_translation(DVec2::new(0.02, 0.03));
    for (name, b) in all(Frame::world()) {
        for c in b.coedge_ids() {
            let mut d = b.data().clone();
            let co = &mut d.coedges[c.index()];
            co.pcurve = co.pcurve.transformed(&shift, &tol()).unwrap();
            let k = kinds(d);
            assert!(
                k.contains(&DefectKind::PcurveMismatch),
                "{name} coedge {c}: {k:?}"
            );
        }
    }
}

#[test]
fn missing_pole_coedge_leaves_a_gap() {
    let (_, sphere) = all(Frame::world()).swap_remove(5);
    let mut d = sphere.data().clone();
    // Remove the south pole coedge and relink the other three.
    d.coedges.remove(0);
    for (i, c) in d.coedges.iter_mut().enumerate() {
        c.next = mf_topo::CoedgeId(((i + 1) % 3) as u32);
        c.prev = mf_topo::CoedgeId(((i + 2) % 3) as u32);
        c.mate = c.mate.map(|m| mf_topo::CoedgeId(m.0 - 1));
    }
    d.loops[0].first_coedge = mf_topo::CoedgeId(0);
    assert!(kinds(d).contains(&DefectKind::LoopOpenInParameterSpace));
}

#[test]
fn round_trip_of_every_primitive() {
    for (name, b) in all(Frame::world()) {
        let text = serde_json::to_string(&b).unwrap();
        let back: Body = serde_json::from_str(&text).unwrap();
        assert_eq!(back, b, "{name}");
        assert_eq!(back.check(&tol()), vec![], "{name}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn round_trip_is_exact_anywhere(f in frames()) {
        for (name, b) in all(f) {
            let text = serde_json::to_string(&b).unwrap();
            let back: Body = serde_json::from_str(&text).unwrap();
            prop_assert_eq!(&back, &b, "{}", name);
        }
    }

    #[test]
    fn out_of_range_ids_are_errors(which in 0usize..8, field in 0usize..9, at in any::<usize>(), extra in 0u32..1000) {
        let (_, b) = all(Frame::world()).swap_remove(which);
        let mut d = b.data().clone();
        let c = at % d.coedges.len();
        match field {
            0 => d.coedges[c].next.0 = d.coedges.len() as u32 + extra,
            1 => d.coedges[c].prev.0 = d.coedges.len() as u32 + extra,
            2 => d.coedges[c].loop_.0 = d.loops.len() as u32 + extra,
            3 => d.coedges[c].mate = Some(mf_topo::CoedgeId(d.coedges.len() as u32 + extra)),
            4 => d.coedges[c].vertex = Some(mf_topo::VertexId(d.vertices.len() as u32 + extra)),
            5 => {
                let i = at % d.edges.len();
                d.edges[i].start.0 = d.vertices.len() as u32 + extra;
            }
            6 => {
                let i = at % d.faces.len();
                d.faces[i].shell.0 = d.shells.len() as u32 + extra;
            }
            7 => d.shells[0].faces[0].0 = d.faces.len() as u32 + extra,
            _ => d.loops[0].face.0 = d.faces.len() as u32 + extra,
        }
        let text = serde_json::to_string(&d).unwrap();
        prop_assert!(serde_json::from_str::<Body>(&text).is_err());
        prop_assert!(Body::try_from(d).is_err());
    }

    #[test]
    fn shuffled_ids_never_panic(
        which in 0usize..8,
        edits in prop::collection::vec((0usize..6, any::<usize>(), 0u32..14), 1..5),
    ) {
        let (_, b) = all(Frame::world()).swap_remove(which);
        let mut d = b.data().clone();
        for (field, at, new) in edits {
            let c = at % d.coedges.len();
            let e = at % d.edges.len();
            match field {
                0 => d.coedges[c].mate = Some(mf_topo::CoedgeId(new)),
                1 => d.coedges[c].edge = Some(mf_topo::EdgeId(new)),
                2 => d.edges[e].start.0 = new,
                3 => d.edges[e].end.0 = new,
                4 => d.coedges[c].reversed = new % 2 == 0,
                _ => d.coedges[c].vertex = Some(mf_topo::VertexId(new)),
            }
        }
        if let Ok(b) = Body::try_from(d) {
            let _ = b.check(&tol());
            let _ = b.transformed(&mf_math::Transform::IDENTITY, &tol());
        }
    }
}
