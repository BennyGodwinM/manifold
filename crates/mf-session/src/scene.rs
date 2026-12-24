//! What a renderer draws, and what changed since it last looked.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::Arc;

use mf_doc::product::compose;
use mf_doc::{Document, NodeId};
use mf_feat::{ShapeCache, ShapeKey, ShapeMeshes};
use mf_math::{Aabb3, DMat4};
use serde::Serialize;

use crate::model::{Flat, Item, placement_of};

/// Shapes by key.
pub type ShapeMap = BTreeMap<ShapeKey, Arc<ShapeMeshes>>;

/// One placed shape.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SceneInstance {
    /// Which shape.
    pub shape: ShapeKey,
    /// Column-major placement.
    pub transform: [f64; 16],
    /// The node a click selects.
    pub node: NodeId,
    /// Stable identity of this occurrence; never 0.
    pub pick_id: u32,
    /// Whether to draw it.
    pub visible: bool,
    /// Whether it is selected.
    pub selected: bool,
    /// RGBA.
    pub color: [f32; 4],
}

/// Everything to draw.
#[derive(Debug, Clone)]
pub struct SceneSnapshot {
    /// Pass to [`crate::Session::scene_delta`] later.
    pub revision: u64,
    /// Meshes used by the instances.
    pub shapes: ShapeMap,
    /// Placed shapes.
    pub instances: Vec<SceneInstance>,
    /// Box of the visible instances.
    pub bounds: Aabb3,
}

/// Changes between two revisions.
#[derive(Debug, Clone, Default)]
pub struct SceneDelta {
    /// Revision this leads to.
    pub revision: u64,
    /// The requested revision was too old: drop everything and take the
    /// added shapes and instances as the whole scene.
    pub full: bool,
    /// Shapes to upload.
    pub added_shapes: ShapeMap,
    /// Shapes no instance uses any more.
    pub removed_shapes: Vec<ShapeKey>,
    /// New instances.
    pub added: Vec<SceneInstance>,
    /// Pick ids that are gone.
    pub removed: Vec<u32>,
    /// Instances with new values.
    pub changed: Vec<SceneInstance>,
}

impl SceneDelta {
    /// Whether nothing changed.
    pub fn is_empty(&self) -> bool {
        !self.full
            && self.added_shapes.is_empty()
            && self.removed_shapes.is_empty()
            && self.added.is_empty()
            && self.removed.is_empty()
            && self.changed.is_empty()
    }
}

#[derive(Debug, Default)]
struct Change {
    revision: u64,
    added: Vec<u32>,
    removed: Vec<u32>,
    changed: Vec<u32>,
    added_shapes: Vec<ShapeKey>,
    removed_shapes: Vec<ShapeKey>,
}

impl Change {
    fn is_empty(&self) -> bool {
        self.added.is_empty()
            && self.removed.is_empty()
            && self.changed.is_empty()
            && self.added_shapes.is_empty()
            && self.removed_shapes.is_empty()
    }
}

/// The last computed scene of a document.
#[derive(Debug, Default)]
pub(crate) struct SceneState {
    items: Vec<Item>,
    instances: Vec<SceneInstance>,
    by_pick: HashMap<u32, usize>,
    by_instance: HashMap<NodeId, Vec<usize>>,
    enclosing: HashSet<NodeId>,
    shapes: ShapeMap,
    pub(crate) errors: BTreeMap<NodeId, mf_diag::msg::Msg>,
    picks: HashMap<(u64, NodeId, u32), u32>,
    occurrences: HashMap<(u64, NodeId), u64>,
    revision: u64,
    log: VecDeque<Change>,
    valid: bool,
}

impl SceneState {
    pub(crate) fn invalidate(&mut self) {
        self.valid = false;
    }

    /// Number of placed shapes.
    pub(crate) fn len(&self) -> usize {
        self.instances.len()
    }

    pub(crate) fn is_valid(&self) -> bool {
        self.valid
    }

