//! Drawing the hovered and selected elements over the picture: faces filled
//! translucent, edges thickened, vertices as dots.

use egui::{Color32, Painter, Shape, Stroke};
use std::sync::Arc;

use glam::DVec3;
use mf_feat::FeatureOutput;
use mf_topo::name::SubShapeName;

use super::{Picks, Placed, SubElement, View};
use crate::state::AppState;
use crate::theme::Look;

fn number(state: &AppState, key: &str) -> f32 {
    state.config.settings.get_float(key).unwrap_or_default() as f32
}

/// `through` also fills the parts of a face that are turned away, so that what
/// the keyboard highlights is seen wherever it is.
fn one(
    painter: &Painter,
    state: &mut AppState,
    view: &View,
    element: &SubElement,
    color: Color32,
    through: bool,
) {
    let placed = Picks::placed(state);
    let Some(placed) = placed.iter().find(|p| p.owner == element.owner) else {
        return;
    };
    draw(painter, state, view, placed, element, color, through);
}

fn draw(
    painter: &Painter,
    state: &mut AppState,
    view: &View,
    placed: &Placed,
    element: &SubElement,
    color: Color32,
    through: bool,
) {
    let opacity = number(state, "view.pick.face_opacity");
    let width = number(state, "view.pick.edge_width");
    let dot = number(state, "view.pick.vertex_size") / 2.0;
    let Some(solid) = state.picks.cache.get(placed) else {
        return;
    };
    let mesh = &solid.mesh;
    let world = |p: [f32; 3]| {
        let p = DVec3::new(p[0].into(), p[1].into(), p[2].into());
        placed.transform.transform_point3(p)
    };
    match &element.name {
        SubShapeName::Face(name) => {
            let Some(face) = solid.names.face_by_name(name) else {
                return;
            };
            let Some((_, range)) = mesh.face_ranges.iter().find(|(f, _)| *f == face) else {
                return;
            };
            let fill = color.gamma_multiply(opacity);
            let forward = view.camera.forward();
            let mut shape = egui::Mesh::default();
            let indices = mesh
                .indices
                .get(range.start as usize..range.end as usize)
                .unwrap_or(&[]);
            for t in indices.as_chunks::<3>().0 {
                let corner = |i: u32| mesh.positions.get(i as usize).copied().map(world);
                let (Some(a), Some(b), Some(c)) = (corner(t[0]), corner(t[1]), corner(t[2])) else {
                    continue;
                };
                // Triangles turned away are on the far side.
                let towards = match view.camera.projection {
                    mf_render::Projection::Perspective => view.camera.eye - a,
                    mf_render::Projection::Parallel => -forward,
                };
                if !through && (b - a).cross(c - a).dot(towards) <= 0.0 {
                    continue;
                }
                let (Some(a), Some(b), Some(c)) = (view.screen(a), view.screen(b), view.screen(c))
                else {
                    continue;
                };
                let base = shape.vertices.len() as u32;
                for p in [a, b, c] {
                    shape.colored_vertex(p, fill);
                }
                shape.add_triangle(base, base + 1, base + 2);
            }
            painter.add(Shape::mesh(shape));
        }
        SubShapeName::Edge(name) => {
            let Some(edge) = solid.names.edge_by_name(name) else {
                return;
            };
            let Some((_, range)) = mesh.edge_ranges.iter().find(|(e, _)| *e == edge) else {
                return;
            };
            let lines = mesh
                .edge_lines
                .get(range.start as usize..range.end as usize)
                .unwrap_or(&[]);
            for [a, b] in lines.as_chunks::<2>().0 {
                if let (Some(a), Some(b)) = (view.screen(world(*a)), view.screen(world(*b))) {
                    painter.line_segment([a, b], Stroke::new(width, color));
                    painter.circle_filled(b, width / 2.0, color);
                }
            }
        }
        SubShapeName::Vertex(name) => {
            let vertex = solid.names.vertex_by_name(name);
            let found = vertex.and_then(|v| solid.body.vertex(v));
            let at = found.and_then(|v| view.screen(placed.transform.transform_point3(v.point)));
            if let Some(at) = at {
                painter.circle_filled(at, dot, color);
            }
        }
    }
}

/// What the open panel's reference fields name. A dress-up consumes its own
/// edges and faces, so they are drawn from the solid the reference names.
fn references(painter: &Painter, state: &mut AppState, view: &View, color: Color32) {
    let named = crate::panel::referenced(state);
    if named.is_empty() {
        return;
    }
    let placed = Picks::placed(state);
    let edited = state.panel.as_ref().and_then(|p| p.node);
    for (node, name) in named {
        let open = state.session.active();
        // A stored reference names the feature that made the element; the
        // edited feature finds it in the solid before it.
        let node = open
            .zip(edited)
            .and_then(|(d, consumer)| d.document().reference_source(consumer, node))
            .unwrap_or(node);
        let body = open.and_then(|d| match d.document().output_as::<FeatureOutput>(node) {
            Some(FeatureOutput::Solid(body)) => Some(Arc::clone(body)),
            _ => None,
        });
        let Some((body, stands)) = body.zip(placed.first()) else {
            continue;
        };
        let before = Placed {
            solid: node,
            body,
            ..stands.clone()
        };
        let element = SubElement {
            owner: before.owner,
            solid: node,
            feature: node,
            name,
            planar: false,
        };
        draw(painter, state, view, &before, &element, color, true);
    }
}

/// The selected elements, what the panel names, then the hovered one.
pub fn show(painter: &Painter, state: &mut AppState, look: &Look, view: &View) {
    for element in state.picks.selected.clone() {
        one(painter, state, view, &element, look.c.select3d, false);
    }
    references(painter, state, view, look.c.select3d);
    if let Some(element) = state.picks.hover.clone() {
        let through = state.picks.cycle.is_some();
        one(painter, state, view, &element, look.c.hover3d, through);
    }
}
