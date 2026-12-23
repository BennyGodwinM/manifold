//! Picking faces, edges and vertices.

use super::*;
use glam::DVec3;
use mf_topo::name::SubShapeName;

use crate::pick::SubKind;

/// Where an element lies: the mean of the corners it names.
fn place(h: &mut Harness, element: &crate::pick::SubElement) -> DVec3 {
    let placed = crate::pick::Picks::placed(&mut h.app.state);
    let solid = h.app.state.picks.cache.get(&placed[0]).unwrap();
    let body = &solid.body;
    let points: Vec<DVec3> = match &element.name {
        SubShapeName::Vertex(n) => {
            let v = solid.names.vertex_by_name(n).unwrap();
            vec![body.vertex(v).unwrap().point]
        }
        SubShapeName::Edge(n) => {
            let edge = body.edge(solid.names.edge_by_name(n).unwrap()).unwrap();
            [edge.start, edge.end]
                .iter()
                .map(|&v| body.vertex(v).unwrap().point)
                .collect()
        }
        SubShapeName::Face(n) => {
            let face = solid.names.face_by_name(n).unwrap();
            let edges = body.edges_of_face(face);
            edges
                .iter()
                .flat_map(|&e| {
                    let e = body.edge(e).unwrap();
                    [e.start, e.end]
                })
                .map(|v| body.vertex(v).unwrap().point)
                .collect()
        }
    };
    let sum: DVec3 = points.iter().sum();
    placed[0]
        .transform
        .transform_point3(sum / points.len() as f64)
}

#[test]
fn clicks_select_the_face_edge_and_vertex_under_them() {
    let mut h = block();
    // The block stands on the origin or is centred on it.
    let placed = crate::pick::Picks::placed(&mut h.app.state);
    let lo = placed[0]
        .corners
        .iter()
        .copied()
        .reduce(DVec3::min)
        .unwrap();
    let hi = placed[0]
        .corners
        .iter()
        .copied()
        .reduce(DVec3::max)
        .unwrap();
    let middle = (lo + hi) / 2.0;
    let cases = [
        (SubKind::Face, [middle.x, middle.y, hi.z]),
        (SubKind::Edge, [hi.x, middle.y, hi.z]),
        (SubKind::Vertex, [hi.x, hi.y, hi.z]),
    ];
    for (kind, point) in cases {
        let target = seen(&h, point);
        h.time += 1.0;
        h.frame(vec![Event::PointerMoved(target)]);
        h.settle();
        let hovered = h.app.state.picks.hover.clone().expect("a hover");
        h.click(target);
        let selected = h.app.state.picks.selected.clone();
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].kind(), kind);
        assert!(selected[0].same(&hovered), "hover and click agree");
        let at = place(&mut h, &selected[0]);
        assert!(
            at.distance(DVec3::from_array(point)) < 1e-6,
            "{kind:?} {at}"
        );
    }
    // Ctrl adds, and takes out again.
    let face = seen(&h, [middle.x, middle.y, hi.z]);
    click_with(&mut h, face, Modifiers::COMMAND);
    assert_eq!(h.app.state.picks.selected.len(), 2);
    click_with(&mut h, face, Modifiers::COMMAND);
    assert_eq!(h.app.state.picks.selected.len(), 1);

    // The filter restricts: without vertices a corner gives an edge, without
    // edges too it gives the face.
    let corner = seen(&h, [hi.x - 0.2, hi.y - 0.2, hi.z]);
    h.key(Key::Num3, Modifiers::ALT);
    h.time += 1.0;
    h.click(corner);
    assert_eq!(h.app.state.picks.selected[0].kind(), SubKind::Edge);
    h.click_on("Edges");
    h.time += 1.0;
    h.click(corner);
    assert_eq!(h.app.state.picks.selected[0].kind(), SubKind::Face);
    h.click_on("Faces");
    h.time += 1.0;
    h.click(corner);
    assert!(h.app.state.picks.selected.is_empty());
}

#[test]
fn the_keyboard_reaches_every_face_edge_and_vertex() {
    let mut h = block();
    let viewport = h.app.viewport_rect.unwrap().center();
    h.click(viewport);
    let mut seen_names = std::collections::BTreeSet::new();
    let mut counts = [0; 3];
    for _ in 0..26 {
        h.key(Key::CloseBracket, Modifiers::NONE);
        let element = h.app.state.picks.hover.clone().expect("a highlight");
        if seen_names.insert(element.name.clone()) {
            counts[element.kind() as usize] += 1;
        }
    }
    assert_eq!(counts, [6, 12, 8]);
    h.key(Key::Enter, Modifiers::NONE);
    assert_eq!(
        h.app.state.picks.selected.len(),
        1,
        "{}",
        h.app.state.prompt
    );
    h.key(Key::OpenBracket, Modifiers::NONE);
    let back = h.app.state.prompt.clone();
    h.key(Key::Enter, Modifiers::SHIFT);
    let picks = &h.app.state.picks;
    let state = (back, picks.cycle, &picks.hover, &h.app.state.prompt);
    assert_eq!(picks.selected.len(), 2, "{state:#?}");
}
