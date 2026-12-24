//! The `DISP` section: meshes per shape and which node shows which shape.
//!
//! Little-endian, stored LZ4-compressed by the container:
//!
//! ```text
//! "MDSP"  version u32  lod_fingerprint u128
//! shape_count u32, per shape (ascending key):
//!     key u128  level_count u8, per level: length u32, mf-tess mesh bytes
//! node_count u32, per node (ascending id):
//!     node u64  fingerprint u128  key_count u32, keys u128...
//!     error_length u32, UTF-8 bytes (0 = no error)
//! ```

use mf_diag::msg::Msg;
use std::collections::BTreeMap;
use std::sync::Arc;

use mf_doc::{Codec, NodeId, Section};
use mf_tess::Mesh;

use crate::error::FeatError;
use crate::shape::{ShapeKey, ShapeMeshes};

/// Section tag.
pub const DISP_TAG: [u8; 4] = *b"DISP";
/// Version written by this build.
pub const DISP_VERSION: u32 = 1;
/// Largest decoded section accepted.
pub const MAX_DISP_BYTES: u64 = 1 << 29;
const MAGIC: &[u8; 4] = b"MDSP";
const MAX_LEVELS: usize = 16;
const MAX_ERROR: usize = 16 * 1024;

/// What one node shows.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NodeDisplay {
    /// [`crate::node_fingerprint`] of the node the entry was made from.
    pub fingerprint: u128,
    /// Shapes, in the order the feature produced them.
    pub keys: Vec<ShapeKey>,
    /// Rebuild error, so that the tree can show it without rebuilding.
    pub error: Option<String>,
}

/// Contents of a `DISP` section.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DisplayCache {
    /// [`crate::lod_fingerprint`] of the settings the meshes were made with.
    pub lod_fingerprint: u128,
    /// Meshes by shape.
    pub shapes: BTreeMap<ShapeKey, Arc<ShapeMeshes>>,
    /// Display entries by node.
    pub nodes: BTreeMap<NodeId, NodeDisplay>,
}

fn bad(key: &'static str) -> FeatError {
    FeatError::Display(Msg::new(key))
}

