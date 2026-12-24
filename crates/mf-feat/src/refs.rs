//! References to faces, edges and vertices of earlier features.
//!
//! A reference ([`mf_doc::SubRef`]) holds the node whose result carries the
//! sub-shape, its persistent name ([`SubShapeName`] as JSON text) and a hint: a
//! point on the sub-shape when it was last seen. [`resolve`] finds it again:
//! an exact name is used as it is; a name that is gone while others of the
//! same origin remain picks the one nearest the hint, but only if it is nearer
//! than every other by the re-attach ratio (`model.reference_margin`), and
//! says so; otherwise the reference is an error.
//!
//! # The frame of a sketch on a face
//!
//! The normal is the face's outward normal. The origin is the foot of the
//! perpendicular from the part's origin onto the face's plane. The x direction
//! is the part's X axis projected into the plane, or the Y axis where X is
//! (within [`AXIS_PARALLEL`]) along the normal. None of this depends on the
//! outline of the face, so it does not move when the face changes size.

use mf_diag::msg;
use mf_diag::msg::{Arg, Msg};
use mf_doc::{Document, NodeId, NodeState, SubRef, Value};
use mf_geom::Surface;
use mf_math::{DVec3, Frame, Tol};
use mf_tess::{Mesh, TessOptions, tessellate};
use mf_topo::{Body, FaceId, NameIndex, Resolution, SubShapeId, SubShapeName};

mod origin;
mod words;

pub use words::{face_role, named, words};

use crate::kernel;
pub use crate::reference_json::parse_reference;
use crate::registry::FeatureOutput;
pub(crate) use origin::missing_maker;
pub use origin::{maker, makers};

/// Default of the re-attach ratio: the next nearest candidate must be at least
/// this many times as far from the hint as the nearest.
pub const DEFAULT_REFERENCE_MARGIN: f64 = 2.0;
/// Below this length the projected X axis gives no direction.
pub const AXIS_PARALLEL: f64 = 1e-6;
/// A hint is renewed only when the sub-shape moved by more than this many
/// linear tolerances: display meshes are single precision, and smaller shifts
/// of curved sub-shapes are noise.
const HINT_SHIFT_TOLERANCES: f64 = 100.0;

/// A sub-shape found again.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found {
    /// The face, edge or vertex.
    pub id: SubShapeId,
    /// The point of it nearest the hint.
    pub point: DVec3,
    /// Whether it was re-attached: the stored name is gone.
    pub moved: bool,
}

/// The stored text of a name.
///
/// # Errors
/// The name cannot be written.
pub fn name_text(name: &SubShapeName) -> Result<String, Msg> {
    serde_json::to_string(name).map_err(Msg::verbatim)
}

/// The name stored in a reference.
///
/// # Errors
/// The text is not a name.
pub fn parse_name(text: &str) -> Result<SubShapeName, Msg> {
    serde_json::from_str(text).map_err(|e| msg!("feat.reference.name", reason = e.to_string()))
}

/// A name in words, its features by number (see [`words`]).
pub fn describe(name: &SubShapeName) -> String {
    words(name, &|_| None)
}

/// A reference that cannot be followed: said in words, its stored form logged.
fn broken(key: &'static str, name: &SubShapeName, stored: &str) -> Msg {
    let message = msg!(key, what = words::in_words(name, &|_| None));
    log::warn!("{message}: {stored}");
    message
}

/// Closest point to `p` on the triangle `a b c`.
fn on_triangle(p: DVec3, a: DVec3, b: DVec3, c: DVec3) -> DVec3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let sum = va + vb + vc;
    if sum.abs() <= f64::MIN_POSITIVE {
        return a;
    }
    a + ab * (vb / sum) + ac * (vc / sum)
}

fn on_segment(p: DVec3, a: DVec3, b: DVec3) -> DVec3 {
    let d = b - a;
    let t = d.dot(p - a) / d.length_squared().max(f64::MIN_POSITIVE);
    a + d * t.clamp(0.0, 1.0)
}

