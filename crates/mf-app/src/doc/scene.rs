//! The viewport's copy of the session scene, kept up to date with deltas so
//! that one edit of a large product changes only what it touches. Meshes are
//! converted once per shape and shared between documents.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use glam::DMat4;
use mf_doc::NodeId;
use mf_render::{Bounds, MeshData, Quad};
use mf_session::{DocId, Session, ShapeKey, ShapeMeshes};

use super::planes::{self, PlaneStyle};
use crate::viewport::source::{SceneInstance, SceneShape, SceneSource, mesh_data};

/// Converted shapes kept for documents that are not shown.
const SPARE_SHAPES: usize = 1024;

#[derive(Default)]
pub struct SceneView {
    document: Option<DocId>,
    /// Session revision this holds.
    since: u64,
    revision: u64,
    converted: HashMap<ShapeKey, SceneShape>,
    shapes: Vec<SceneShape>,
    shape_at: HashMap<ShapeKey, usize>,
    shape_keys: Vec<ShapeKey>,
    instances: Vec<SceneInstance>,
    nodes: Vec<NodeId>,
    by_pick: HashMap<u32, usize>,
    quads: Vec<Quad>,
    /// Box of the visible instances.
    bounds: Option<Bounds>,
    pub style: PlaneStyle,
    /// Nodes under the pointer in the tree or the view.
    pub hovered: HashSet<NodeId>,
    next_key: u64,
    /// The sketch being edited, drawn by the Sketcher instead.
    sketching: Option<NodeId>,
    hide_planes: bool,
}

fn convert(key: u64, meshes: &ShapeMeshes) -> SceneShape {
    let mut lods: Vec<MeshData> = meshes.lods.iter().map(mesh_data).collect();
    // On a part a few pixels across, edges would hide its colour.
    if lods.len() > 1
        && let Some(coarsest) = lods.last_mut()
    {
        coarsest.edge_lines.clear();
    }
    SceneShape {
        key,
        lods: Arc::new(lods),
        bounds: Bounds::new(meshes.bounds.min, meshes.bounds.max),
    }
}

impl SceneView {
    fn clear(&mut self) {
        self.since = 0;
        self.shapes.clear();
        self.shape_at.clear();
        self.shape_keys.clear();
        self.instances.clear();
        self.nodes.clear();
        self.by_pick.clear();
        self.bounds = None;
    }

    /// Leaves out the sketch being edited and, unless shown, the planes.
    pub fn set_sketching(&mut self, sketch: Option<NodeId>, planes: bool) {
        self.sketching = sketch;
        self.hide_planes = sketch.is_some() && !planes;
        // Take the whole scene again.
        self.document = None;
        self.clear();
    }

    /// Redraws the planes after the pointer moved.
    pub fn hover(&mut self, session: &Session, hovered: HashSet<NodeId>) {
        if hovered == self.hovered {
            return;
        }
        self.hovered = hovered;
        self.refresh_quads(session);
    }

    /// Rebuilds the planes; true if they changed.
    fn refresh_quads(&mut self, session: &Session) -> bool {
        let shown = session.active().filter(|_| !self.hide_planes);
        let quads = shown.map_or_else(Vec::new, |open| {
            planes::quads(open, self.bounds, &self.style, &self.hovered)
        });
        let changed = quads != self.quads;
        if changed {
            self.quads = quads;
            self.revision += 1;
        }
        changed
    }

    /// Takes over what changed in the session.
    pub fn sync(&mut self, session: &mut Session) {
        let id = session.active().map(|d| d.id());
        let mut changed = false;
        if id != self.document {
            self.clear();
            self.document = id;
            changed = true;
        }
        if id.is_some() {
            match session.scene_delta(self.since) {
                Ok(delta) => changed |= self.apply(delta),
                Err(e) => log::warn!("scene: {e}"),
            }
        }
        if changed {
            self.bounds = self.visible_bounds();
        }
        if !self.refresh_quads(session) && changed {
            self.revision += 1;
        }
    }

    fn add_shape(&mut self, key: ShapeKey, meshes: &ShapeMeshes) {
        let next = &mut self.next_key;
        let shape = self.converted.entry(key).or_insert_with(|| {
            *next += 1;
            convert(*next, meshes)
        });
        if !self.shape_at.contains_key(&key) {
            self.shape_at.insert(key, self.shapes.len());
            self.shapes.push(shape.clone());
            self.shape_keys.push(key);
        }
    }

    fn remove_shape(&mut self, key: ShapeKey) {
        if let Some(at) = self.shape_at.remove(&key) {
            self.shapes.swap_remove(at);
            self.shape_keys.swap_remove(at);
            if let Some(&moved) = self.shape_keys.get(at) {
                self.shape_at.insert(moved, at);
            }
        }
    }

