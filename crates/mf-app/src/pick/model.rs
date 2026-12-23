//! The solids on screen and their tessellations.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use glam::{DMat4, DVec3};
use mf_doc::{Document, IN_WORK, Node, NodeId, NodeState, Value};
use mf_feat::{FeatureOutput, FeatureRegistry, Produces};
use mf_session::Session;
use mf_tess::{Mesh, TessOptions, tessellate};
use mf_topo::name::{NameIndex, SubShapeName};
use mf_topo::{Body, FaceId};

use crate::doc::scene::SceneView;
use crate::viewport::source::SceneSource;

/// A drawn solid where it stands.
#[derive(Clone)]
pub struct Placed {
    pub owner: NodeId,
    /// The feature whose result is drawn.
    pub solid: NodeId,
    pub transform: DMat4,
    pub body: Arc<Body>,
    /// Corners of its box in the world.
    pub corners: [DVec3; 8],
}

pub struct Pickable {
    pub body: Arc<Body>,
    pub mesh: Mesh,
    pub names: NameIndex,
    flat: HashSet<FaceId>,
}

/// Faces whose normals agree more closely than this are flat.
const FLAT: f32 = 1.0 - 1e-5;

fn flat_faces(mesh: &Mesh) -> HashSet<FaceId> {
    let normal = |i: u32| mesh.normals.get(i as usize).copied().unwrap_or_default();
    mesh.face_ranges
        .iter()
        .filter(|(_, range)| {
            let indices = mesh
                .indices
                .get(range.start as usize..range.end as usize)
                .unwrap_or(&[]);
            let Some(&first) = indices.first() else {
                return false;
            };
            let a = normal(first);
            indices.iter().all(|&i| {
                let b = normal(i);
                a[0] * b[0] + a[1] * b[1] + a[2] * b[2] > FLAT
            })
        })
        .map(|(face, _)| *face)
        .collect()
}

impl Pickable {
    fn new(body: &Arc<Body>, doc_tol: &mf_math::Tol) -> Option<Self> {
        let mesh = tessellate(body, &TessOptions::default())
            .map_err(|e| log::warn!("picking: {e}"))
            .ok()?;
        Some(Self {
            body: Arc::clone(body),
            flat: flat_faces(&mesh),
            names: NameIndex::new(body, doc_tol),
            mesh,
        })
    }

    pub fn planar(&self, face: FaceId) -> bool {
        self.flat.contains(&face)
    }

    pub fn has(&self, name: &SubShapeName) -> bool {
        match name {
            SubShapeName::Face(n) => self.names.face_by_name(n).is_some(),
            SubShapeName::Edge(n) => self.names.edge_by_name(n).is_some(),
            SubShapeName::Vertex(n) => self.names.vertex_by_name(n).is_some(),
        }
    }
}

/// Tessellations by solid. Each holds its solid, so an address is not reused.
#[derive(Default)]
pub struct Cache(HashMap<usize, Option<Arc<Pickable>>>);

fn address(body: &Arc<Body>) -> usize {
    Arc::as_ptr(body) as usize
}

impl Cache {
    pub fn get(&mut self, placed: &Placed) -> Option<Arc<Pickable>> {
        let entry = self.0.entry(address(&placed.body));
        entry
            .or_insert_with(|| Pickable::new(&placed.body, &mf_math::Tol::default()).map(Arc::new))
            .clone()
    }

    /// Forgets solids that are no longer drawn.
    pub fn keep(&mut self, placed: &[Placed]) {
        let drawn: HashSet<usize> = placed.iter().map(|p| address(&p.body)).collect();
        self.0.retain(|k, _| drawn.contains(k));
    }
}

fn solid_of(doc: &Document, id: NodeId) -> Option<&Arc<Body>> {
    match doc.output(id)?.downcast_ref::<FeatureOutput>()? {
        FeatureOutput::Solid(body) => Some(body),
        _ => None,
    }
}

/// The outermost body at or above a node.
fn body_of(doc: &Document, features: &FeatureRegistry, id: NodeId) -> Option<NodeId> {
    let is_body = |n: &Node| {
        features
            .schema(&n.kind)
            .is_some_and(|s| s.produces == Produces::Body)
    };
    let mut at = Some(id);
    let mut found = None;
    while let Some(node) = at.and_then(|a| doc.node(a)) {
        if is_body(node) {
            found = Some(node.id);
        }
        at = node.parent;
    }
    found
}

