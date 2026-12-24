//! "Up to" limits of Pad, Pocket and Hole. The profile is swept further than
//! anything ahead and then trimmed with boolean operations:
//!
//! * up to plane: the part of the sweep beyond the plane is cut off;
//! * a pad up to next or last: the empty stretches of the sweep that end on
//!   the solid are added (the first one, or all of them);
//! * a pocket or hole up to next: the first stretch of material in the sweep
//!   is removed; up to last is the whole sweep (through all).

use std::collections::BTreeMap;

use mf_diag::{msg, msg::Msg};
use mf_doc::{Inputs, Value};
use mf_math::{DVec3, Frame, Tol};
use mf_ops::{OpsError, intersect, primitives, subtract};
use mf_topo::{Body, BodyData, CoedgeId, EdgeId, FaceId, LoopId, ShellId, SubShapeId, VertexId};

use crate::combine::CombineMode;
use crate::kernel;
use crate::kinds::{Params, solid_of};
use crate::refs;
use crate::registry::FeatureOutput;

/// A through hole or extent ends this share of its reach beyond the material,
/// so that the tool clearly passes it; nothing of the overshoot remains.
const OVERSHOOT_SHARE: f64 = 0.01;
/// And at least this many linear tolerances beyond.
const OVERSHOOT_TOLERANCES: f64 = 100.0;
/// Floor of the sine below which a limiting plane counts as parallel to the
/// sweep: there the far end would lie a million offsets away.
const PARALLEL_SINE: f64 = 1e-6;

pub(crate) const DIMENSION: &str = "dimension";
const UP_TO_LAST: &str = "up_to_last";
const UP_TO_NEXT: &str = "up_to_next";
const UP_TO_PLANE: &str = "up_to_plane";
/// The limit types, the default first.
pub(crate) const NAMES: [&str; 4] = [DIMENSION, UP_TO_LAST, UP_TO_NEXT, UP_TO_PLANE];

/// Where a sweep ends.
pub(crate) enum Limit {
    Last,
    Next,
    /// A plane, moved `offset` further along the sweep.
    Plane {
        point: DVec3,
        normal: DVec3,
        offset: f64,
    },
}

/// One region of a profile being swept.
pub(crate) struct Sweep<'a> {
    /// A point of the sketch plane.
    pub origin: DVec3,
    /// Unit direction of the sweep.
    pub direction: DVec3,
    /// The solid from one distance along the direction to another.
    pub prism: &'a dyn Fn(f64, f64) -> Result<Body, Msg>,
}

impl Limit {
    pub(crate) fn of(p: &Params<'_>, inputs: &Inputs, tol: &Tol, name: &str) -> Result<Self, Msg> {
        let offset = p.number("offset")?;
        if name != UP_TO_PLANE && offset != 0.0 {
            return Err(msg!("feat.sweep.offset_only"));
        }
        match name {
            UP_TO_LAST => Ok(Self::Last),
            UP_TO_NEXT => Ok(Self::Next),
            _ => {
                let (point, normal) = plane_of(p, inputs, tol)?;
                Ok(Self::Plane {
                    point,
                    normal,
                    offset,
                })
            }
        }
    }
}

