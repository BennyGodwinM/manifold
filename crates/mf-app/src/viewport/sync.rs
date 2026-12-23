//! Keeps the renderer's scene in step with a [`SceneSource`], changing only
//! what differs.

use std::collections::HashMap;
use std::sync::Arc;

use mf_render::{Bounds, InstanceId, InstanceStyle, MeshData, Scene, ShapeId};

use super::source::{SceneInstance, SceneSource};

struct Held {
    id: ShapeId,
    lods: Arc<Vec<MeshData>>,
}

#[derive(Default)]
pub struct SceneSync {
    pub scene: Scene,
    shapes: HashMap<u64, Held>,
    /// Renderer instance, shape key and pick id, in the source's order.
    instances: Vec<(InstanceId, u64, u32)>,
    by_pick: HashMap<u32, usize>,
    revision: Option<u64>,
    highlight: Option<u32>,
}

fn style(instance: &SceneInstance, highlight: Option<u32>) -> InstanceStyle {
    InstanceStyle {
        color: instance.color,
        pick_id: instance.pick_id,
        visible: instance.visible,
        selected: instance.selected,
        highlighted: highlight == Some(instance.pick_id),
    }
}

impl SceneSync {
    pub fn bounds(&self) -> Option<Bounds> {
        self.scene.bounds()
    }

    /// Revision of the source that the scene holds.
    pub fn revision(&self) -> Option<u64> {
        self.revision
    }

    pub fn highlight(&self) -> Option<u32> {
        self.highlight
    }

    /// Bring the scene up to date. Returns true if anything changed.
    pub fn update(&mut self, source: &dyn SceneSource) -> bool {
        if self.revision == Some(source.revision()) {
            return false;
        }
        let reshaped = self.update_shapes(source);
        let instances = source.instances();
        let same = !reshaped
            && instances.len() == self.instances.len()
            && instances
                .iter()
                .zip(&self.instances)
                .all(|(a, b)| a.shape == b.1 && a.pick_id == b.2);
        if same {
            for (instance, held) in instances.iter().zip(&self.instances) {
                self.scene.set_transform(held.0, instance.transform);
                self.scene
                    .set_style(held.0, style(instance, self.highlight));
            }
        } else {
            for held in self.instances.drain(..) {
                self.scene.remove_instance(held.0);
            }
            self.by_pick.clear();
            for instance in instances {
                let Some(shape) = self.shapes.get(&instance.shape) else {
                    log::warn!("instance of unknown shape {}", instance.shape);
                    continue;
                };
                let id = self.scene.add_instance(
                    shape.id,
                    instance.transform,
                    style(instance, self.highlight),
                );
                self.by_pick.insert(instance.pick_id, self.instances.len());
                self.instances.push((id, instance.shape, instance.pick_id));
            }
        }
        self.revision = Some(source.revision());
        true
    }

    /// Add, replace and remove shapes. Returns true if any changed.
    fn update_shapes(&mut self, source: &dyn SceneSource) -> bool {
        let mut changed = false;
        let mut kept = HashMap::new();
        for shape in source.shapes() {
            let held = match self.shapes.remove(&shape.key) {
                Some(held) if Arc::ptr_eq(&held.lods, &shape.lods) => held,
                old => {
                    if let Some(old) = old {
                        self.scene.remove_shape(old.id);
                    }
                    changed = true;
                    let id = self
                        .scene
                        .add_shape(shape.lods.as_ref().clone(), shape.bounds);
                    Held {
                        id,
                        lods: Arc::clone(&shape.lods),
                    }
                }
            };
            kept.insert(shape.key, held);
        }
        for (_, old) in self.shapes.drain() {
            self.scene.remove_shape(old.id);
            changed = true;
        }
        self.shapes = kept;
        changed
    }

    /// Pre-highlight one instance. Returns true if the highlight changed.
    pub fn set_highlight(&mut self, pick_id: Option<u32>) -> bool {
        if pick_id == self.highlight {
            return false;
        }
        for (id, on) in [(self.highlight, false), (pick_id, true)] {
            let Some(&n) = id.and_then(|id| self.by_pick.get(&id)) else {
                continue;
            };
            let instance = self.instances[n].0;
            if let Some(mut style) = self.scene.style(instance) {
                style.highlighted = on;
                self.scene.set_style(instance, style);
            }
        }
        self.highlight = pick_id;
        true
    }
}