/// Outward unit normal and a point of a planar face.
fn plane_of(body: &Body, face: FaceId) -> Option<(DVec3, DVec3)> {
    let face = body.face(face)?;
    let Surface::Plane(plane) = &face.surface else {
        return None;
    };
    let frame = plane.frame();
    let n = if face.reversed { -frame.z } else { frame.z };
    Some((n.normalize(), frame.origin))
}

fn nearest(points: impl Iterator<Item = DVec3>, p: DVec3) -> Option<DVec3> {
    points.min_by(|a, b| a.distance_squared(p).total_cmp(&b.distance_squared(p)))
}

/// The point of a sub-shape nearest to `p` (on curved ones, of its display
/// mesh).
fn closest(body: &Body, mesh: &Mesh, id: SubShapeId, p: DVec3) -> Option<DVec3> {
    let at = |v: [f32; 3]| DVec3::new(v[0].into(), v[1].into(), v[2].into());
    match id {
        SubShapeId::Vertex(v) => body.vertex(v).map(|v| v.point),
        SubShapeId::Edge(e) => {
            let (_, range) = mesh.edge_ranges.iter().find(|(i, _)| *i == e)?;
            let line = mesh
                .edge_lines
                .get(range.start as usize..range.end as usize)?;
            let ends = line.as_chunks::<2>().0.iter();
            nearest(ends.map(|s| on_segment(p, at(s[0]), at(s[1]))), p)
        }
        SubShapeId::Face(f) => {
            let (_, range) = mesh.face_ranges.iter().find(|(i, _)| *i == f)?;
            let indices = mesh.indices.get(range.start as usize..range.end as usize)?;
            let corner = |i: u32| mesh.positions.get(i as usize).copied().map(at);
            let found =
                indices.as_chunks::<3>().0.iter().filter_map(|t| {
                    Some(on_triangle(p, corner(t[0])?, corner(t[1])?, corner(t[2])?))
                });
            let q = nearest(found, p)?;
            // A plane is known exactly; the mesh is only single precision.
            Some(plane_of(body, f).map_or(q, |(n, o)| q - n * n.dot(q - o)))
        }
    }
}

/// Finds referenced sub-shapes on one body, meshing and naming it once.
pub struct Resolver<'a> {
    body: &'a Body,
    names: NameIndex,
    mesh: Option<Mesh>,
    margin: f64,
    tol: Tol,
}

impl<'a> Resolver<'a> {
    /// For references into `body`, the current result they were made on.
    pub fn new(body: &'a Body, margin: f64, tol: &Tol) -> Self {
        Self {
            body,
            names: NameIndex::new(body, tol),
            mesh: None,
            margin,
            tol: *tol,
        }
    }

