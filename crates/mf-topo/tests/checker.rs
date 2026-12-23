//! The checker accepts good bodies and names what is wrong with bad ones.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use mf_geom::{Curve2, ParamCurve};
use mf_math::{DAffine2, DVec2, DVec3, Frame};
use mf_topo::{Body, BodyBuilder, BodyKind, CoedgeId, DefectKind as K, Entity, LoopId, TopoError};

fn shift_pcurve(c: &Curve2, by: DVec2) -> Curve2 {
    c.transformed(&DAffine2::from_translation(by), &tol())
        .unwrap()
}

#[test]
fn good_bodies_have_no_defects() {
    for b in [cube(), holed(), hollow()] {
        assert_eq!(b.check(&tol()), vec![]);
    }
}

#[test]
fn hole_gives_genus_one() {
    let b = holed();
    let s = b.shell_ids().next().unwrap();
    assert_eq!(b.shell_counts(s), (10, 15, 7, 9));
    assert_eq!(b.shell_euler(s), 0);
    assert_eq!(b.shell_genus(s), Some(1));
}

#[test]
fn cavity_is_a_void_shell() {
    let b = hollow();
    let voids: Vec<bool> = b.shell_ids().map(|s| b.shell(s).unwrap().void).collect();
    assert_eq!(voids, [false, true]);
    let v: f64 = b
        .shell_ids()
        .map(|s| mf_topo::integrate::shell_volume(&b, s).unwrap())
        .sum();
    assert!((v - (1000.0 - 24.0)).abs() < 1e-9);
}

#[test]
fn wrong_vertex_position() {
    let mut d = cube().data().clone();
    d.vertices[3].point.x += 1e-3;
    let k = defects(d);
    assert!(k.contains(&K::VertexOffCurve), "{k:?}");
}

#[test]
fn flipped_face_sense() {
    let mut d = cube().data().clone();
    d.faces[2].reversed = true;
    let b = Body::try_from(d).unwrap();
    let found = b.check(&tol());
    assert!(found.iter().any(|d| d.kind == K::LoopOrientation
        && d.entity == Entity::Loop(b.face(mf_topo::FaceId(2)).unwrap().loops[0])));
}

#[test]
fn pcurve_shifted_off_its_edge() {
    let mut d = cube().data().clone();
    d.coedges[5].pcurve = shift_pcurve(&d.coedges[5].pcurve, DVec2::new(0.01, 0.0));
    let b = Body::try_from(d).unwrap();
    let found = b.check(&tol());
    assert!(
        found
            .iter()
            .any(|d| d.kind == K::PcurveMismatch && d.entity == Entity::Coedge(CoedgeId(5)))
    );
    assert!(found.iter().any(|d| d.kind == K::LoopOpenInParameterSpace));
}

#[test]
fn missing_face_leaves_edges_used_once() {
    let mut b = BodyBuilder::new(BodyKind::Solid);
    add_box(&mut b, Frame::world(), DVec3::ZERO, DVec3::ONE, None, false);
    let good = b.build(&tol()).unwrap();
    let mut d = good.data().clone();
    // Drop the last face with its loop and four coedges.
    d.faces.pop();
    d.loops.pop();
    d.coedges.truncate(d.coedges.len() - 4);
    d.shells[0].faces.pop();
    let left = d.coedges.len();
    for c in &mut d.coedges {
        if c.mate.is_some_and(|m| m.index() >= left) {
            c.mate = None;
        }
    }
    let k = defects(d);
    assert_eq!(k.iter().filter(|&&k| k == K::EdgeUseCount).count(), 4);
}

#[test]
fn same_faces_as_a_sheet_are_fine() {
    let good = try_build(Frame::world(), DVec3::ONE, None, BodyKind::Sheet).unwrap();
    assert_eq!(good.check(&tol()), vec![]);
}

#[test]
fn coedge_with_wrong_mate() {
    let mut d = cube().data().clone();
    let other = d.coedges[0].mate.unwrap();
    let wrong = (1..d.coedges.len() as u32)
        .map(CoedgeId)
        .find(|&c| c != other)
        .unwrap();
    d.coedges[0].mate = Some(wrong);
    let found = Body::try_from(d).unwrap().check(&tol());
    assert!(
        found
            .iter()
            .any(|d| d.kind == K::MateMismatch && d.entity == Entity::Coedge(CoedgeId(0)))
    );
}

#[test]
fn coedge_without_mate() {
    let mut d = cube().data().clone();
    d.coedges[0].mate = None;
    assert!(defects(d).contains(&K::MateMismatch));
}

#[test]
fn mates_running_the_same_way() {
    let mut d = cube().data().clone();
    d.coedges[0].reversed = !d.coedges[0].reversed;
    assert!(defects(d).contains(&K::MateSameSense));
}

