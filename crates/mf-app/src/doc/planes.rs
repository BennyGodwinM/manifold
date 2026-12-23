//! Reference planes as outlined, tinted rectangles sized to the model.

use std::collections::HashSet;

use glam::DVec3;
use mf_doc::{DocKind, Node, NodeId, Value};
use mf_feat::kinds;
use mf_math::{Frame, Tol};
use mf_render::{Bounds, Quad};
use mf_session::OpenDocument;

/// Set in the pick id of a plane; the rest is the node id.
pub const PICK_BIT: u32 = 0x8000_0000;

/// How planes are drawn; colours are sRGB with alpha.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlaneStyle {
    pub fill: [f32; 4],
    pub line: [f32; 4],
    pub selected: [f32; 4],
    pub hovered: [f32; 4],
    /// Smallest half-size in millimetres.
    pub min_size: f64,
    /// Size relative to the model.
    pub margin: f64,
}

/// The pick id of a plane node.
pub fn pick_id(node: NodeId) -> Option<u32> {
    u32::try_from(node.0)
        .ok()
        .filter(|&n| n < PICK_BIT)
        .map(|n| n | PICK_BIT)
}

/// The node of a plane's pick id.
pub fn node_of(pick: u32) -> Option<NodeId> {
    (pick & PICK_BIT != 0).then(|| NodeId(u64::from(pick & !PICK_BIT)))
}

/// A vector parameter of a plane, or its default.
fn vector(node: &Node, name: &str, default: [f64; 3]) -> DVec3 {
    match node.params.value(name) {
        Some(Value::Point(p) | Value::Vector(p)) => DVec3::from_array(*p),
        _ => DVec3::from_array(default),
    }
}

fn frame(node: &Node, tol: &Tol) -> Option<Frame> {
    Frame::from_origin_zx(
        vector(node, "origin", [0.0; 3]),
        vector(node, "normal", [0.0, 0.0, 1.0]),
        vector(node, "x_direction", [1.0, 0.0, 0.0]),
        tol,
    )
    .ok()
}

/// A rectangle around the model as seen along the normal, and never smaller
/// than the set size around the plane's origin.
fn corners(frame: &Frame, model: Option<Bounds>, style: &PlaneStyle) -> [DVec3; 4] {
    let mut low = [0.0f64; 2];
    let mut high = [0.0f64; 2];
    for corner in model.into_iter().flat_map(Bounds::corners) {
        let from = corner - frame.origin;
        let at = [from.dot(frame.x), from.dot(frame.y)];
        for ((low, high), at) in low.iter_mut().zip(&mut high).zip(at) {
            *low = low.min(at);
            *high = high.max(at);
        }
    }
    let side = |low: f64, high: f64| {
        let pad = (high - low) * (style.margin - 1.0) / 2.0;
        (
            (low - pad).min(-style.min_size),
            (high + pad).max(style.min_size),
        )
    };
    let ((u0, u1), (v0, v1)) = (side(low[0], high[0]), side(low[1], high[1]));
    let at = |u: f64, v: f64| frame.origin + frame.x * u + frame.y * v;
    [at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1)]
}

/// The visible planes of a part. `model` is the box of the visible solids.
pub fn quads(
    open: &OpenDocument,
    model: Option<Bounds>,
    style: &PlaneStyle,
    hovered: &HashSet<NodeId>,
) -> Vec<Quad> {
    let doc = open.document();
    if doc.kind() != DocKind::Part || !doc.node(doc.root()).is_some_and(|r| r.visible) {
        return Vec::new();
    }
    let t = doc.tolerance();
    let tol = Tol {
        linear: t.linear,
        angular: t.angular,
    };
    doc.nodes()
        .filter(|n| n.kind == kinds::PLANE && n.visible && !n.is_suppressed())
        .filter_map(|node| {
            let corners = corners(&frame(node, &tol)?, model, style);
            let selected = open.selection().contains(&node.id);
            let (mut fill, mut line) = (style.fill, style.line);
            let tint = if selected {
                Some(style.selected)
            } else {
                hovered.contains(&node.id).then_some(style.hovered)
            };
            if let Some([r, g, b, _]) = tint {
                fill = [r, g, b, (style.fill[3] * 2.5).min(1.0)];
                line = [r, g, b, 1.0];
            }
            Some(Quad {
                corners,
                fill,
                line: [line[0], line[1], line[2]],
                pick_id: pick_id(node.id)?,
            })
        })
        .collect()
}
