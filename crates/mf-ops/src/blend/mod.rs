//! Edge blends on solids: constant-radius fillets ([`fillet_edges`]) and
//! chamfers ([`chamfer_edges`]).
//!
//! Every supported edge is a straight line or a circle whose two faces have the
//! same cross section all along it, so the blend is a 2-D problem of lines and
//! circles swept straight (cylinder or plane) or round the axis (torus, cone or
//! cylinder). Supported face pairs are planes and parallel cylinders along a
//! straight edge, and planes, cylinders, cones, spheres and tori sharing the
//! axis of a circular edge. Other pairs are refused by name.
//!
//! An end of a blend either runs into a third face, which trims it, joins the
//! next edge of a tangent chain, mitres with one other blend, or meets two
//! others in a corner patch (a sphere, or a flat triangle for chamfers).
//!
//! Blend faces are named with [`BlendOptions::feature`], the role
//! [`Role::FILLET`] or [`Role::CHAMFER`], and an element derived from the name
//! of the edge (or corner vertex) they replace.
//!
//! An operation returns a body that passes [`Body::check`] or an error.

mod build;
mod corner;
mod ends;
mod faces;
mod guard;
mod junction;
mod meet;
mod pcurve;
mod plan;
mod section;
mod strip;
mod sweep;

use std::collections::{BTreeMap, BTreeSet};

use mf_geom::SolveOptions;
use mf_math::Tol;
use mf_topo::{Body, BodyKind, EdgeId, FaceId, FaceName, NameIndex, Role, VertexId};

use crate::error::OpsError;

/// Limits and switches of a fillet or chamfer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlendOptions {
    /// Feature id written into the names of the new faces.
    pub feature: u64,
    /// Extend the selection along tangent edges. On by default.
    pub propagate: bool,
    /// Most edges one call may blend, propagation included.
    pub max_edges: usize,
    /// Effort of the intersection searches.
    pub solve: SolveOptions,
}

impl Default for BlendOptions {
    fn default() -> Self {
        Self {
            feature: 0,
            propagate: true,
            max_edges: 2_000,
            solve: SolveOptions::default(),
        }
    }
}

/// The size of a chamfer. Where the two setbacks differ, the "first face" is
/// the one of the two whose name sorts first (then the lower face id), carried
/// along a tangent chain through the face its edges share. Setbacks on a curved
/// profile are measured along it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChamferSpec {
    /// The same setback on both faces.
    Distance(f64),
    /// Setback on the first face, then on the second.
    TwoDistances(f64, f64),
    /// Setback on the first face and the angle (radians) between it and the
    /// chamfer face.
    DistanceAngle(f64, f64),
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Shape {
    Fillet(f64),
    Chamfer(ChamferSpec),
}

/// The context every stage works in.
pub(crate) struct Cx<'a> {
    pub op: &'static str,
    pub tol: &'a Tol,
    pub opts: &'a BlendOptions,
    /// Angle below which edges or faces count as tangent.
    pub angle: f64,
    /// Longer than anything on the body.
    pub reach: f64,
}

impl Cx<'_> {
    pub fn invalid(&self, reason: String) -> OpsError {
        OpsError::InvalidInput {
            operation: self.op,
            reason,
        }
    }

    pub fn unsupported(&self, reason: String) -> OpsError {
        OpsError::Unsupported {
            operation: self.op,
            reason,
        }
    }

    pub fn no_edge(&self, edge: EdgeId) -> OpsError {
        self.invalid(format!("edge {edge} is not an edge of the body"))
    }

    /// A face for a message.
    pub fn describe(&self, body: &Body, id: FaceId) -> String {
        let Some(face) = body.face(id) else {
            return format!("face {id}");
        };
        let kind = match face.surface {
            mf_geom::Surface::Plane(_) => "plane",
            mf_geom::Surface::Cylinder(_) => "cylinder",
            mf_geom::Surface::Cone(_) => "cone",
            mf_geom::Surface::Sphere(_) => "sphere",
            mf_geom::Surface::Torus(_) => "torus",
            mf_geom::Surface::Nurbs(_) => "freeform",
        };
        match face.name {
            Some(n) => format!(
                "{kind} face {id} (feature {}, {:?} {})",
                n.origin.feature, n.origin.role, n.origin.element
            ),
            None => format!("{kind} face {id}"),
        }
    }
}