    fn apply(&mut self, delta: mf_session::SceneDelta) -> bool {
        self.since = delta.revision;
        if delta.is_empty() {
            return false;
        }
        if delta.full {
            self.clear();
            self.since = delta.revision;
        }
        for pick in &delta.removed {
            if let Some(at) = self.by_pick.remove(pick) {
                self.instances.swap_remove(at);
                self.nodes.swap_remove(at);
                if let Some(moved) = self.instances.get(at) {
                    self.by_pick.insert(moved.pick_id, at);
                }
            }
        }
        for (key, meshes) in &delta.added_shapes {
            self.add_shape(*key, meshes);
        }
        for placed in delta.added.iter().chain(&delta.changed) {
            let Some(&at) = self.shape_at.get(&placed.shape) else {
                log::warn!("instance of unknown shape {}", placed.shape);
                continue;
            };
            let instance = SceneInstance {
                shape: self.shapes[at].key,
                transform: DMat4::from_cols_array(&placed.transform),
                color: placed.color,
                pick_id: placed.pick_id,
                visible: placed.visible && Some(placed.node) != self.sketching,
                selected: placed.selected,
            };
            match self.by_pick.get(&placed.pick_id) {
                Some(&at) => {
                    self.instances[at] = instance;
                    self.nodes[at] = placed.node;
                }
                None => {
                    self.by_pick.insert(placed.pick_id, self.instances.len());
                    self.instances.push(instance);
                    self.nodes.push(placed.node);
                }
            }
        }
        for key in delta.removed_shapes {
            self.remove_shape(key);
        }
        if self.converted.len() > self.shapes.len() + SPARE_SHAPES {
            let used = &self.shape_at;
            self.converted.retain(|k, _| used.contains_key(k));
        }
        true
    }

    fn visible_bounds(&self) -> Option<Bounds> {
        let shapes: HashMap<u64, Bounds> = self.shapes.iter().map(|s| (s.key, s.bounds)).collect();
        self.instances
            .iter()
            .filter(|i| i.visible)
            .filter_map(|i| Some(shapes.get(&i.shape)?.transformed(&i.transform)))
            .reduce(Bounds::union)
    }

    /// What fitting the view frames besides the solids: the planes, with room
    /// around them while there is no solid, so that they stay small.
    pub fn plane_bounds(&self) -> Option<Bounds> {
        let planes = Bounds::from_points(self.quads.iter().flat_map(|q| q.corners))?;
        if self.bounds.is_some() {
            return Some(planes);
        }
        let reach = planes.half_extent() * self.style.fit_factor.max(1.0);
        let centre = planes.center();
        Some(Bounds::new(centre - reach, centre + reach))
    }

    /// The node placed under a pick id.
    pub fn node_of(&self, pick: u32) -> Option<NodeId> {
        planes::node_of(pick).or_else(|| self.by_pick.get(&pick).map(|&i| self.nodes[i]))
    }

    /// Pick ids of the instances shown by any of these nodes or below them.
    pub fn picks_of(&self, session: &Session, nodes: &HashSet<NodeId>) -> Vec<u32> {
        let Some(open) = session.active() else {
            return Vec::new();
        };
        if nodes.is_empty() {
            return Vec::new();
        }
        let doc = open.document();
        let inside = |mut at: Option<NodeId>| {
            while let Some(id) = at {
                if id != doc.root() && nodes.contains(&id) {
                    return true;
                }
                at = doc.node(id).and_then(|n| n.parent);
            }
            false
        };
        self.nodes
            .iter()
            .zip(&self.instances)
            .filter(|(node, _)| inside(Some(**node)))
            .map(|(_, i)| i.pick_id)
            .collect()
    }

    /// The pick id of the next visible instance after the selected one.
    pub fn next_pick(&self) -> Option<u32> {
        let mut order: Vec<&SceneInstance> = self.instances.iter().collect();
        order.sort_by_key(|i| i.pick_id);
        let after = order.iter().rposition(|i| i.selected).map_or(0, |n| n + 1);
        order
            .iter()
            .cycle()
            .skip(after)
            .take(order.len())
            .find(|i| i.visible)
            .map(|i| i.pick_id)
    }
}

impl SceneSource for SceneView {
    fn revision(&self) -> u64 {
        self.revision
    }

    fn shapes(&self) -> &[SceneShape] {
        &self.shapes
    }

    fn instances(&self) -> &[SceneInstance] {
        &self.instances
    }

    fn quads(&self) -> &[Quad] {
        &self.quads
    }
}
