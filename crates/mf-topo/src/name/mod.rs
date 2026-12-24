//! Persistent sub-shape names.
//!
//! A feature refers to a face, edge or vertex of a rebuilt body by name, never
//! by id. Only faces store a name; edge and vertex names are derived from the
//! faces around them by [`NameIndex`].
//!
//! # Faces
//!
//! A [`FaceName`] is an [`Origin`] (which feature, which role, which generating
//! element) and a `piece` number. Names are optional: a body may be built
//! without them and passes [`Body::check`](crate::Body::check), but every
//! modelling operation names every face. Two faces with equal names are a
//! defect.
//!
//! # Copies
//!
//! Patterns and mirrors copy geometry. A copy keeps the [`Origin`] of each face
//! and sets its `instance` to an [`instance_marker`] of the copying feature and
//! the place of the copy, so that faces of different instances never share a
//! name and a name does not change when the number of instances does. The
//! original has instance 0 and is stored as before.
//! [`Body::with_instance`](crate::Body::with_instance) marks a body; marking a
//! copy again (a pattern of a pattern) gives a hash of both markers.
//!
//! # Pieces
//!
//! The same rule numbers faces of one origin, edges between one pair of face
//! names and vertices where one set of faces meets: **piece 0 means the only
//! member; the members of a group of two or more are numbered from 1.** So a
//! reference recorded while a sub-shape was alone never resolves silently to
//! one of several, nor the reverse: [`NameIndex::resolve`] reports
//! [`Resolution::Moved`] with every candidate. A piece `k >= 1` still resolves
//! [`Resolution::Exact`] while its group has at least `k` (and two) members.
//! Numbers follow the order below, not history: within a group of two or more, a
//! member added or removed ahead of others shifts theirs, and that is not
//! detected.
//!
//! # Ordering rules for pieces
//!
//! None of the rules looks at ids, so the order in which entities were added
//! does not matter.
//!
//! **Faces** of one origin:
//! 1. topological signature: the sorted origins of the neighbouring faces
//!    (distinct faces sharing an edge, the face itself excluded; an unnamed
//!    neighbour sorts first; a shorter list that is a prefix sorts first);
//! 2. if every face of the origin lies on the same surface (same kind, and the
//!    same point for the same `(u, v)` within tolerance), as the pieces of a
//!    split face do, their place in that surface's parameter space:
//!    the centre of the outer loop's `(u, v)` box, its width and height, then
//!    the mean of the pcurve middles relative to that centre. In a periodic
//!    direction the centre is taken within one period from 0 (a value within
//!    tolerance of the period counts as 0), so a face straddling the seam sorts
//!    by where its middle is; a face going all the way round counts as 0;
//! 3. otherwise (different surfaces), in world coordinates: the centroid of the
//!    outer loop's vertices, `x` then `y` then `z`; the lower then the upper
//!    corner of their box; the mean of the surface points at the middle of
//!    every coedge; the mean face normal at those points.
//!
//! **Edges** between the same two face names:
//! 1. the sorted names of the other faces at the two end vertices;
//! 2. for each of the edge's faces in name order, the lower then the upper
//!    corner, in that face's `(u, v)` space, of the box of the pcurve middles;
//! 3. the point at the middle of the edge's parameter range;
//! 4. the lower then the upper corner of the box of the two end points;
//! 5. the same box for the points at one and three quarters of the range.
//!
//! **Vertices** meeting the same face names:
//! 1. for each face in name order, the lower then the upper corner, in its
//!    `(u, v)` space, of the box of the pcurve points at the vertex;
//! 2. the point, `x` then `y` then `z`.
//!
//! Numbers are compared one column at a time: values are sorted and a new class
//! starts where two neighbours differ by more than the tolerance (linear for
//! points, angular for normals); the next column orders each class. Only
//! entities equal in every column (coincident ones) fall back to id order.
//!
//! # What keeps a piece
//!
//! Face pieces are assigned when a body is built and then stored. Parameter
//! space moves with the body, so rebuilding it elsewhere numbers the pieces of
//! a split face the same way; only groups on different surfaces (rule 3) depend
//! on world placement. [`Body::transformed`](crate::Body::transformed) keeps
//! stored pieces, mirrors included, but a mirrored body numbered anew (by
//! rebuilding it or
//! [`with_canonical_pieces`](crate::Body::with_canonical_pieces)) may order its
//! pieces differently, because mirroring can turn a parameter direction or a
//! world axis round. Edge and vertex pieces are derived each time; their
//! parameter-space rules come first, so rigid motions and uniform scaling leave
//! them alone, while a mirror may swap them.
//!
//! [`Body::with_feature`](crate::Body::with_feature) renumbers only an origin
//! that two different old origins (feature 0 and `feature`) become.
//! [`Body::merge`](crate::Body::merge) renumbers only the faces of an origin
//! that occurs in two or more of its inputs. All other pieces are untouched.

mod index;
mod instance;
mod pieces;
mod single;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

pub use index::{NameIndex, Resolution, SubShapeId};
pub(crate) use instance::nested;
pub use instance::{MAX_INSTANCE_INDEX, instance_marker, instance_parts};
pub(crate) use pieces::assign;

/// Most faces accepted round one vertex in a stored [`VertexName`].
const MAX_VERTEX_FACES: usize = 1 << 16;
/// Serialised code of `Role::Other(0)`.
const OTHER: u32 = 1 << 16;