    /// Finds one reference.
    ///
    /// # Errors
    /// The name is lost, or its candidates cannot be told apart.
    pub fn find(&mut self, r: &SubRef) -> Result<Found, Msg> {
        let name = parse_name(&r.name)?;
        let lost = || broken("ref.lost", &name, &r.name);
        let candidates = match self.names.resolve(&name) {
            Resolution::Exact(id) => vec![(id, false)],
            Resolution::Moved(ids) => ids.into_iter().map(|id| (id, true)).collect(),
            Resolution::Lost => return Err(lost()),
        };
        if self.mesh.is_none() {
            let mesh = tessellate(self.body, &TessOptions::default()).map_err(Msg::verbatim)?;
            self.mesh = Some(mesh);
        }
        let Some(mesh) = &self.mesh else {
            return Err(lost());
        };
        let hint = DVec3::from_array(r.hint);
        let mut found = Vec::with_capacity(candidates.len());
        for (id, moved) in candidates {
            let point = closest(self.body, mesh, id, hint).ok_or_else(lost)?;
            found.push((point.distance(hint), Found { id, point, moved }));
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        match found.as_slice() {
            [(_, only)] => Ok(*only),
            [(d0, best), (d1, _), ..] if d0 * self.margin < *d1 && d1 - d0 > self.tol.linear => {
                Ok(*best)
            }
            _ => {
                let ids: Vec<SubShapeId> = found.iter().map(|(_, f)| f.id).collect();
                let what = words::in_words(&name, &|_| None);
                let message = words::ambiguous(what, &names_of(&self.names, &ids));
                log::warn!("{message}: {}", r.name);
                Err(message)
            }
        }
    }
}

/// The names of sub-shapes, in name order.
fn names_of(index: &NameIndex, ids: &[SubShapeId]) -> Vec<SubShapeName> {
    let mut names: Vec<SubShapeName> = ids
        .iter()
        .filter_map(|&id| match id {
            SubShapeId::Face(f) => index.name_of_face(f).map(|&n| SubShapeName::Face(n)),
            SubShapeId::Edge(e) => index.name_of_edge(e).map(|n| SubShapeName::Edge(n.clone())),
            SubShapeId::Vertex(v) => index
                .name_of_vertex(v)
                .map(|n| SubShapeName::Vertex(n.clone())),
        })
        .collect();
    names.sort();
    names
}

/// Finds a referenced sub-shape on `body`: the solid before the feature that
/// holds the reference (see [`Document::reference_source`]).
///
/// # Errors
/// The name is lost, or its candidates cannot be told apart.
pub fn resolve(body: &Body, r: &SubRef, margin: f64, tol: &Tol) -> Result<Found, Msg> {
    Resolver::new(body, margin, tol).find(r)
}
/// The sketch frame of a planar face; see the module documentation.
///
/// # Errors
/// The face is not planar.
pub fn face_frame(body: &Body, face: FaceId, tol: &Tol) -> Result<Frame, Msg> {
    let (n, p) = plane_of(body, face).ok_or_else(|| msg!("feat.support.not_planar_face"))?;
    let origin = n * n.dot(p);
    let mut x = DVec3::X - n * n.x;
    if x.length() < AXIS_PARALLEL {
        x = DVec3::Y - n * n.y;
    }
    Frame::from_origin_zx(origin, n, x.normalize(), tol).map_err(|e| kernel::frame(&e))
}

/// What a rebuild found about one reference of the document.
#[derive(Debug, Clone, PartialEq)]
pub struct Followed {
    /// The node holding the reference.
    pub node: NodeId,
    /// The parameter holding it.
    pub param: String,
    /// Its place in a list of references; 0 for a single one.
    pub item: usize,
    /// Set when it was re-attached.
    pub warning: Option<Msg>,
    /// The new hint, when the old one no longer lies there.
    pub hint: Option<[f64; 3]>,
}

/// The solid of a node's current result.
fn solid(doc: &Document, id: NodeId) -> Option<&std::sync::Arc<Body>> {
    match doc.output_as::<FeatureOutput>(id)? {
        FeatureOutput::Solid(body) => Some(body),
        _ => None,
    }
}

/// Resolves the references of every successfully rebuilt node again, for the
/// warnings and the hints. A single reference is looked up where
/// [`Document::reference_source`] says, a list of edges on the solid before
/// the feature that holds it.
pub fn follow_references(doc: &Document, margin: f64) -> Vec<Followed> {
    doc.sub_shape_nodes()
        .flat_map(|id| follow_node(doc, id, margin))
        .collect()
}

/// [`follow_references`] for one node; empty unless it was rebuilt.
pub fn follow_node(doc: &Document, id: NodeId, margin: f64) -> Vec<Followed> {
    let t = doc.tolerance();
    let tol = Tol {
        linear: t.linear,
        angular: t.angular,
    };
    let mut out = Vec::new();
    if let Some(node) = doc.node(id).filter(|n| n.state == NodeState::UpToDate) {
        for (param, p) in node.params.iter() {
            let (references, body) = match &p.value {
                Value::SubShape(r) => {
                    let source = doc.reference_source(node.id, r.node);
                    (std::slice::from_ref(r), source.and_then(|s| solid(doc, s)))
                }
                Value::SubShapes(list) | Value::ValuedSubShapes { list, .. } => (
                    list.items(),
                    doc.previous_feature(node.id).and_then(|id| solid(doc, id)),
                ),
                _ => continue,
            };
            let Some(body) = body else {
                continue;
            };
            let mut resolver = Resolver::new(body, margin, &tol);
            for (item, r) in references.iter().enumerate() {
                let Ok(found) = resolver.find(r) else {
                    continue;
                };
                let warning = found.moved.then(|| {
                    let called = |id| doc.node(id).map(|n| n.name.clone());
                    let what =
                        parse_name(&r.name).map_or_else(|e| e, |n| words::in_words(&n, &called));
                    let message = msg!("ref.reattached", what = what);
                    log::info!("{message}: {}", r.name);
                    let name = Arg::node(node.id.0, &node.name);
                    msg!("feat.at_node", node = name, cause = message)
                });
                // Single precision meshes: smaller shifts of curved sub-shapes
                // are noise.
                let shift = found.point.distance(DVec3::from_array(r.hint));
                let hint =
                    (shift > HINT_SHIFT_TOLERANCES * tol.linear).then(|| found.point.to_array());
                if warning.is_some() || hint.is_some() {
                    out.push(Followed {
                        node: node.id,
                        param: param.to_owned(),
                        item,
                        warning,
                        hint,
                    });
                }
            }
        }
    }
    out
}
/// A point on the sub-shape named exactly `name`: the one nearest the middle
/// of its mesh. This is the hint of a reference made without a picked point.
///
/// # Errors
/// The body has no sub-shape of this name.
pub fn pick_point(body: &Body, name: &SubShapeName, tol: &Tol) -> Result<[f64; 3], Msg> {
    let missing = || {
        let what = words::in_words(name, &|_| None);
        msg!("ref.does_not_exist", what = what)
    };
    let index = NameIndex::new(body, tol);
    let id = match index.resolve(name) {
        Resolution::Exact(id) => id,
        // Without a point nothing singles one piece out.
        Resolution::Moved(ids) if ids.len() > 1 => {
            let what = words::in_words(name, &|_| None);
            return Err(words::ambiguous(what, &names_of(&index, &ids)));
        }
        _ => return Err(missing()),
    };
    let mesh = tessellate(body, &TessOptions::default()).map_err(Msg::verbatim)?;
    let at = |v: [f32; 3]| DVec3::new(v[0].into(), v[1].into(), v[2].into());
    let mean = |points: &mut dyn Iterator<Item = DVec3>| {
        let (sum, n) = points.fold((DVec3::ZERO, 0.0), |(s, n), p| (s + p, n + 1.0));
        sum / f64::max(n, 1.0)
    };
    let middle = match id {
        SubShapeId::Vertex(_) => DVec3::ZERO,
        SubShapeId::Edge(e) => {
            let range = mesh.edge_ranges.iter().find(|(i, _)| *i == e);
            let range = range.map(|(_, r)| r.start as usize..r.end as usize);
            let line = range.and_then(|r| mesh.edge_lines.get(r));
            mean(&mut line.into_iter().flatten().map(|&v| at(v)))
        }
        SubShapeId::Face(f) => {
            let range = mesh.face_ranges.iter().find(|(i, _)| *i == f);
            let range = range.map(|(_, r)| r.start as usize..r.end as usize);
            let indices = range.and_then(|r| mesh.indices.get(r)).unwrap_or(&[]);
            // Area-weighted, so that the meshing does not move it.
            let mut sum = DVec3::ZERO;
            let mut total = 0.0;
            for t in indices.as_chunks::<3>().0 {
                let c = |i: u32| mesh.positions.get(i as usize).copied().map(at);
                if let (Some(a), Some(b), Some(c)) = (c(t[0]), c(t[1]), c(t[2])) {
                    let area = (b - a).cross(c - a).length();
                    sum += (a + b + c) * (area / 3.0);
                    total += area;
                }
            }
            sum / f64::max(total, f64::MIN_POSITIVE)
        }
    };
    closest(body, &mesh, id, middle)
        .map(|p| p.to_array())
        .ok_or_else(missing)
}