/// A point and normal of the limiting plane or face.
fn plane_of(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<(DVec3, DVec3), Msg> {
    let missing = || msg!("feat.limit.needs_plane");
    let frame = match p.value("limit_plane")? {
        Value::Ref(id) => match inputs.get_as::<FeatureOutput>(*id) {
            Some(FeatureOutput::Frame(frame)) => *frame,
            _ => return Err(msg!("feat.limit.not_plane", id = id.to_string())),
        },
        Value::SubShape(r) => {
            let Some(FeatureOutput::Solid(body)) = inputs.get_as::<FeatureOutput>(r.node) else {
                return Err(msg!("feat.limit.no_solid", id = r.node.to_string()));
            };
            let SubShapeId::Face(face) = refs::resolve(body, r, p.margin, tol)?.id else {
                return Err(missing());
            };
            refs::face_frame(body, face, tol)?
        }
        _ => return Err(missing()),
    };
    Ok((frame.origin, frame.z))
}

/// The least and greatest distance of a body's box from `origin` along
/// `direction`.
fn span_along(body: &Body, origin: DVec3, direction: DVec3) -> (f64, f64) {
    let b = body.bounding_box();
    (0..8).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), i| {
        let corner = DVec3::new(
            if i & 1 == 0 { b.min.x } else { b.max.x },
            if i & 2 == 0 { b.min.y } else { b.max.y },
            if i & 4 == 0 { b.min.z } else { b.max.z },
        );
        let d = (corner - origin).dot(direction);
        (lo.min(d), hi.max(d))
    })
}

/// How far a sweep must go to pass everything of `body`: a little further than
/// its box, so that no face of the two coincides there.
pub(crate) fn beyond(body: &Body, origin: DVec3, direction: DVec3, tol: &Tol) -> Result<f64, Msg> {
    let (_, hi) = span_along(body, origin, direction);
    if hi <= tol.linear {
        return Err(msg!("feat.limit.no_material"));
    }
    Ok(hi + (OVERSHOOT_SHARE * hi).max(OVERSHOOT_TOLERANCES * tol.linear))
}

/// The tool solid of one region swept up to `limit`; nothing if there is
/// nothing to add or remove there.
pub(crate) fn up_to(
    p: &Params<'_>,
    inputs: &Inputs,
    tol: &Tol,
    limit: &Limit,
    sweep: &Sweep<'_>,
    mode: CombineMode,
) -> Result<Vec<Body>, Msg> {
    if let Limit::Plane {
        point,
        normal,
        offset,
    } = *limit
    {
        return to_plane(p, tol, sweep, point, normal, offset).map(|b| vec![b]);
    }
    let previous =
        solid_of(inputs, inputs.previous())?.ok_or_else(|| msg!("feat.limit.no_previous"))?;
    let far = beyond(&previous, sweep.origin, sweep.direction, tol)?;
    let tool = (sweep.prism)(0.0, far)?;
    match (limit, mode) {
        (Limit::Next, CombineMode::Remove) => up_to_next_material(p, tol, &previous, tool, sweep),
        (_, CombineMode::Remove) => Ok(vec![tool]),
        _ => {
            let free = match subtract(&tool, &previous, tol, &p.boolean) {
                Ok(free) => free,
                Err(OpsError::EmptyResult { .. }) => {
                    return Err(msg!("feat.limit.no_room"));
                }
                Err(e) => return Err(kernel::ops(&e)),
            };
            let next = matches!(limit, Limit::Next);
            let mut kept = Vec::new();
            for lump in lumps(&free)? {
                let (near, end) = vertex_span(&lump, sweep);
                let starts = near <= tol.linear;
                let open = end >= far - tol.linear;
                if starts && open {
                    return Err(msg!("feat.limit.misses"));
                }
                if !open && (starts || !next) {
                    kept.push(lump);
                }
            }
            if kept.is_empty() {
                return Err(Msg::new(if next {
                    "feat.limit.no_next"
                } else {
                    "feat.limit.no_last"
                }));
            }
            Ok(kept)
        }
    }
}

/// The first stretch of material in the swept `tool`: what starts at the
/// sketch plane, or else what is nearest to it.
pub(crate) fn up_to_next_material(
    p: &Params<'_>,
    tol: &Tol,
    previous: &Body,
    tool: Body,
    sweep: &Sweep<'_>,
) -> Result<Vec<Body>, Msg> {
    let common = match intersect(&tool, previous, tol, &p.boolean) {
        Ok(common) => common,
        Err(OpsError::EmptyResult { .. }) => {
            return Err(msg!("feat.limit.no_material"));
        }
        Err(e) => return Err(kernel::ops(&e)),
    };
    let parts: Vec<(f64, Body)> = lumps(&common)?
        .into_iter()
        .map(|l| (vertex_span(&l, sweep).0, l))
        .collect();
    let nearest = parts.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let first = nearest.max(0.0) + tol.linear;
    Ok(parts
        .into_iter()
        .filter(|p| p.0 <= first)
        .map(|p| p.1)
        .collect())
}