fn put_len(out: &mut Vec<u8>, n: usize) -> Result<(), FeatError> {
    let n = u32::try_from(n).map_err(|_| bad("feat.display.large"))?;
    out.extend_from_slice(&n.to_le_bytes());
    Ok(())
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], FeatError> {
        if n > self.0.len() {
            return Err(bad("feat.display.truncated"));
        }
        let (head, tail) = self.0.split_at(n);
        self.0 = tail;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], FeatError> {
        let mut out = [0; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    fn u32(&mut self) -> Result<u32, FeatError> {
        self.array().map(u32::from_le_bytes)
    }

    fn len(&mut self) -> Result<usize, FeatError> {
        usize::try_from(self.u32()?).map_err(|_| bad("feat.display.large"))
    }

    fn u128(&mut self) -> Result<u128, FeatError> {
        self.array().map(u128::from_le_bytes)
    }
}

impl DisplayCache {
    /// Serialised form; the same contents give the same bytes.
    ///
    /// # Errors
    /// A count does not fit the format.
    pub fn encode(&self) -> Result<Vec<u8>, FeatError> {
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&DISP_VERSION.to_le_bytes());
        out.extend_from_slice(&self.lod_fingerprint.to_le_bytes());
        put_len(&mut out, self.shapes.len())?;
        for (key, meshes) in &self.shapes {
            out.extend_from_slice(&key.0.to_le_bytes());
            let levels = u8::try_from(meshes.lods.len())
                .ok()
                .filter(|&n| n > 0 && usize::from(n) <= MAX_LEVELS)
                .ok_or_else(|| bad("feat.display.levels"))?;
            out.push(levels);
            for mesh in &meshes.lods {
                let bytes = mesh.to_bytes();
                put_len(&mut out, bytes.len())?;
                out.extend_from_slice(&bytes);
            }
        }
        put_len(&mut out, self.nodes.len())?;
        for (id, entry) in &self.nodes {
            out.extend_from_slice(&id.0.to_le_bytes());
            out.extend_from_slice(&entry.fingerprint.to_le_bytes());
            put_len(&mut out, entry.keys.len())?;
            for key in &entry.keys {
                out.extend_from_slice(&key.0.to_le_bytes());
            }
            let error = entry.error.as_deref().unwrap_or_default();
            let mut end = error.len().min(MAX_ERROR);
            while !error.is_char_boundary(end) {
                end -= 1;
            }
            put_len(&mut out, end)?;
            out.extend_from_slice(&error.as_bytes()[..end]);
        }
        Ok(out)
    }

    /// Reads [`DisplayCache::encode`] output, validating everything. Every
    /// allocation is bounded by the length of `bytes`.
    ///
    /// # Errors
    /// [`FeatError::Display`] or [`FeatError::DisplayVersion`].
    pub fn decode(bytes: &[u8]) -> Result<Self, FeatError> {
        let mut r = Reader(bytes);
        if r.array::<4>()? != *MAGIC {
            return Err(bad("feat.display.not_cache"));
        }
        let version = r.u32()?;
        if version != DISP_VERSION {
            return Err(FeatError::DisplayVersion(version));
        }
        let mut cache = Self {
            lod_fingerprint: r.u128()?,
            ..Self::default()
        };
        // Loops end at the first short read, so a huge count cannot make
        // them run or allocate beyond the data.
        for _ in 0..r.len()? {
            let key = ShapeKey(r.u128()?);
            if cache
                .shapes
                .last_key_value()
                .is_some_and(|(k, _)| *k >= key)
            {
                return Err(bad("feat.display.shape_order"));
            }
            let levels = usize::from(r.array::<1>()?[0]);
            if levels == 0 || levels > MAX_LEVELS {
                return Err(bad("feat.display.levels"));
            }
            let mut lods = Vec::with_capacity(levels);
            for _ in 0..levels {
                let n = r.len()?;
                let mesh = Mesh::from_bytes(r.take(n)?)
                    .map_err(|e| FeatError::Display(Msg::verbatim(e)))?;
                lods.push(mesh);
            }
            cache.shapes.insert(key, Arc::new(ShapeMeshes::new(lods)));
        }
        for _ in 0..r.len()? {
            let id = NodeId(u64::from_le_bytes(r.array()?));
            if cache.nodes.last_key_value().is_some_and(|(k, _)| *k >= id) {
                return Err(bad("feat.display.node_order"));
            }
            let fingerprint = r.u128()?;
            let count = r.len()?;
            if count.checked_mul(16).is_none_or(|n| n > r.0.len()) {
                return Err(bad("feat.display.truncated"));
            }
            let mut keys = Vec::with_capacity(count);
            for _ in 0..count {
                let key = ShapeKey(r.u128()?);
                if !cache.shapes.contains_key(&key) {
                    return Err(bad("feat.display.missing_shape"));
                }
                keys.push(key);
            }
            let n = r.len()?;
            if n > MAX_ERROR {
                return Err(bad("feat.display.error_long"));
            }
            let text = std::str::from_utf8(r.take(n)?).map_err(|_| bad("feat.display.text"))?;
            let error = (!text.is_empty()).then(|| text.to_owned());
            cache.nodes.insert(
                id,
                NodeDisplay {
                    fingerprint,
                    keys,
                    error,
                },
            );
        }
        if !r.0.is_empty() {
            return Err(bad("feat.display.trailing"));
        }
        Ok(cache)
    }

    /// The compressed container section.
    ///
    /// # Errors
    /// As [`DisplayCache::encode`].
    pub fn to_section(&self) -> Result<Section, FeatError> {
        Ok(Section::new(DISP_TAG, Codec::Lz4, &self.encode()?))
    }

    /// Reads a container section.
    ///
    /// # Errors
    /// Decompression and [`DisplayCache::decode`] errors.
    pub fn from_section(section: &Section) -> Result<Self, FeatError> {
        let data = section.data_with_limit(MAX_DISP_BYTES)?;
        Self::decode(&data)
    }
}