    /// The numbering of occurrences, stable across recomputations.
    pub(crate) fn numbering(&mut self) -> impl FnMut(u64, NodeId) -> u64 + '_ {
        let map = &mut self.occurrences;
        move |parent, node| {
            let next = map.len() as u64 + 1;
            *map.entry((parent, node)).or_insert(next)
        }
    }

    pub(crate) fn node_for_pick(&self, pick: u32) -> Option<NodeId> {
        self.by_pick.get(&pick).map(|&i| self.instances[i].node)
    }

    fn push(&mut self, mut change: Change, history: usize) {
        if change.is_empty() {
            return;
        }
        self.revision += 1;
        change.revision = self.revision;
        self.log.push_back(change);
        while self.log.len() > history.max(1) {
            self.log.pop_front();
        }
    }

    /// Replaces the scene with a newly flattened document and records the
    /// difference.
    pub(crate) fn replace(
        &mut self,
        flat: Flat,
        cache: &ShapeCache,
        selected: &dyn Fn(&Item) -> bool,
        color: [f32; 4],
        history: usize,
    ) {
        let old: HashMap<u32, SceneInstance> = std::mem::take(&mut self.instances)
            .into_iter()
            .map(|i| (i.pick_id, i))
            .collect();
        let old_shapes = std::mem::take(&mut self.shapes);
        let mut change = Change::default();
        self.by_pick.clear();
        self.by_instance.clear();
        self.items.clear();
        for item in flat.items {
            let Some(pick_id) = self.place(item, cache, selected, color) else {
                continue;
            };
            let Some(instance) = self.instances.last() else {
                continue;
            };
            match old.get(&pick_id) {
                None => change.added.push(pick_id),
                Some(before) if before != instance => change.changed.push(pick_id),
                Some(_) => {}
            }
        }
        change.removed = old
            .keys()
            .copied()
            .filter(|p| !self.by_pick.contains_key(p))
            .collect();
        change.removed.sort_unstable();
        change.added_shapes = self
            .shapes
            .keys()
            .filter(|k| !old_shapes.contains_key(k))
            .copied()
            .collect();
        change.removed_shapes = old_shapes
            .keys()
            .filter(|k| !self.shapes.contains_key(k))
            .copied()
            .collect();
        self.enclosing = flat.enclosing;
        self.errors = flat.errors;
        self.valid = true;
        self.push(change, history);
    }

    /// Adds the shapes of one new occurrence at the end of the scene, which
    /// is what recomputing it all would find.
    pub(crate) fn append(
        &mut self,
        flat: Flat,
        cache: &ShapeCache,
        selected: &dyn Fn(&Item) -> bool,
        color: [f32; 4],
        history: usize,
    ) {
        let mut change = Change::default();
        for item in flat.items {
            let known = self.shapes.contains_key(&item.shape);
            let Some(pick_id) = self.place(item, cache, selected, color) else {
                continue;
            };
            change.added.push(pick_id);
            if let Some(instance) = self.instances.last()
                && !known
            {
                change.added_shapes.push(instance.shape);
            }
        }
        change.added_shapes.sort_unstable();
        self.enclosing.extend(flat.enclosing);
        self.errors.extend(flat.errors);
        self.push(change, history);
    }

    /// Adds one item and returns its pick id; `None` without its meshes.
    fn place(
        &mut self,
        item: Item,
        cache: &ShapeCache,
        selected: &dyn Fn(&Item) -> bool,
        color: [f32; 4],
    ) -> Option<u32> {
        let meshes = cache.get(item.shape)?;
        let next = u32::try_from(self.picks.len() + 1).unwrap_or(u32::MAX);
        let pick_id = *self
            .picks
            .entry((item.occurrence, item.feature, item.index))
            .or_insert(next);
        let instance = SceneInstance {
            shape: item.shape,
            transform: item.world,
            node: item.chain.last().copied().unwrap_or(item.feature),
            pick_id,
            visible: item.visible,
            selected: selected(&item),
            color: item.color.unwrap_or(color),
        };
        self.shapes
            .entry(item.shape)
            .or_insert_with(|| meshes.clone());
        let at = self.instances.len();
        self.by_pick.insert(pick_id, at);
        if let Some(&inner) = item.chain.last() {
            self.by_instance.entry(inner).or_default().push(at);
        }
        self.instances.push(instance);
        self.items.push(item);
        Some(pick_id)
    }

    /// Updates the occurrences of one instance node after its placement or
    /// visibility changed, without recomputing the scene. Returns `false` if
    /// the scene must be recomputed instead.
    pub(crate) fn patch_instance(&mut self, doc: &Document, id: NodeId, history: usize) -> bool {
        let Some(node) = doc.node(id) else {
            return false;
        };
        let root = doc.node(doc.root());
        if !self.valid || self.enclosing.contains(&id) || node.parent != Some(doc.root()) {
            return false;
        }
        let Some(indices) = self.by_instance.get(&id) else {
            return false;
        };
        let visible = node.visible && root.is_some_and(|r| r.visible);
        let placement = placement_of(node);
        let mut change = Change::default();
        for &i in indices {
            let item = &mut self.items[i];
            item.world = compose(&compose(&item.parent_world, &placement), &item.local);
            item.visible = visible && item.local_visible;
            let instance = &mut self.instances[i];
            if instance.transform != item.world || instance.visible != item.visible {
                instance.transform = item.world;
                instance.visible = item.visible;
                change.changed.push(instance.pick_id);
            }
        }
        self.push(change, history);
        true
    }

    /// Recomputes the selection flags.
    pub(crate) fn reselect(&mut self, selected: &dyn Fn(&Item) -> bool, history: usize) {
        if !self.valid {
            return;
        }
        let mut change = Change::default();
        for (item, instance) in self.items.iter().zip(&mut self.instances) {
            let now = selected(item);
            if instance.selected != now {
                instance.selected = now;
                change.changed.push(instance.pick_id);
            }
        }
        self.push(change, history);
    }

    pub(crate) fn snapshot(&self) -> SceneSnapshot {
        let mut bounds = Aabb3::EMPTY;
        for instance in self.instances.iter().filter(|i| i.visible) {
            if let Some(meshes) = self.shapes.get(&instance.shape) {
                let m = DMat4::from_cols_array(&instance.transform);
                bounds = bounds.union(&meshes.bounds.transformed(&m));
            }
        }
        SceneSnapshot {
            revision: self.revision,
            shapes: self.shapes.clone(),
            instances: self.instances.clone(),
            bounds,
        }
    }

    pub(crate) fn delta(&self, since: u64) -> SceneDelta {
        let mut delta = SceneDelta {
            revision: self.revision,
            ..SceneDelta::default()
        };
        if since == self.revision {
            return delta;
        }
        let oldest = self.log.front().map_or(u64::MAX, |c| c.revision);
        if since == 0 || since > self.revision || since + 1 < oldest {
            delta.full = true;
            delta.added = self.instances.clone();
            delta.added_shapes = self.shapes.clone();
            return delta;
        }
        // For every id touched since then: did it exist at `since`?
        let mut ids: BTreeMap<u32, bool> = BTreeMap::new();
        let mut shapes: BTreeMap<ShapeKey, bool> = BTreeMap::new();
        for change in self.log.iter().filter(|c| c.revision > since) {
            for &id in &change.added {
                ids.entry(id).or_insert(false);
            }
            for &id in change.removed.iter().chain(&change.changed) {
                ids.entry(id).or_insert(true);
            }
            for &key in &change.added_shapes {
                shapes.entry(key).or_insert(false);
            }
            for &key in &change.removed_shapes {
                shapes.entry(key).or_insert(true);
            }
        }
        for (id, existed) in ids {
            match (self.by_pick.get(&id), existed) {
                (Some(&i), true) => delta.changed.push(self.instances[i].clone()),
                (Some(&i), false) => delta.added.push(self.instances[i].clone()),
                (None, true) => delta.removed.push(id),
                (None, false) => {}
            }
        }
        for (key, existed) in shapes {
            match (self.shapes.get(&key), existed) {
                (Some(meshes), false) => {
                    delta.added_shapes.insert(key, meshes.clone());
                }
                (None, true) => delta.removed_shapes.push(key),
                _ => {}
            }
        }
        delta
    }
}