/// Angle used to recognise tangency between computed curves and faces.
fn tangency(tol: &Tol) -> f64 {
    tol.angular.max(tol.linear)
}

/// The edges continuing `edge` tangentially through its end vertices, itself
/// included, in id order. Only creased edges are followed. An unknown edge
/// gives an empty list.
pub fn tangent_chain(body: &Body, edge: EdgeId, tol: &Tol) -> Vec<EdgeId> {
    if body.edge(edge).is_none() {
        return Vec::new();
    }
    let angle = tangency(tol);
    let mut found = BTreeSet::from([edge]);
    let mut queue = vec![edge];
    while let Some(id) = queue.pop() {
        let Some(e) = body.edge(id) else { continue };
        for v in [e.start, e.end] {
            let Some(a) = ends::leaving(body, id, v) else {
                continue;
            };
            let next: Vec<EdgeId> = body
                .edges_at_vertex(v)
                .into_iter()
                .filter(|&g| g != id && !strip::smooth(body, g, angle))
                .filter(|&g| {
                    ends::leaving(body, g, v)
                        .is_some_and(|b| a.cross(b).length() <= angle && a.dot(b) < 0.0)
                })
                .collect();
            // A fork has no single continuation.
            if let [g] = next[..]
                && found.insert(g)
            {
                queue.push(g);
            }
        }
    }
    found.into_iter().collect()
}

/// Rounds `edges` of a solid with a rolling ball of `radius`.
pub fn fillet_edges(
    body: &Body,
    edges: &[EdgeId],
    radius: f64,
    tol: &Tol,
    opts: &BlendOptions,
) -> Result<Body, OpsError> {
    run("fillet", body, edges, Shape::Fillet(radius), tol, opts)
}

/// Cuts the corner off `edges` of a solid with flat or conical faces.
pub fn chamfer_edges(
    body: &Body,
    edges: &[EdgeId],
    spec: ChamferSpec,
    tol: &Tol,
    opts: &BlendOptions,
) -> Result<Body, OpsError> {
    run("chamfer", body, edges, Shape::Chamfer(spec), tol, opts)
}

fn validate(cx: &Cx, shape: Shape) -> Result<(), OpsError> {
    let length = |name: &str, x: f64| {
        if x.is_finite() && x > cx.tol.linear {
            Ok(())
        } else {
            Err(cx.invalid(format!("{name} must be positive, got {x}")))
        }
    };
    match shape {
        Shape::Fillet(r) => length("the radius", r),
        Shape::Chamfer(ChamferSpec::Distance(d)) => length("the distance", d),
        Shape::Chamfer(ChamferSpec::TwoDistances(a, b)) => {
            length("the first distance", a)?;
            length("the second distance", b)
        }
        Shape::Chamfer(ChamferSpec::DistanceAngle(d, a)) => {
            length("the distance", d)?;
            if a > cx.tol.angular && a < std::f64::consts::PI - cx.tol.angular {
                Ok(())
            } else {
                Err(cx.invalid(format!(
                    "the angle must lie between 0 and a half turn, got {a}"
                )))
            }
        }
    }
}

fn run(
    op: &'static str,
    body: &Body,
    edges: &[EdgeId],
    shape: Shape,
    tol: &Tol,
    opts: &BlendOptions,
) -> Result<Body, OpsError> {
    let diagonal = body.bounding_box().diagonal().length();
    let cx = Cx {
        op,
        tol,
        opts,
        angle: tangency(tol),
        reach: 4.0 * diagonal + 1.0,
    };
    if !(tol.linear > 0.0 && tol.angular > 0.0) {
        return Err(cx.invalid("tolerances must be positive".into()));
    }
    validate(&cx, shape)?;
    if body.kind() != BodyKind::Solid {
        return Err(cx.invalid("the body must be a solid".into()));
    }
    if edges.is_empty() {
        return Err(cx.invalid("no edge was given".into()));
    }
    let mut chosen = BTreeSet::new();
    for &e in edges {
        if body.edge(e).is_none() {
            return Err(cx.no_edge(e));
        }
        if opts.propagate {
            chosen.extend(tangent_chain(body, e, tol));
        } else {
            chosen.insert(e);
        }
    }
    if chosen.len() > opts.max_edges {
        return Err(cx.invalid(format!("more than {} edges", opts.max_edges)));
    }
    let drafts = chosen
        .into_iter()
        .map(|e| strip::draft(&cx, body, e))
        .collect::<Result<Vec<_>, _>>()?;
    let first = first_sides(body, &drafts);
    let strips = drafts
        .into_iter()
        .zip(first)
        .map(|(d, f)| strip::finish(&cx, body, d, shape, f))
        .collect::<Result<Vec<_>, _>>()?;
    let plan = ends::plan(&cx, body, &strips)?;

    let names = NameIndex::new(body, tol);
    let role = match shape {
        Shape::Fillet(_) => Role::FILLET,
        Shape::Chamfer(_) => Role::CHAMFER,
    };
    let blend_names: Vec<FaceName> = strips
        .iter()
        .map(|s| {
            FaceName::new(
                opts.feature,
                role,
                edge_element(&names, s.edge, s.faces, body),
            )
        })
        .collect();
    let corner_names: Vec<FaceName> = plan
        .corners
        .iter()
        .map(|c| FaceName::new(opts.feature, role, vertex_element(&names, c.vertex)))
        .collect();

    let built = build::build(&cx, body, &strips, &plan, &blend_names, &corner_names);
    // A collision explains a failure better than the checker does.
    guard::check(&cx, body, &strips)?;
    built
}