#[test]
fn inner_loop_with_wrong_winding() {
    let good = holed();
    let top_hole: LoopId = good.face(mf_topo::FaceId(1)).unwrap().loops[1];
    let c = good.coedges_of_loop(top_hole).next().unwrap();
    let mut d = good.data().clone();
    let co = &mut d.coedges[c.index()];
    co.pcurve = co.pcurve.reversed();
    co.pcurve_range = span(-co.pcurve_range.hi, -co.pcurve_range.lo);
    co.reversed = !co.reversed;
    let found = Body::try_from(d).unwrap().check(&tol());
    assert!(
        found
            .iter()
            .any(|d| d.kind == K::LoopOrientation && d.entity == Entity::Loop(top_hole))
    );
}

#[test]
fn loop_that_is_not_connected() {
    let mut d = cube().data().clone();
    let c = &mut d.coedges[0];
    c.reversed = !c.reversed;
    assert!(defects(d).contains(&K::LoopNotConnected));
}

#[test]
fn loop_winding_round_a_period_needs_a_seam() {
    let good = holed();
    let face = good.face(mf_topo::FaceId(6)).unwrap();
    let c = good.coedges_of_loop(face.loops[0]).nth(1).unwrap();
    let mut d = good.data().clone();
    // Shorten one rim pcurve: the loop no longer closes.
    d.coedges[c.index()].pcurve_range.hi -= 0.5;
    let k = defects(d);
    assert!(k.contains(&K::LoopOpenInParameterSpace), "{k:?}");
}

#[test]
fn pcurve_shifted_by_a_whole_period_is_accepted() {
    let good = holed();
    let face = good.face(mf_topo::FaceId(6)).unwrap();
    let c = good.coedges_of_loop(face.loops[0]).nth(2).unwrap();
    let mut d = good.data().clone();
    d.coedges[c.index()].pcurve = shift_pcurve(
        &d.coedges[c.index()].pcurve,
        DVec2::new(std::f64::consts::TAU, 0.0),
    );
    assert_eq!(defects(d), vec![]);
}

#[test]
fn wrong_void_flag() {
    let mut d = hollow().data().clone();
    d.shells[1].void = false;
    assert!(defects(d).contains(&K::ShellOrientation));
}

#[test]
fn inside_out_solid() {
    let mut b = BodyBuilder::new(BodyKind::Solid);
    add_box(&mut b, Frame::world(), DVec3::ZERO, DVec3::ONE, None, true);
    let Err(TopoError::Invalid(found)) = b.build(&tol()) else {
        panic!("inside-out box must not build");
    };
    assert!(found.iter().any(|d| d.kind == K::ShellOrientation));
}

#[test]
fn void_outside_the_outer_shell() {
    let mut b = BodyBuilder::new(BodyKind::Solid);
    let f = Frame::world();
    add_box(&mut b, f, DVec3::ZERO, DVec3::ONE, None, false);
    add_box(&mut b, f, DVec3::splat(5.0), DVec3::ONE, None, true);
    assert!(matches!(b.build(&tol()), Err(TopoError::Invalid(_))));
}

#[test]
fn shell_that_is_not_connected() {
    let mut d = hollow().data().clone();
    let second = d.shells.pop().unwrap();
    for &f in &second.faces {
        d.faces[f.index()].shell = mf_topo::ShellId(0);
    }
    d.shells[0].faces.extend(second.faces);
    assert!(defects(d).contains(&K::ShellNotConnected));
}

#[test]
fn unused_vertex() {
    let mut d = cube().data().clone();
    d.vertices.push(mf_topo::Vertex { point: DVec3::ZERO });
    assert_eq!(defects(d), vec![K::Unused]);
}

#[test]
fn unused_edge() {
    let mut d = cube().data().clone();
    let e = d.edges[0].clone();
    d.edges.push(e);
    let k = defects(d);
    assert!(k.contains(&K::Unused), "{k:?}");
}

#[test]
fn degenerate_edge() {
    let mut d = cube().data().clone();
    d.edges[0].range.hi = d.edges[0].range.lo;
    assert!(defects(d).contains(&K::DegenerateEdge));
}

#[test]
fn empty_body() {
    let b = BodyBuilder::new(BodyKind::Solid).build(&tol());
    assert!(matches!(b, Err(TopoError::Invalid(d)) if d[0].kind == K::Empty));
}

#[test]
fn defects_name_their_entity() {
    let mut d = cube().data().clone();
    d.vertices[0].point.z += 1.0;
    let found = Body::try_from(d).unwrap().check(&tol());
    let text = found[0].to_string();
    assert!(text.starts_with("vertex 0: VertexOffCurve"), "{text}");
}

#[test]
fn builder_reports_unknown_references() {
    let mut b = BodyBuilder::new(BodyKind::Solid);
    b.add_loop(mf_topo::FaceId(7), Vec::new());
    assert!(matches!(b.build(&tol()), Err(TopoError::Structure { .. })));
}

#[test]
fn tolerance_decides() {
    let mut d = cube().data().clone();
    d.vertices[0].point.x += 1e-4;
    let b = Body::try_from(d).unwrap();
    assert!(!b.check(&tol()).is_empty());
    assert!(b.check(&mf_math::Tol::new(1e-2, 1e-11)).is_empty());
}