/// The least and greatest distance of a body's vertices along the sweep.
fn vertex_span(body: &Body, sweep: &Sweep<'_>) -> (f64, f64) {
    body.vertex_ids().filter_map(|v| body.vertex(v)).fold(
        (f64::INFINITY, f64::NEG_INFINITY),
        |(lo, hi), v| {
            let d = (v.point - sweep.origin).dot(sweep.direction);
            (lo.min(d), hi.max(d))
        },
    )
}

fn to_plane(
    p: &Params<'_>,
    tol: &Tol,
    sweep: &Sweep<'_>,
    point: DVec3,
    normal: DVec3,
    offset: f64,
) -> Result<Body, Msg> {
    let along = normal.dot(sweep.direction);
    if along.abs() <= tol.angular.max(PARALLEL_SINE) {
        return Err(msg!("feat.limit.parallel"));
    }
    // The normal that points further along the sweep.
    let ahead = normal * along.signum();
    let point = point + sweep.direction * offset;
    // The distances to the plane from the corners of the profile's box.
    let flat = (sweep.prism)(0.0, 1.0)?;
    let b = flat.bounding_box();
    let (mut near, mut far) = (f64::INFINITY, f64::NEG_INFINITY);
    for i in 0..8 {
        let corner = DVec3::new(
            if i & 1 == 0 { b.min.x } else { b.max.x },
            if i & 2 == 0 { b.min.y } else { b.max.y },
            if i & 4 == 0 { b.min.z } else { b.max.z },
        );
        // Moved onto the sketch plane.
        let corner = corner - sweep.direction * (corner - sweep.origin).dot(sweep.direction);
        let t = (point - corner).dot(ahead) / sweep.direction.dot(ahead);
        (near, far) = (near.min(t), far.max(t));
    }
    if near <= tol.linear {
        return Err(msg!("feat.limit.behind"));
    }
    let long = (sweep.prism)(0.0, far + 1.0)?;
    let size = long.bounding_box().diagonal().length() + far + 1.0;
    let centre = long.bounding_box().center();
    let foot = centre - ahead * (centre - point).dot(ahead);
    let x = ahead.any_orthonormal_vector();
    let y = ahead.cross(x);
    let corner = foot - (x + y) * (2.0 * size);
    let frame = Frame::from_origin_zx(corner, ahead, x, tol).map_err(|e| kernel::frame(&e))?;
    let side = 4.0 * size;
    let rest = primitives::block(frame, side, side, 2.0 * size, tol)
        .map_err(|e| kernel::ops(&e))?
        .with_feature(p.node.id.0);
    subtract(&long, &rest, tol, &p.boolean).map_err(|e| kernel::ops(&e))
}

/// Several solids that do not overlap as one tool body.
pub(crate) fn together(mut bodies: Vec<Body>, tol: &Tol) -> Result<Body, Msg> {
    if bodies.len() == 1 {
        return bodies.pop().ok_or_else(|| msg!("feat.sweep.no_solid"));
    }
    Body::merge(&bodies, tol).map_err(|e| kernel::topo(&e))
}

/// The separate pieces of a solid, one body each.
fn lumps(body: &Body) -> Result<Vec<Body>, Msg> {
    let data = body.data();
    if data.shells.iter().any(|s| s.void) {
        return Err(msg!("feat.limit.cavity"));
    }
    if data.shells.len() == 1 {
        return Ok(vec![body.clone()]);
    }
    (0..data.shells.len()).map(|i| shell(data, i)).collect()
}

