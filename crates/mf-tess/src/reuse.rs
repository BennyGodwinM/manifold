//! Face meshes kept from one body to the next. An operation that carries a
//! face over unchanged shares its cached geometry between the two bodies; if
//! the face's boundary is also sampled as before, its triangles are the same,
//! so they are taken from here instead of being computed again.

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, OnceLock};

use mf_topo::{Body, FaceGeometry, FaceId};

use crate::edges::EdgeSamples;
use crate::face::FacePlan;

/// Triangles of one face with local indices.
#[derive(Debug, Default)]
pub struct FaceMesh {
    /// Vertex positions, in the order the triangles first use them.
    pub positions: Vec<[f32; 3]>,
    /// One normal per vertex.
    pub normals: Vec<[f32; 3]>,
    /// Indices into the vertices of this face.
    pub triangles: Vec<[u32; 3]>,
    /// For the user of the mesh to keep a hash of it in, computed once.
    pub tag: OnceLock<u128>,
}

impl FaceMesh {
    fn bytes(&self) -> usize {
        128 + self.positions.len() * 24 + self.triangles.len() * 12
    }
}

/// What a face mesh was computed from: the face and how its boundary and grid
/// were sampled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Key {
    geometry: usize,
    samples: u64,
}

struct Entry {
    /// Held so that the address in the key stays this geometry's.
    _geometry: Arc<FaceGeometry>,
    mesh: Arc<FaceMesh>,
    used: u64,
}

/// Face meshes by face and sampling.
#[derive(Default)]
pub struct FaceCache {
    map: HashMap<Key, Entry>,
    bytes: usize,
    clock: u64,
    meshed: usize,
}

impl std::fmt::Debug for FaceCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FaceCache")
            .field("faces", &self.map.len())
            .field("bytes", &self.bytes)
            .finish()
    }
}

impl Clone for FaceCache {
    /// A copy starts empty: what is kept is only ever a saving.
    fn clone(&self) -> Self {
        Self::default()
    }
}

/// The key of a face of `body` under this plan and these edge samples; `None`
/// for a face the body cannot describe.
pub(crate) fn key(
    body: &Body,
    id: FaceId,
    plan: &FacePlan,
    samples: &[EdgeSamples],
    max_points: usize,
) -> Option<(Key, Arc<FaceGeometry>)> {
    let geometry = body.shared_face_geometry(id)?;
    let face = body.face(id)?;
    let mut h = DefaultHasher::new();
    face.reversed.hash(&mut h);
    plan.step.map(|s| s.map(f64::to_bits)).hash(&mut h);
    max_points.hash(&mut h);
    for &l in &face.loops {
        u8::MAX.hash(&mut h);
        for c in body.coedges_of_loop(l) {
            let c = body.coedge(c)?;
            c.reversed.hash(&mut h);
            if let Some(e) = c.edge {
                let s = samples.get(e.index())?;
                s.fractions.len().hash(&mut h);
                for f in &s.fractions {
                    f.to_bits().hash(&mut h);
                }
                for p in &s.points {
                    p.map(f32::to_bits).hash(&mut h);
                }
            }
        }
    }
    let key = Key {
        geometry: Arc::as_ptr(&geometry) as usize,
        samples: h.finish(),
    };
    Some((key, geometry))
}

impl FaceCache {
    /// Number of faces triangulated rather than found here.
    pub fn meshed(&self) -> usize {
        self.meshed
    }

    pub(crate) fn get(&mut self, key: Key) -> Option<Arc<FaceMesh>> {
        let clock = self.clock;
        let entry = self.map.get_mut(&key)?;
        entry.used = clock;
        Some(Arc::clone(&entry.mesh))
    }

    pub(crate) fn put(&mut self, key: Key, geometry: Arc<FaceGeometry>, mesh: Arc<FaceMesh>) {
        self.meshed += 1;
        self.bytes += mesh.bytes();
        let entry = Entry {
            _geometry: geometry,
            mesh,
            used: self.clock,
        };
        if let Some(old) = self.map.insert(key, entry) {
            self.bytes = self.bytes.saturating_sub(old.mesh.bytes());
        }
    }

    pub(crate) fn tick(&mut self) {
        self.clock += 1;
    }

    /// Forgets the faces longest unused until at most `bytes` are held.
    pub fn trim(&mut self, bytes: usize) {
        if self.bytes <= bytes {
            return;
        }
        let mut ages: Vec<(u64, usize)> = self
            .map
            .values()
            .map(|e| (e.used, e.mesh.bytes()))
            .collect();
        ages.sort_unstable_by(|a, b| b.cmp(a));
        let mut total = 0;
        let oldest = ages
            .iter()
            .find(|(_, size)| {
                total += size;
                total > bytes
            })
            .map(|&(used, _)| used);
        if let Some(oldest) = oldest {
            self.map.retain(|_, e| e.used > oldest);
            self.bytes = self.map.values().map(|e| e.mesh.bytes()).sum();
        }
    }
}
