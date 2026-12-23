//! Loading validates every index and cross-reference and never panics.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use mf_topo::*;
use proptest::prelude::*;

macro_rules! rejected {
    ($name:ident, |$d:ident| $change:expr) => {
        #[test]
        fn $name() {
            let mut $d = holed().data().clone();
            $change;
            assert!(matches!(
                Body::try_from($d.clone()),
                Err(TopoError::Structure { .. })
            ));
            let text = serde_json::to_string(&$d).unwrap();
            assert!(serde_json::from_str::<Body>(&text).is_err());
        }
    };
}

rejected!(edge_start_out_of_range, |d| d.edges[0].start =
    VertexId(999));
rejected!(edge_end_out_of_range, |d| d.edges[0].end =
    VertexId(u32::MAX));
rejected!(edge_range_reversed, |d| d.edges[0].range = span(1.0, 0.0));
rejected!(conic_range_over_a_period, |d| {
    let e = d
        .edges
        .iter_mut()
        .find(|e| matches!(e.curve, mf_geom::Curve3::Circle(_)))
        .unwrap();
    e.range.hi = 100.0;
});
rejected!(coedge_edge_out_of_range, |d| d.coedges[0].edge =
    Some(EdgeId(999)));
rejected!(coedge_without_edge_or_vertex, |d| d.coedges[0].edge = None);
rejected!(coedge_with_both, |d| d.coedges[0].vertex =
    Some(VertexId(0)));
rejected!(coedge_vertex_out_of_range, |d| {
    d.coedges[0].edge = None;
    d.coedges[0].vertex = Some(VertexId(999));
});
rejected!(coedge_loop_out_of_range, |d| d.coedges[0].loop_ =
    LoopId(999));
rejected!(next_out_of_range, |d| d.coedges[0].next = CoedgeId(999));
rejected!(prev_out_of_range, |d| d.coedges[0].prev = CoedgeId(999));
rejected!(next_not_inverse_of_prev, |d| d.coedges[0].next =
    CoedgeId(0));
rejected!(mate_out_of_range, |d| d.coedges[0].mate =
    Some(CoedgeId(999)));
rejected!(coedge_in_wrong_loop, |d| d.coedges[0].loop_ = LoopId(1));
rejected!(loop_face_out_of_range, |d| d.loops[0].face = FaceId(999));
rejected!(loop_first_out_of_range, |d| d.loops[0].first_coedge =
    CoedgeId(999));
rejected!(loop_first_in_other_loop, |d| d.loops[0].first_coedge =
    d.loops[1].first_coedge);
rejected!(face_loop_out_of_range, |d| d.faces[0].loops[0] =
    LoopId(999));
rejected!(face_without_loops, |d| d.faces[0].loops.clear());
rejected!(face_loop_listed_twice, |d| {
    let l = d.faces[0].loops[0];
    d.faces[0].loops.push(l);
});
rejected!(face_shell_out_of_range, |d| d.faces[0].shell = ShellId(999));
rejected!(shell_face_out_of_range, |d| d.shells[0].faces[0] =
    FaceId(999));
rejected!(shell_face_missing, |d| {
    d.shells[0].faces.pop();
});
rejected!(shell_face_twice, |d| d.shells[0].faces.push(FaceId(0)));
rejected!(empty_shell, |d| d.shells.push(Shell {
    faces: Vec::new(),
    void: false
}));
rejected!(pcurve_range_reversed, |d| d.coedges[0].pcurve_range =
    span(2.0, 1.0));

/// Replaces the `n`-th unsigned integer in a JSON tree.
fn poke(v: &mut serde_json::Value, n: &mut usize, new: u64) {
    match v {
        serde_json::Value::Number(x) if x.is_u64() => {
            if *n == 0 {
                *v = new.into();
            }
            *n = n.wrapping_sub(1);
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(|x| poke(x, n, new)),
        serde_json::Value::Object(o) => o.values_mut().for_each(|x| poke(x, n, new)),
        _ => {}
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn corrupted_indices_never_panic(
        edits in prop::collection::vec((0usize..400, prop_oneof![0u64..80, Just(u64::MAX)]), 1..6)
    ) {
        let mut v = serde_json::to_value(holed()).unwrap();
        for (mut at, new) in edits {
            poke(&mut v, &mut at, new);
        }
        if let Ok(b) = serde_json::from_value::<Body>(v) {
            // Sound structure: every query and the checker must cope.
            let _ = b.check(&tol());
            let _ = b.bounding_box();
            for f in b.face_ids() {
                let _ = b.edges_of_face(f);
            }
        }
    }

    #[test]
    fn huge_or_odd_pcurve_numbers_never_hang(
        which in 0usize..28,
        value in prop_oneof![Just(1e300), Just(-1e300), Just(1e9), Just(0.0), -10.0f64..10.0]
    ) {
        let mut d = holed().data().clone();
        let n = d.coedges.len();
        d.coedges[which % n].pcurve_range.hi = value;
        if let Ok(b) = Body::try_from(d) {
            let _ = b.check(&tol());
        }
    }
}
