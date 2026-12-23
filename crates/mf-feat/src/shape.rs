//! Content-addressed level-of-detail meshes.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use mf_math::Aabb3;
use mf_tess::{LodSet, Mesh, tessellate_lods};
use mf_topo::Body;
use rayon::prelude::*;
use serde::{Serialize, Serializer};

use crate::error::FeatError;
use crate::hash::hash_json;

/// Identity of a shape: a hash of the body's content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ShapeKey(pub u128);

impl ShapeKey {
    /// The key of a body.
    ///
    /// # Errors
    /// The body cannot be serialised.
    pub fn of(body: &Body) -> Result<Self, FeatError> {
        hash_json(body)
            .map(Self)
            .map_err(|e| FeatError::Shape(e.to_string()))
    }
}

impl fmt::Display for ShapeKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:032x}", self.0)
    }
}

impl Serialize for ShapeKey {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

/// The meshes of one shape, finest first.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeMeshes {
    /// Levels of detail.
    pub lods: Vec<Mesh>,
    /// Box of all levels.
    pub bounds: Aabb3,
}

impl ShapeMeshes {
    /// Meshes with their common box.
    pub fn new(lods: Vec<Mesh>) -> Self {
        let bounds = lods.iter().fold(Aabb3::EMPTY, |b, m| b.union(&m.bounds));
        Self { lods, bounds }
    }
}

/// Fingerprint of tessellation settings.
///
/// # Errors
/// The settings cannot be serialised.
pub fn lod_fingerprint(lods: &LodSet) -> Result<u128, FeatError> {
    hash_json(lods).map_err(|e| FeatError::Shape(e.to_string()))
}

/// Meshes by shape key.
#[derive(Debug, Clone)]
pub struct ShapeCache {
    lods: LodSet,
    map: BTreeMap<ShapeKey, Arc<ShapeMeshes>>,
    tessellations: usize,
}

impl ShapeCache {
    /// An empty cache meshing with `lods`.
    pub fn new(lods: LodSet) -> Self {
        Self {
            lods,
            map: BTreeMap::new(),
            tessellations: 0,
        }
    }

    /// The tessellation settings.
    pub fn lods(&self) -> &LodSet {
        &self.lods
    }

    /// Meshes of a key.
    pub fn get(&self, key: ShapeKey) -> Option<&Arc<ShapeMeshes>> {
        self.map.get(&key)
    }

    /// Adds meshes made elsewhere (a display cache), keeping existing ones.
    pub fn insert(&mut self, key: ShapeKey, meshes: Arc<ShapeMeshes>) {
        self.map.entry(key).or_insert(meshes);
    }

    /// Number of cached shapes.
    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// Whether nothing is cached.
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// How many bodies have been tessellated.
    pub fn tessellations(&self) -> usize {
        self.tessellations
    }

    /// Keys and, where missing, meshes for the bodies, in parallel. Results
    /// are in input order and do not depend on the number of threads.
    pub fn ensure(&mut self, bodies: &[Arc<Body>]) -> Vec<Result<ShapeKey, FeatError>> {
        let keys: Vec<Result<ShapeKey, FeatError>> =
            bodies.par_iter().map(|b| ShapeKey::of(b)).collect();
        let mut seen = BTreeSet::new();
        let missing: Vec<(ShapeKey, &Arc<Body>)> = keys
            .iter()
            .zip(bodies)
            .filter_map(|(k, b)| k.as_ref().ok().map(|&k| (k, b)))
            .filter(|(k, _)| !self.map.contains_key(k) && seen.insert(*k))
            .collect();
        let lods = &self.lods;
        let made: Vec<_> = missing
            .par_iter()
            .map(|(k, b)| (*k, tessellate_lods(b, lods)))
            .collect();
        let mut failed = BTreeMap::new();
        for (key, result) in made {
            self.tessellations += 1;
            match result {
                Ok(levels) => {
                    self.map.insert(key, Arc::new(ShapeMeshes::new(levels)));
                }
                Err(e) => {
                    failed.insert(key, e.to_string());
                }
            }
        }
        keys.into_iter()
            .map(|k| {
                let k = k?;
                match failed.get(&k) {
                    Some(reason) => Err(FeatError::Shape(reason.clone())),
                    None => Ok(k),
                }
            })
            .collect()
    }

    /// Drops unused shapes beyond the `spare` kept for quick undo.
    pub fn retain(&mut self, used: &BTreeSet<ShapeKey>, spare: usize) {
        let mut kept = 0;
        self.map.retain(|k, _| {
            used.contains(k) || {
                kept += 1;
                kept <= spare
            }
        });
    }
}