/// What a body draws, as the session does: its result, or while a feature
/// fails the last solid before it; with the feature that made it.
fn drawn(doc: &Document, body: NodeId) -> Option<(NodeId, Arc<Body>)> {
    let node = doc.node(body)?;
    let end = match node.params.value(IN_WORK) {
        Some(Value::Ref(id)) => node.children.iter().position(|c| c == id),
        _ => None,
    }
    .map_or(node.children.len(), |at| at + 1);
    let mut features = node.children[..end].iter().rev().copied();
    if !matches!(node.state, NodeState::Error(_))
        && let Some(result) = solid_of(doc, body)
    {
        let same = features.find(|&c| solid_of(doc, c).is_some_and(|b| Arc::ptr_eq(b, result)));
        let solid = same.or_else(|| {
            let mut rest = node.children[..end].iter().rev().copied();
            rest.find(|&c| solid_of(doc, c).is_some())
        });
        return Some((solid.unwrap_or(body), Arc::clone(result)));
    }
    features.find_map(|c| Some((c, Arc::clone(solid_of(doc, c)?))))
}

/// Every solid drawn in the active part.
pub fn placed(session: &Session, scene: &SceneView) -> Vec<Placed> {
    let Some(open) = session.active() else {
        return Vec::new();
    };
    let doc = open.document();
    if doc.kind() != mf_doc::DocKind::Part {
        return Vec::new();
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for instance in scene.instances() {
        let Some(node) = scene.node_of(instance.pick_id).filter(|_| instance.visible) else {
            continue;
        };
        let owner = body_of(doc, session.features(), node).unwrap_or(node);
        if !seen.insert(owner) {
            continue;
        }
        let found = if owner == node && body_of(doc, session.features(), node).is_none() {
            solid_of(doc, node).map(|b| (node, Arc::clone(b)))
        } else {
            drawn(doc, owner)
        };
        let Some((solid, body)) = found else { continue };
        let bounds = body.bounding_box();
        let corners = std::array::from_fn(|i| {
            let pick = |bit: usize, lo: f64, hi: f64| if i & bit == 0 { lo } else { hi };
            instance.transform.transform_point3(DVec3::new(
                pick(1, bounds.min.x, bounds.max.x),
                pick(2, bounds.min.y, bounds.max.y),
                pick(4, bounds.min.z, bounds.max.z),
            ))
        });
        out.push(Placed {
            owner,
            solid,
            transform: instance.transform,
            body,
            corners,
        });
    }
    out
}

/// The sketch whose curves pass within `radius` of a screen position.
pub fn sketch_at(
    session: &Session,
    scene: &SceneView,
    view: &super::View,
    at: egui::Pos2,
    radius: f32,
) -> Option<NodeId> {
    let doc = session.active()?.document();
    let mut best: Option<(f32, NodeId)> = None;
    for instance in scene.instances().iter().filter(|i| i.visible) {
        let Some(node) = scene.node_of(instance.pick_id) else {
            continue;
        };
        if doc.node(node).is_none_or(|n| n.kind != mf_feat::SKETCH) {
            continue;
        }
        let shape = scene.shapes().iter().find(|s| s.key == instance.shape);
        let lines = shape.and_then(|s| s.lods.first());
        for [a, b] in lines.map_or(&[][..], |m| m.edge_lines.as_chunks::<2>().0) {
            let world = |p: &[f32; 3]| {
                let p = DVec3::new(p[0].into(), p[1].into(), p[2].into());
                view.screen(instance.transform.transform_point3(p))
            };
            let (Some(a), Some(b)) = (world(a), world(b)) else {
                continue;
            };
            let ab = b - a;
            let t = ((at - a).dot(ab) / ab.length_sq().max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
            let d = (a + ab * t).distance(at);
            if d <= radius && best.is_none_or(|(b, _)| d < b) {
                best = Some((d, node));
            }
        }
    }
    best.map(|b| b.1)
}
