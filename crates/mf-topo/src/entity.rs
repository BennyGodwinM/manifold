//! The entities of a body. See the crate documentation for the conventions.

use mf_geom::{Curve2, Curve3, Surface};
use mf_math::{DVec3, Interval};
use serde::{Deserialize, Serialize};

use crate::ids::{CoedgeId, EdgeId, FaceId, LoopId, ShellId, VertexId};

/// Whether a body bounds material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BodyKind {
    /// Closed shells bounding material; every edge is used exactly twice.
    Solid,
    /// Faces that need not close; an edge is used once or twice.
    Sheet,
}

/// Opaque label used for persistent naming.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Tag {
    /// Feature that created the entity.
    pub feature: u64,
    /// Role within that feature.
    pub index: u32,
}

/// A point of the model.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Vertex {
    /// Position.
    pub point: DVec3,
}

/// A bounded piece of a 3-D curve between two vertices.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    /// Underlying curve.
    pub curve: Curve3,
    /// Parameter range on the curve, `lo < hi`.
    #[serde(with = "interval_serde")]
    pub range: Interval,
    /// Vertex at `range.lo`.
    pub start: VertexId,
    /// Vertex at `range.hi` (equal to `start` for a closed edge).
    pub end: VertexId,
    /// Optional persistent label.
    pub tag: Option<Tag>,
}

/// One use of an edge (or of a singular point) by a loop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Coedge {
    /// The edge, or `None` for a degenerate coedge at a surface singularity.
    pub edge: Option<EdgeId>,
    /// The vertex of a degenerate coedge; `None` otherwise.
    pub vertex: Option<VertexId>,
    /// Whether the coedge runs against its edge.
    pub reversed: bool,
    /// Curve in the face's parameter space, in the coedge direction.
    pub pcurve: Curve2,
    /// Parameter range on the pcurve.
    #[serde(with = "interval_serde")]
    pub pcurve_range: Interval,
    /// Owning loop.
    pub loop_: LoopId,
    /// Following coedge of the loop.
    pub next: CoedgeId,
    /// Preceding coedge of the loop.
    pub prev: CoedgeId,
    /// The other use of the edge.
    pub mate: Option<CoedgeId>,
}

/// A closed cycle of coedges on a face.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Loop {
    /// Owning face.
    pub face: FaceId,
    /// Entry into the cycle.
    pub first_coedge: CoedgeId,
}

/// A trimmed region of a surface.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Face {
    /// Underlying surface.
    pub surface: Surface,
    /// Whether the face normal is opposite to the surface normal.
    pub reversed: bool,
    /// Outer loop first, then inner loops.
    pub loops: Vec<LoopId>,
    /// Owning shell.
    pub shell: ShellId,
    /// Optional persistent label.
    pub tag: Option<Tag>,
}

/// A connected set of faces.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shell {
    /// Faces of the shell.
    pub faces: Vec<FaceId>,
    /// Whether the shell bounds a cavity inside another shell.
    pub void: bool,
}

mod interval_serde {
    use mf_math::Interval;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(r: &Interval, s: S) -> Result<S::Ok, S::Error> {
        [r.lo, r.hi].serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Interval, D::Error> {
        let [lo, hi] = <[f64; 2]>::deserialize(d)?;
        Ok(Interval { lo, hi })
    }
}
