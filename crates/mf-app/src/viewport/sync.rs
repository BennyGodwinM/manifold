//! Keeps the renderer's scene in step with a [`SceneSource`], changing only
//! what differs.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use mf_render::{Bounds, InstanceId, InstanceStyle, MeshData, Scene, ShapeId};

use super::source::{SceneInstance, SceneSource};

struct Held {
    id: ShapeId,
    lods: Arc<Vec<MeshData>>,
}

struct Placed {
    id: InstanceId,
    shape: u64,
    /// Value the renderer holds.
    seen: SceneInstance,
}

#[derive(Default)]
pub struct SceneSync {
    pub scene: Scene,
    shapes: HashMap<u64, Held>,
    instances: HashMap<u32, Placed>,
    revision: Option<u64>,
    highlight: HashSet<u32>,
    highlight_revision: u64,
    /// Instances shown as if not selected.
    muted: HashSet<u32>,
}

fn style(
    instance: &SceneInstance,
    highlight: &HashSet<u32>,
    muted: &HashSet<u32>,
) -> InstanceStyle {
    InstanceStyle {
        color: instance.color,
        pick_id: instance.pick_id,
        visible: instance.visible,
        selected: instance.selected && !muted.contains(&instance.pick_id),
        highlighted: highlight.contains(&instance.pick_id),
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

    /// Changes with the pre-highlight.
    pub fn highlight_revision(&self) -> u64 {
        self.highlight_revision
    }

    /// Bring the scene up to date. Returns true if anything changed.
    pub fn update(&mut self, source: &dyn SceneSource) -> bool {
        if self.revision == Some(source.revision()) {
            return false;
        }
        self.update_shapes(source);
        let mut gone: HashSet<u32> = self.instances.keys().copied().collect();
        for instance in source.instances() {
            gone.remove(&instance.pick_id);
            match self.instances.get_mut(&instance.pick_id) {
                Some(placed) if placed.shape == instance.shape => {
                    if placed.seen != *instance {
                        self.scene.set_transform(placed.id, instance.transform);
                        self.scene
                            .set_style(placed.id, style(instance, &self.highlight, &self.muted));
                        placed.seen = *instance;
                    }
                }
                _ => self.place(*instance),
            }
        }
        for pick in gone {
            if let Some(placed) = self.instances.remove(&pick) {
                self.scene.remove_instance(placed.id);
            }
        }
        self.scene.set_quads(source.quads().to_vec());
        self.revision = Some(source.revision());
        true
    }

    fn place(&mut self, instance: SceneInstance) {
        if let Some(old) = self.instances.remove(&instance.pick_id) {
            self.scene.remove_instance(old.id);
        }
        let Some(shape) = self.shapes.get(&instance.shape) else {
            log::warn!("instance of unknown shape {}", instance.shape);
            return;
        };
        let id = self.scene.add_instance(
            shape.id,
            instance.transform,
            style(&instance, &self.highlight, &self.muted),
        );
        let placed = Placed {
            id,
            shape: instance.shape,
            seen: instance,
        };
        self.instances.insert(instance.pick_id, placed);
    }

    /// Add, replace and remove shapes. Removing one drops its instances.
    fn update_shapes(&mut self, source: &dyn SceneSource) {
        let mut kept = HashMap::new();
        let mut dropped = HashSet::new();
        for shape in source.shapes() {
            let held = match self.shapes.remove(&shape.key) {
                Some(held) if Arc::ptr_eq(&held.lods, &shape.lods) => held,
                old => {
                    if let Some(old) = old {
                        self.scene.remove_shape(old.id);
                        dropped.insert(shape.key);
                    }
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
        for (key, old) in self.shapes.drain() {
            self.scene.remove_shape(old.id);
            dropped.insert(key);
        }
        self.shapes = kept;
        if !dropped.is_empty() {
            self.instances.retain(|_, p| !dropped.contains(&p.shape));
        }
    }

    /// Leaves the selection tint off these instances.
    pub fn set_muted(&mut self, picks: HashSet<u32>) {
        if picks == self.muted {
            return;
        }
        for &pick in picks.symmetric_difference(&self.muted) {
            let Some(placed) = self.instances.get(&pick) else {
                continue;
            };
            if let Some(mut style) = self.scene.style(placed.id) {
                style.selected = placed.seen.selected && !picks.contains(&pick);
                self.scene.set_style(placed.id, style);
            }
        }
        self.muted = picks;
        self.highlight_revision += 1;
    }

    /// Pre-highlight these instances. Returns true if the highlight changed.
    pub fn set_highlight(&mut self, picks: HashSet<u32>) -> bool {
        if picks == self.highlight {
            return false;
        }
        for &pick in picks.symmetric_difference(&self.highlight) {
            let Some(placed) = self.instances.get(&pick) else {
                continue;
            };
            if let Some(mut style) = self.scene.style(placed.id) {
                style.highlighted = picks.contains(&pick);
                self.scene.set_style(placed.id, style);
            }
        }
        self.highlight = picks;
        self.highlight_revision += 1;
        true
    }
}
