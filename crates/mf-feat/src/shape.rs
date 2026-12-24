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
use crate::sketch::SketchOutput;
use crate::split::split;

/// The shapes of one body by the feature that made their faces, in ascending
/// feature order.
pub type FeatureShapes = Vec<(u64, ShapeKey)>;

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

    /// About how many bytes the meshes hold.
    pub fn size_bytes(&self) -> usize {
        self.lods
            .iter()
            .map(|m| {
                (m.positions.len() + m.normals.len() + m.edge_lines.len()) * 12
                    + m.indices.len() * 4
                    + (m.face_ranges.len() + m.edge_ranges.len()) * 16
            })
            .sum()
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
    /// Split bodies by the key of the whole body.
    splits: BTreeMap<ShapeKey, FeatureShapes>,
    tessellations: usize,
    /// When each shape was last in use, by a clock of [`ShapeCache::retain`].
    used: BTreeMap<ShapeKey, u64>,
    clock: u64,
    /// Dash length of construction curves (mm); 0 draws them solid.
    sketch_dash: f64,
}

/// Default dash length of construction curves (mm).
pub const DEFAULT_SKETCH_DASH: f64 = 2.0;

impl ShapeCache {
    /// An empty cache meshing with `lods`.
    pub fn new(lods: LodSet) -> Self {
        Self {
            lods,
            map: BTreeMap::new(),
            splits: BTreeMap::new(),
            tessellations: 0,
            used: BTreeMap::new(),
            clock: 0,
            sketch_dash: DEFAULT_SKETCH_DASH,
        }
    }

    /// Sets the dash length of construction curves (mm).
    pub fn set_sketch_dash(&mut self, dash: f64) {
        self.sketch_dash = dash;
    }

    /// Adds the line mesh of a sketch; `None` if it has no curve.
    ///
    /// # Errors
    /// A curve cannot be built.
    pub fn ensure_sketch(
        &mut self,
        sketch: &SketchOutput,
        tol: &mf_math::Tol,
    ) -> Result<Option<ShapeKey>, FeatError> {
        let mesh = sketch.display_mesh(&self.lods, self.sketch_dash, tol)?;
        Ok(mesh.map(|(key, meshes)| {
            self.insert(key, Arc::new(meshes));
            key
        }))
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
        self.used.insert(key, self.clock);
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
                    self.insert(key, Arc::new(ShapeMeshes::new(levels)));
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

    /// The body tessellated once and divided by feature, meshes added to the
    /// cache.
    ///
    /// # Errors
    /// The body cannot be hashed or meshed.
    pub fn ensure_split(&mut self, body: &Body) -> Result<FeatureShapes, FeatError> {
        let whole = ShapeKey::of(body)?;
        if let Some(known) = self.splits.get(&whole)
            && known.iter().all(|(_, key)| self.map.contains_key(key))
        {
            return Ok(known.clone());
        }
        let bad = |e: mf_tess::TessError| FeatError::Shape(e.to_string());
        let levels = tessellate_lods(body, &self.lods).map_err(bad)?;
        self.tessellations += 1;
        let mut out = FeatureShapes::new();
        for (feature, hash, meshes) in split(body, &levels).map_err(bad)? {
            let key = ShapeKey(hash);
            self.insert(key, Arc::new(ShapeMeshes::new(meshes)));
            out.push((feature, key));
        }
        self.splits.insert(whole, out.clone());
        Ok(out)
    }

    /// Drops unused shapes beyond the `spare` kept for quick undo.
    pub fn retain(&mut self, used: &BTreeSet<ShapeKey>, spare: usize) {
        self.retain_within(used, spare, usize::MAX);
    }

    /// [`ShapeCache::retain`] with the spare shapes also held to `bytes`.
    pub fn retain_within(&mut self, used: &BTreeSet<ShapeKey>, spare: usize, bytes: usize) {
        self.clock += 1;
        for &key in used {
            self.used.insert(key, self.clock);
        }
        // Of the unused, the most recently used stay.
        let mut unused: Vec<(u64, ShapeKey)> = self
            .map
            .keys()
            .filter(|k| !used.contains(k))
            .map(|&k| (self.used.get(&k).copied().unwrap_or(0), k))
            .collect();
        unused.sort_unstable_by(|a, b| b.cmp(a));
        let mut kept = 0_usize;
        for (at, (_, key)) in unused.into_iter().enumerate() {
            kept = kept.saturating_add(self.map.get(&key).map_or(0, |m| m.size_bytes()));
            if at >= spare || kept > bytes {
                self.map.remove(&key);
                self.used.remove(&key);
            }
        }
        let map = &self.map;
        self.splits
            .retain(|_, parts| parts.iter().all(|(_, key)| map.contains_key(key)));
    }
}
