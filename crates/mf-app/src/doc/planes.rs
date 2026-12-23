//! Reference planes as small outlined, faintly filled squares around their
//! origins.

use std::collections::HashSet;

use glam::DVec3;
use mf_doc::{DocKind, Node, NodeId, Value};
use mf_feat::{FeatureOutput, kinds};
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
    /// Half-size as a share of the model's largest side.
    pub size: f64,
    /// How much room a part without solids leaves around its planes.
    pub fit_factor: f64,
}

impl PlaneStyle {
    /// Half the side of a plane's square.
    fn half_size(&self, model: Option<Bounds>) -> f64 {
        let largest = model.map_or(0.0, |b| (b.max - b.min).max_element());
        (largest * self.size).max(self.min_size)
    }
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

/// A square centred on the plane's origin, sized to the model.
fn corners(frame: &Frame, model: Option<Bounds>, style: &PlaneStyle) -> [DVec3; 4] {
    let h = style.half_size(model);
    let at = |u: f64, v: f64| frame.origin + frame.x * u + frame.y * v;
    [at(-h, -h), at(h, -h), at(h, h), at(-h, h)]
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
            // As rebuilt, so that an offset plane is drawn where it stands;
            // a document not yet rebuilt has only the placement it stores.
            let built = match doc.output_as::<FeatureOutput>(node.id) {
                Some(FeatureOutput::Frame(frame)) => Some(*frame),
                _ => None,
            };
            let corners = corners(&built.or_else(|| frame(node, &tol))?, model, style);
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

#[cfg(test)]
mod tests {
    use mf_session::Session;
    use serde_json::json;

    use super::*;

    fn style() -> PlaneStyle {
        PlaneStyle {
            min_size: 5.0,
            size: 0.15,
            ..PlaneStyle::default()
        }
    }

    #[test]
    fn size_follows_the_model_with_a_minimum() {
        let s = style();
        assert_eq!(s.half_size(None), 5.0);
        let model = |side: f64| Some(Bounds::new(DVec3::ZERO, DVec3::new(side, 2.0, 1.0)));
        assert_eq!(s.half_size(model(10.0)), 5.0);
        assert_eq!(s.half_size(model(200.0)), 30.0);
        // Centred on the plane's origin wherever the model is.
        let frame = Frame::from_origin_zx(DVec3::X, DVec3::Z, DVec3::X, &Tol::default()).unwrap();
        let square = corners(&frame, model(200.0), &s);
        let middle = square.iter().sum::<DVec3>() / 4.0;
        assert!(middle.distance(DVec3::X) < 1e-9);
        assert!((square[0].distance(square[1]) - 60.0).abs() < 1e-9);
    }

    #[test]
    fn hidden_planes_are_not_drawn() {
        let mut session = Session::default();
        session.execute_json("doc.new_part", &json!({})).unwrap();
        let drawn = |session: &Session| {
            let open = session.active().unwrap();
            quads(open, None, &style(), &HashSet::new())
        };
        let planes = drawn(&session);
        assert_eq!(planes.len(), 3);
        let node = node_of(planes[0].pick_id).unwrap();
        let args = json!({ "node": node.0, "visible": false });
        session.execute_json("node.set_visible", &args).unwrap();
        assert_eq!(drawn(&session).len(), 2);
    }
}
