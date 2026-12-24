//! Boundary-representation topology of the Manifold CAD kernel.
//!
//! A [`Body`] owns its vertices, edges, coedges, loops, faces and shells in
//! typed arenas addressed by `u32` ids. It is built with [`BodyBuilder`], never
//! mutated afterwards, and validated by [`Body::check`].
//!
//! # Conventions
//!
//! These are invariants: the checker enforces them and consumers (tessellation,
//! mass properties, booleans) may rely on them.
//!
//! * **Face sense.** The face normal is the surface normal (`du x dv`), or its
//!   opposite when [`Face::reversed`] is set. In a solid it points out of the
//!   material.
//! * **Loop winding.** Seen against the face normal, the outer loop (first in
//!   [`Face::loops`]) runs counter-clockwise and inner loops clockwise. In the
//!   `(u, v)` plane this means: outer loop counter-clockwise (positive area)
//!   when `reversed` is false, clockwise when it is true; inner loops the
//!   opposite.
//! * **Coedge direction.** A coedge runs along its edge from `start` to `end`,
//!   or from `end` to `start` when [`Coedge::reversed`] is set. Its pcurve
//!   traverses in the coedge direction, with increasing parameter.
//! * **Same parameter.** Pcurve and edge curve correspond through the affine
//!   map between their ranges: at fraction `f` of the pcurve range the surface
//!   point equals the edge point at fraction `f` of the edge range (`1 - f` for
//!   a reversed coedge). Sampling an edge once therefore gives matching points
//!   on both faces.
//! * **Seams.** A face that wraps round a periodic surface has a seam: a real
//!   edge used twice by that face, with opposite senses and pcurves one period
//!   apart. Each coedge is the other's mate. A closed edge has `start == end`.
//! * **Poles and apexes.** Where a surface collapses to a point (sphere pole,
//!   cone apex) the loop has a degenerate coedge: no edge, a vertex, and a
//!   pcurve along the collapsed side, so that the parameter-space boundary is a
//!   closed loop. Degenerate coedges have no mate and do not count as edges.
//! * **Closure.** Consecutive pcurves meet in parameter space, possibly after a
//!   shift by a whole period; see [`Body::loop_uv`].
//! * **Euler-Poincare.** Per closed shell `V - E + 2F - L = 2 - 2G`, where `L`
//!   counts loops and `G` is the genus.
//! * **Lumps.** A body may have several shells that are not voids; each is a
//!   separate lump (see [`Body::merge`]).
//! * **Names.** Faces carry persistent names; see [`name`].

mod body;
mod builder;
pub mod bvh;
mod cache;
mod carry;
mod check;
mod check_loops;
mod compose;
mod entity;
mod error;
mod ids;
pub mod integrate;
pub mod name;
mod reason;
mod separated;
mod splice;
#[doc(hidden)]
pub mod timing;
mod transform;

pub use body::{Body, BodyData};
pub use builder::{BodyBuilder, CoedgeSpec};
pub use cache::FaceGeometry;
pub use carry::Carried;
pub use check::{Defect, DefectKind};
pub use entity::{BodyKind, Coedge, Edge, Face, Loop, Shell, Vertex};
pub use error::TopoError;
pub use ids::{CoedgeId, EdgeId, Entity, FaceId, LoopId, ShellId, VertexId};
pub use reason::Reason;
pub use splice::{Rewrite, Splice};
pub use transform::reflection;

pub use name::{
    EdgeName, FaceName, NameIndex, Origin, Resolution, Role, SubShapeId, SubShapeName, VertexName,
};
