use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use glam::DMat4;

use crate::mesh::{Bounds, MeshData};

/// Ids are unique across all scenes, so a renderer can be given different
/// scenes without confusing their cached meshes.
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn next_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

/// Handle to a shape in a [`Scene`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ShapeId(u64);

/// Handle to an instance in a [`Scene`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InstanceId(u64);

/// Appearance of one instance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InstanceStyle {
    /// sRGB colour. Faces are drawn opaque; alpha is currently ignored.
    pub color: [f32; 4],
    /// Value reported by picking; 0 means "not pickable".
    pub pick_id: u32,
    /// Hidden instances are neither drawn nor picked.
    pub visible: bool,
    /// Tinted with the selection colour.
    pub selected: bool,
    /// Tinted with the highlight (hover) colour.
    pub highlighted: bool,
}

impl Default for InstanceStyle {
    fn default() -> Self {
        Self {
            color: [0.62, 0.66, 0.72, 1.0],
            pick_id: 0,
            visible: true,
            selected: false,
            highlighted: false,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Shape {
    pub id: ShapeId,
    pub lods: Arc<Vec<MeshData>>,
    pub bounds: Bounds,
}

#[derive(Debug)]
pub(crate) struct Instance {
    pub id: InstanceId,
    pub slot: u32,
    pub transform: DMat4,
    pub style: InstanceStyle,
    pub world: Bounds,
}

/// Shapes and the instances that place them in the world.
#[derive(Debug, Default)]
pub struct Scene {
    pub(crate) slots: Vec<Option<Shape>>,
    free: Vec<u32>,
    shape_slots: HashMap<ShapeId, u32>,
    pub(crate) instances: Vec<Instance>,
    instance_index: HashMap<InstanceId, usize>,
    pub(crate) quads: Vec<crate::quads::Quad>,
}

impl Scene {
    /// Empty scene.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a shape given by its levels of detail, finest first, and its local
    /// bounding box. Inconsistent mesh data is repaired (and logged).
    pub fn add_shape(&mut self, mut lods: Vec<MeshData>, bounds: Bounds) -> ShapeId {
        let id = ShapeId(next_id());
        for (level, mesh) in lods.iter_mut().enumerate() {
            if mesh.sanitize() {
                log::warn!("shape {id:?} level {level}: inconsistent mesh data was repaired");
            }
        }
        let shape = Some(Shape {
            id,
            lods: Arc::new(lods),
            bounds,
        });
        let slot = match self.free.pop() {
            Some(slot) => {
                self.slots[slot as usize] = shape;
                slot
            }
            None => {
                self.slots.push(shape);
                (self.slots.len() - 1) as u32
            }
        };
        self.shape_slots.insert(id, slot);
        id
    }

    /// Removes a shape together with all of its instances.
    pub fn remove_shape(&mut self, id: ShapeId) -> bool {
        let Some(slot) = self.shape_slots.remove(&id) else {
            return false;
        };
        self.slots[slot as usize] = None;
        self.free.push(slot);
        self.instances.retain(|i| i.slot != slot);
        self.instance_index = self
            .instances
            .iter()
            .enumerate()
            .map(|(n, i)| (i.id, n))
            .collect();
        true
    }

    /// Places a shape. For an unknown shape nothing is added and the returned
    /// id refers to nothing.
    pub fn add_instance(
        &mut self,
        shape: ShapeId,
        transform: DMat4,
        style: InstanceStyle,
    ) -> InstanceId {
        let id = InstanceId(next_id());
        let found = self
            .shape_slots
            .get(&shape)
            .and_then(|&slot| Some((slot, self.slots[slot as usize].as_ref()?.bounds)));
        let Some((slot, local)) = found else {
            log::warn!("add_instance: unknown shape {shape:?}");
            return id;
        };
        self.instance_index.insert(id, self.instances.len());
        self.instances.push(Instance {
            id,
            slot,
            transform,
            style,
            world: local.transformed(&transform),
        });
        id
    }

    /// Moves an instance. Returns `false` if it does not exist.
    pub fn set_transform(&mut self, id: InstanceId, transform: DMat4) -> bool {
        let Some(&n) = self.instance_index.get(&id) else {
            return false;
        };
        let instance = &mut self.instances[n];
        let Some(shape) = self.slots[instance.slot as usize].as_ref() else {
            return false;
        };
        instance.transform = transform;
        instance.world = shape.bounds.transformed(&transform);
        true
    }

    /// Changes the appearance of an instance. Returns `false` if it does not exist.
    pub fn set_style(&mut self, id: InstanceId, style: InstanceStyle) -> bool {
        let Some(&n) = self.instance_index.get(&id) else {
            return false;
        };
        self.instances[n].style = style;
        true
    }

    /// Current appearance of an instance.
    pub fn style(&self, id: InstanceId) -> Option<InstanceStyle> {
        self.instance_index
            .get(&id)
            .map(|&n| self.instances[n].style)
    }

    /// Removes an instance. Returns `false` if it does not exist.
    pub fn remove_instance(&mut self, id: InstanceId) -> bool {
        let Some(n) = self.instance_index.remove(&id) else {
            return false;
        };
        self.instances.swap_remove(n);
        if let Some(moved) = self.instances.get(n) {
            self.instance_index.insert(moved.id, n);
        }
        true
    }

    /// Replaces the translucent quads (reference planes and the like). They
    /// are not part of [`Scene::bounds`].
    pub fn set_quads(&mut self, quads: Vec<crate::quads::Quad>) {
        self.quads = quads;
    }

    /// Removes all shapes and instances.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Number of instances, hidden ones included.
    pub fn instance_count(&self) -> usize {
        self.instances.len()
    }

    /// World bounds of all visible instances, for "fit all".
    pub fn bounds(&self) -> Option<Bounds> {
        self.instances
            .iter()
            .filter(|i| i.style.visible)
            .map(|i| i.world)
            .reduce(Bounds::union)
    }

    pub(crate) fn contains_shape(&self, id: ShapeId) -> bool {
        self.shape_slots.contains_key(&id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    #[test]
    fn removal_keeps_handles_consistent() {
        let mut scene = Scene::new();
        let bounds = Bounds::new(DVec3::ZERO, DVec3::ONE);
        let a = scene.add_shape(vec![MeshData::default()], bounds);
        let b = scene.add_shape(vec![MeshData::default()], bounds);
        let style = InstanceStyle::default();
        let i = scene.add_instance(a, DMat4::IDENTITY, style);
        let j = scene.add_instance(b, DMat4::IDENTITY, style);
        let k = scene.add_instance(b, DMat4::IDENTITY, style);
        assert!(scene.remove_instance(i));
        assert!(!scene.remove_instance(i));
        assert!(scene.set_transform(k, DMat4::from_translation(DVec3::X)));
        assert_eq!(scene.bounds().map(|b| b.max.x), Some(2.0));
        assert!(scene.remove_shape(b));
        assert!(!scene.set_style(j, style));
        assert_eq!(scene.instance_count(), 0);
    }

    #[test]
    fn bad_mesh_data_is_repaired() {
        let mut mesh = MeshData {
            positions: vec![[0.0; 3]; 3],
            normals: vec![],
            indices: vec![0, 1, 2, 0, 1, 9, 2],
            edge_lines: vec![[0.0; 3]; 3],
        };
        assert!(mesh.sanitize());
        assert_eq!(mesh.indices, [0, 1, 2]);
        assert_eq!((mesh.normals.len(), mesh.edge_lines.len()), (3, 2));
    }
}