/// The new index of `old`, adding it to `order` when first met.
fn place(map: &mut BTreeMap<usize, usize>, order: &mut Vec<usize>, old: usize) -> usize {
    *map.entry(old).or_insert_with(|| {
        order.push(old);
        order.len() - 1
    })
}

/// One shell of `data` as a body of its own.
fn shell(data: &BodyData, index: usize) -> Result<Body, Msg> {
    let broken = || msg!("feat.limit.inconsistent");
    let source = data.shells.get(index).ok_or_else(broken)?;
    let mut out = BodyData {
        kind: data.kind,
        vertices: Vec::new(),
        edges: Vec::new(),
        coedges: Vec::new(),
        loops: Vec::new(),
        faces: Vec::new(),
        shells: vec![source.clone()],
    };
    // Loops and coedges of the shell, in face order.
    let (mut loops, mut coedges) = (Vec::new(), Vec::new());
    let (mut loop_map, mut coedge_map) = (BTreeMap::new(), BTreeMap::new());
    for &f in &source.faces {
        let face = data.faces.get(f.index()).ok_or_else(broken)?;
        for &l in &face.loops {
            place(&mut loop_map, &mut loops, l.index());
            let first = data.loops.get(l.index()).ok_or_else(broken)?.first_coedge;
            let mut c = first;
            loop {
                place(&mut coedge_map, &mut coedges, c.index());
                c = data.coedges.get(c.index()).ok_or_else(broken)?.next;
                if c == first {
                    break;
                }
            }
        }
    }
    let (mut edge_map, mut edges) = (BTreeMap::new(), Vec::new());
    let (mut vertex_map, mut vertices) = (BTreeMap::new(), Vec::new());
    let coedge = |old: CoedgeId| {
        coedge_map
            .get(&old.index())
            .map(|&i| CoedgeId::from_index(i))
            .ok_or_else(broken)
    };
    for &old in &coedges {
        let mut c = data.coedges[old].clone();
        c.edge = c
            .edge
            .map(|e| EdgeId::from_index(place(&mut edge_map, &mut edges, e.index())));
        c.vertex = c
            .vertex
            .map(|v| VertexId::from_index(place(&mut vertex_map, &mut vertices, v.index())));
        c.loop_ = LoopId::from_index(*loop_map.get(&c.loop_.index()).ok_or_else(broken)?);
        c.next = coedge(c.next)?;
        c.prev = coedge(c.prev)?;
        c.mate = c.mate.map(coedge).transpose()?;
        out.coedges.push(c);
    }
    for &old in &edges {
        let mut e = data.edges.get(old).ok_or_else(broken)?.clone();
        e.start = VertexId::from_index(place(&mut vertex_map, &mut vertices, e.start.index()));
        e.end = VertexId::from_index(place(&mut vertex_map, &mut vertices, e.end.index()));
        out.edges.push(e);
    }
    for &old in &vertices {
        out.vertices
            .push(*data.vertices.get(old).ok_or_else(broken)?);
    }
    let face_of: BTreeMap<usize, usize> = source
        .faces
        .iter()
        .enumerate()
        .map(|(new, f)| (f.index(), new))
        .collect();
    for &old in &loops {
        let mut l = data.loops[old];
        l.face = FaceId::from_index(*face_of.get(&l.face.index()).ok_or_else(broken)?);
        l.first_coedge = coedge(l.first_coedge)?;
        out.loops.push(l);
    }
    for &f in &source.faces {
        let mut face = data.faces[f.index()].clone();
        for l in &mut face.loops {
            *l = LoopId::from_index(*loop_map.get(&l.index()).ok_or_else(broken)?);
        }
        face.shell = ShellId::from_index(0);
        out.faces.push(face);
    }
    out.shells[0].faces = (0..source.faces.len()).map(FaceId::from_index).collect();
    Body::try_from(out).map_err(|e| kernel::topo(&e))
}
