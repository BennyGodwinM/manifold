//! The mesh and its binary form.
//!
//! Layout, all little-endian: magic `MFM`, version byte, five `u32` counts
//! (vertices, indices, faces, edge line points, edges), then positions and
//! normals (`3 f32` each), indices (`u32`), face ranges (`id, start, end` as
//! `u32`), edge line points (`3 f32`) and edge ranges (as face ranges).

use std::ops::Range;

use mf_math::Aabb3;
use mf_topo::{EdgeId, FaceId};

use crate::bounds_of;
use crate::error::TessError;

/// Version written by [`Mesh::to_bytes`].
pub const FORMAT_VERSION: u8 = 1;
const MAGIC: &[u8; 3] = b"MFM";
const HEADER: usize = 4 + 5 * 4;

/// A triangle mesh of a body with its edge polylines.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Mesh {
    /// Vertex positions. Vertices are shared within a face and repeated,
    /// bit-identical, across faces.
    pub positions: Vec<[f32; 3]>,
    /// Outward unit normal per vertex.
    pub normals: Vec<[f32; 3]>,
    /// Three per triangle, counter-clockwise seen from outside.
    pub indices: Vec<u32>,
    /// Range of `indices` belonging to each face, in face-id order.
    pub face_ranges: Vec<(FaceId, Range<u32>)>,
    /// Line list (two points per segment) of every edge, each edge once.
    pub edge_lines: Vec<[f32; 3]>,
    /// Range of `edge_lines` points belonging to each edge, in edge-id order.
    pub edge_ranges: Vec<(EdgeId, Range<u32>)>,
    /// Box of all positions and edge points; empty for an empty mesh.
    pub bounds: Aabb3,
}

fn put_u32(out: &mut Vec<u8>, x: usize) {
    out.extend_from_slice(&u32::try_from(x).unwrap_or(u32::MAX).to_le_bytes());
}

fn put_points(out: &mut Vec<u8>, points: &[[f32; 3]]) {
    for x in points.iter().flatten() {
        out.extend_from_slice(&x.to_le_bytes());
    }
}

fn put_range(out: &mut Vec<u8>, id: u32, r: &Range<u32>) {
    for x in [id, r.start, r.end] {
        out.extend_from_slice(&x.to_le_bytes());
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl Reader<'_> {
    fn word(&mut self) -> Result<[u8; 4], TessError> {
        let (head, tail) = self
            .bytes
            .split_first_chunk::<4>()
            .ok_or(TessError::Decode("tess.data.truncated"))?;
        self.bytes = tail;
        Ok(*head)
    }

    fn u32(&mut self) -> Result<u32, TessError> {
        self.word().map(u32::from_le_bytes)
    }

    fn points(&mut self, n: usize) -> Result<Vec<[f32; 3]>, TessError> {
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            let mut p = [0.0; 3];
            for x in &mut p {
                *x = f32::from_le_bytes(self.word()?);
                if !x.is_finite() {
                    return Err(TessError::Decode("tess.data.non_finite_number"));
                }
            }
            out.push(p);
        }
        Ok(out)
    }

    /// Ranges with increasing ids that tile `0..total` in steps of `step`.
    fn ranges(
        &mut self,
        n: usize,
        total: u32,
        step: u32,
    ) -> Result<Vec<(u32, Range<u32>)>, TessError> {
        let mut out: Vec<(u32, Range<u32>)> = Vec::with_capacity(n);
        let mut at = 0;
        for _ in 0..n {
            let (id, start, end) = (self.u32()?, self.u32()?, self.u32()?);
            if out.last().is_some_and(|(last, _)| *last >= id) {
                return Err(TessError::Decode("tess.data.ids_out_of_order"));
            }
            if start != at || end < start || end > total || !(end - start).is_multiple_of(step) {
                return Err(TessError::Decode("tess.data.bad_range"));
            }
            at = end;
            out.push((id, start..end));
        }
        if at != total {
            return Err(TessError::Decode("tess.data.ranges_do_not_cover_the_data"));
        }
        Ok(out)
    }
}

impl Mesh {
    /// Number of triangles.
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Sets the box from the positions and edge points.
    pub fn compute_bounds(&mut self) {
        self.bounds = bounds_of(&self.positions, &self.edge_lines);
    }

    /// Compact binary form for the display cache.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.push(FORMAT_VERSION);
        for n in [
            self.positions.len(),
            self.indices.len(),
            self.face_ranges.len(),
            self.edge_lines.len(),
            self.edge_ranges.len(),
        ] {
            put_u32(&mut out, n);
        }
        put_points(&mut out, &self.positions);
        put_points(&mut out, &self.normals);
        for i in &self.indices {
            out.extend_from_slice(&i.to_le_bytes());
        }
        for (id, r) in &self.face_ranges {
            put_range(&mut out, id.0, r);
        }
        put_points(&mut out, &self.edge_lines);
        for (id, r) in &self.edge_ranges {
            put_range(&mut out, id.0, r);
        }
        out
    }

    /// Reads [`Mesh::to_bytes`] output, validating everything. Memory use is
    /// bounded by the length of `bytes`.
    pub fn from_bytes(bytes: &[u8]) -> Result<Mesh, TessError> {
        if bytes.len() < HEADER || !bytes.starts_with(MAGIC) {
            return Err(TessError::Decode("tess.data.not_mesh_data"));
        }
        if bytes[3] != FORMAT_VERSION {
            return Err(TessError::Decode("tess.data.unsupported_version"));
        }
        let mut r = Reader { bytes: &bytes[4..] };
        let mut counts = [0u32; 5];
        for c in &mut counts {
            *c = r.u32()?;
        }
        let [nv, ni, nf, nl, ne] = counts;
        // The length implied by the counts must be exactly what is there,
        // which bounds every allocation below. u128 cannot overflow here.
        let need = 24 * u128::from(nv)
            + 4 * u128::from(ni)
            + 12 * u128::from(nf)
            + 12 * u128::from(nl)
            + 12 * u128::from(ne);
        if need != r.bytes.len() as u128 {
            return Err(TessError::Decode(
                "tess.data.length_does_not_match_the_counts",
            ));
        }
        if !ni.is_multiple_of(3) || !nl.is_multiple_of(2) {
            return Err(TessError::Decode("tess.data.incomplete_triangle_or_line"));
        }
        let positions = r.points(nv as usize)?;
        let normals = r.points(nv as usize)?;
        let mut indices = Vec::with_capacity(ni as usize);
        for _ in 0..ni {
            let i = r.u32()?;
            if i >= nv {
                return Err(TessError::Decode("tess.data.index_out_of_range"));
            }
            indices.push(i);
        }
        let face_ranges = r
            .ranges(nf as usize, ni, 3)?
            .into_iter()
            .map(|(id, range)| (FaceId(id), range))
            .collect();
        let edge_lines = r.points(nl as usize)?;
        let edge_ranges = r
            .ranges(ne as usize, nl, 2)?
            .into_iter()
            .map(|(id, range)| (EdgeId(id), range))
            .collect();
        let bounds: Aabb3 = bounds_of(&positions, &edge_lines);
        Ok(Mesh {
            positions,
            normals,
            indices,
            face_ranges,
            edge_lines,
            edge_ranges,
            bounds,
        })
    }
}