/// Which side of each draft takes the first chamfer distance.
fn first_sides(body: &Body, drafts: &[strip::Draft]) -> Vec<usize> {
    let key = |f: FaceId| (body.face(f).and_then(|f| f.name), f);
    let mut first: Vec<Option<usize>> = vec![None; drafts.len()];
    let mut at: BTreeMap<VertexId, Vec<usize>> = BTreeMap::new();
    for (i, d) in drafts.iter().enumerate() {
        if let Some(e) = body.edge(d.edge) {
            at.entry(e.start).or_default().push(i);
            at.entry(e.end).or_default().push(i);
        }
    }
    for seed in 0..drafts.len() {
        if first[seed].is_some() {
            continue;
        }
        let f = drafts[seed].faces;
        first[seed] = Some(usize::from(key(f[1]) < key(f[0])));
        let mut queue = vec![seed];
        while let Some(i) = queue.pop() {
            let lead = drafts[i].faces[first[i].unwrap_or(0)];
            let Some(e) = body.edge(drafts[i].edge) else {
                continue;
            };
            for v in [e.start, e.end] {
                for &j in at.get(&v).into_iter().flatten() {
                    if first[j].is_some() {
                        continue;
                    }
                    let other = drafts[j].faces;
                    let side = if let Some(k) = other.iter().position(|&x| x == lead) {
                        k
                    } else {
                        // They share the second face, so lead with the other one.
                        let second = drafts[i].faces[1 - first[i].unwrap_or(0)];
                        match other.iter().position(|&x| x == second) {
                            Some(k) => 1 - k,
                            None => continue,
                        }
                    };
                    first[j] = Some(side);
                    queue.push(j);
                }
            }
        }
    }
    first.into_iter().map(|f| f.unwrap_or(0)).collect()
}

/// FNV-1a, which does not change between builds.
fn hash(words: impl IntoIterator<Item = u64>) -> u64 {
    words
        .into_iter()
        .flat_map(u64::to_le_bytes)
        .fold(0xcbf2_9ce4_8422_2325, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
}

fn words(n: &FaceName) -> [u64; 4] {
    let role = match n.origin.role {
        Role::Primitive => 0,
        Role::StartCap => 1,
        Role::EndCap => 2,
        Role::Side => 3,
        Role::Blend => 4,
        Role::Other(k) => 0x1_0000 + u64::from(k),
    };
    [n.origin.feature, role, n.origin.element, u64::from(n.piece)]
}

fn edge_element(names: &NameIndex, edge: EdgeId, faces: [FaceId; 2], body: &Body) -> u64 {
    match names.name_of_edge(edge) {
        Some(n) => hash(n.faces.iter().flat_map(words).chain([u64::from(n.piece)])),
        // Unnamed input: the ids are all there is.
        None => hash(
            faces
                .map(|f| u64::from(f.0))
                .into_iter()
                .chain([u64::from(edge.0), body.edge_ids().len() as u64]),
        ),
    }
}

fn vertex_element(names: &NameIndex, v: VertexId) -> u64 {
    match names.name_of_vertex(v) {
        Some(n) => hash(
            n.faces
                .iter()
                .flat_map(words)
                .chain([u64::from(n.piece), 1]),
        ),
        None => hash([u64::from(v.0), 1]),
    }
}