/// What the generating element did for its feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    /// A face of a primitive solid.
    Primitive,
    /// Cap at the start of a sweep.
    StartCap,
    /// Cap at the end of a sweep.
    EndCap,
    /// Face swept by a profile element.
    Side,
    /// Fillet, chamfer or other blend.
    Blend,
    /// A role defined by an operation.
    Other(u16),
}

impl Role {
    /// The face of a fillet: a blend rolled along an edge, or its corner patch.
    pub const FILLET: Role = Role::Other(0xF111);
    /// The face of a chamfer, corner triangles included.
    pub const CHAMFER: Role = Role::Other(0xC4A0);
    /// A wall face made by a shell, offset from another face.
    pub const SHELL: Role = Role::Other(0x5E11);
}

impl Serialize for Role {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let code = match *self {
            Role::Primitive => 0,
            Role::StartCap => 1,
            Role::EndCap => 2,
            Role::Side => 3,
            Role::Blend => 4,
            Role::Other(n) => OTHER + u32::from(n),
        };
        s.serialize_u32(code)
    }
}

impl<'de> Deserialize<'de> for Role {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match u32::deserialize(d)? {
            0 => Role::Primitive,
            1 => Role::StartCap,
            2 => Role::EndCap,
            3 => Role::Side,
            4 => Role::Blend,
            code => code
                .checked_sub(OTHER)
                .and_then(|n| u16::try_from(n).ok())
                .map(Role::Other)
                .ok_or_else(|| D::Error::custom("unknown name role"))?,
        })
    }
}

/// Where a face came from. Serialised as `[feature, role, element]`, and
/// `[feature, role, element, instance]` for a copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Origin {
    /// Generating feature; 0 while not yet assigned.
    pub feature: u64,
    /// Role within that feature.
    pub role: Role,
    /// Generating element: a documented face index for [`Role::Primitive`],
    /// the profile element id for [`Role::Side`], otherwise 0 or a value
    /// defined by the operation.
    pub element: u64,
    /// Which copy of the feature's geometry: 0 for the original, otherwise an
    /// [`instance_marker`].
    pub instance: u64,
}

impl From<(u64, Role, u64)> for Origin {
    fn from((feature, role, element): (u64, Role, u64)) -> Self {
        Origin {
            feature,
            role,
            element,
            instance: 0,
        }
    }
}

/// The stored name of a face. Serialised as `[feature, role, element, piece]`,
/// and `[feature, role, element, piece, instance]` for a copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FaceName {
    /// Where the face came from.
    pub origin: Origin,
    /// 0 for the only face of its origin, otherwise from 1.
    pub piece: u32,
}

impl FaceName {
    /// The name of the only face of an origin.
    pub fn new(feature: u64, role: Role, element: u64) -> Self {
        FaceName {
            origin: Origin {
                feature,
                role,
                element,
                instance: 0,
            },
            piece: 0,
        }
    }
}

/// The derived name of an edge. A seam and a boundary edge of a sheet list
/// their one face twice. Serialised as `[[face, face], piece]`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "([FaceName; 2], u32)", into = "([FaceName; 2], u32)")]
pub struct EdgeName {
    /// The faces on the two sides, sorted.
    pub faces: [FaceName; 2],
    /// 0 for the only edge between these faces, otherwise from 1.
    pub piece: u32,
}

impl EdgeName {
    /// The name of an edge between `a` and `b`, given in either order.
    pub fn new(a: FaceName, b: FaceName, piece: u32) -> Self {
        EdgeName {
            faces: [a.min(b), a.max(b)],
            piece,
        }
    }
}

impl TryFrom<([FaceName; 2], u32)> for EdgeName {
    type Error = &'static str;
    fn try_from((faces, piece): ([FaceName; 2], u32)) -> Result<Self, Self::Error> {
        if faces[0] <= faces[1] {
            Ok(EdgeName { faces, piece })
        } else {
            Err("edge name faces are not sorted")
        }
    }
}

impl From<EdgeName> for ([FaceName; 2], u32) {
    fn from(n: EdgeName) -> Self {
        (n.faces, n.piece)
    }
}

/// The derived name of a vertex. Serialised as `[[face, ...], piece]`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "(Vec<FaceName>, u32)", into = "(Vec<FaceName>, u32)")]
pub struct VertexName {
    /// The faces meeting at the vertex, sorted and distinct.
    pub faces: Vec<FaceName>,
    /// 0 for the only vertex where these faces meet, otherwise from 1.
    pub piece: u32,
}

impl VertexName {
    /// The name of a vertex where `faces` meet, given in any order.
    pub fn new(mut faces: Vec<FaceName>, piece: u32) -> Self {
        faces.sort_unstable();
        faces.dedup();
        VertexName { faces, piece }
    }
}

impl TryFrom<(Vec<FaceName>, u32)> for VertexName {
    type Error = &'static str;
    fn try_from((faces, piece): (Vec<FaceName>, u32)) -> Result<Self, Self::Error> {
        let ordered = faces.windows(2).all(|w| w[0] < w[1]);
        if ordered && !faces.is_empty() && faces.len() <= MAX_VERTEX_FACES {
            Ok(VertexName { faces, piece })
        } else {
            Err("vertex name faces must be a sorted, distinct, non-empty list")
        }
    }
}

impl From<VertexName> for (Vec<FaceName>, u32) {
    fn from(n: VertexName) -> Self {
        (n.faces, n.piece)
    }
}

/// The name of any sub-shape.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SubShapeName {
    /// A face.
    Face(FaceName),
    /// An edge.
    Edge(EdgeName),
    /// A vertex.
    Vertex(VertexName),
}
