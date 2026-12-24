//! Choosing the pieces of the result and sewing them into a body.

use std::collections::BTreeMap;

use mf_geom::Surface;
use mf_math::Interval;
use mf_topo::{Body, BodyBuilder, BodyKind, Carried, CoedgeSpec, Entity, FaceName, TopoError};

use super::arrange::Half;
use super::classify::{Class, Classified};
use super::input::Model;
use super::split::Graph;
use super::{Cx, Op};
use crate::error::OpsError;
use crate::mass::mass_properties;

/// One loop of a face being assembled.
#[derive(Clone, Copy)]
pub(crate) enum Slot {
    /// One of the face's traced loops.
    Loop(usize),
    /// An input loop that was left out of the model: its face and place.
    LeftOut(usize, u32),
}

/// A face of the result.
pub(crate) struct Kept {
    pub surface: Surface,
    pub reversed: bool,
    pub name: Option<FaceName>,
    /// Input face, for messages.
    pub face: usize,
    /// The input face in whose place it stands: faces joined into one stand
    /// where the first of them did.
    pub at: usize,
    pub loops: Vec<Vec<Half>>,
    /// Whether this was joined from two faces or more.
    pub joined: bool,
    /// Input loops left out of the model that are loops of this face: the
    /// input face and the place among its loops.
    pub left_out: Vec<(usize, u32)>,
    /// All the loops in their order, where some are left out; else empty.
    pub order: Vec<Slot>,
}

/// Turns the face over: loops and pcurves run the other way.
fn turned(loops: Vec<Vec<Half>>) -> Vec<Vec<Half>> {
    loops
        .into_iter()
        .map(|l| l.iter().rev().map(Half::twin).collect())
        .collect()
}

/// The pieces that bound the result of `op`.
pub(crate) fn select(op: Op, m: &Model, pieces: Vec<Classified>) -> Vec<Kept> {
    let mut out = Vec::new();
    for Classified { piece, class } in pieces {
        let face = &m.faces[piece.face];
        let first = face.body == 0;
        let keep = match (op, class) {
            (Op::Union, Class::Outside) => true,
            (Op::Union, Class::Same) => first,
            (Op::Subtract, Class::Outside) => first,
            (Op::Subtract, Class::Inside) => !first,
            (Op::Subtract, Class::Opposite) => first,
            (Op::Intersect, Class::Inside) => true,
            (Op::Intersect, Class::Same) => first,
            _ => false,
        };
        if !keep {
            continue;
        }
        let flip = op == Op::Subtract && !first;
        out.push(Kept {
            surface: face.surface.clone(),
            reversed: face.reversed != flip,
            name: face.name,
            face: piece.face,
            at: piece.face,
            joined: false,
            order: Vec::new(),
            left_out: piece.left_out.iter().map(|&r| (piece.face, r)).collect(),
            loops: if flip {
                turned(piece.loops)
            } else {
                piece.loops
            },
        });
    }
    out
}

pub(crate) fn build(
    cx: &Cx,
    m: &Model,
    g: &Graph,
    faces: &[Kept],
    bodies: [&Body; 2],
) -> Result<Body, OpsError> {
    // Every edge of a closed boundary is used once each way.
    let mut uses: BTreeMap<usize, Vec<(usize, bool)>> = BTreeMap::new();
    for (i, f) in faces.iter().enumerate() {
        for h in f.loops.iter().flatten() {
            if let Some(e) = h.edge {
                uses.entry(e).or_default().push((i, h.reversed));
            }
        }
    }
    for list in uses.values() {
        if !(list.len() == 2 && list[0].1 != list[1].1) {
            let names: Vec<String> = list
                .iter()
                .map(|&(i, _)| m.faces[faces[i].face].describe())
                .collect();
            return Err(cx.unsupported(format!(
                "the result would not be manifold: an edge has {} uses, on {}",
                list.len(),
                names.join(", ")
            )));
        }
    }
    // A vertex where lumps of the result only touch is one vertex of each:
    // Steinmetz differences and the like. Faces joined along edges are one
    // lump; a pinch within a lump keeps its one vertex and is refused.
    let lumps = if cx.opts.split_touching_lumps {
        lumps_of(faces.len(), &uses)
    } else {
        vec![0; faces.len()]
    };
    let mut b = BodyBuilder::new(BodyKind::Solid);
    let mut vertices = BTreeMap::new();
    // Pool vertices and graph edges in the order of their new ids.
    let mut vertices_in_order = Vec::new();
    let edges_in_order: Vec<usize> = uses.keys().copied().collect();
    // Faces at pool vertices that are shared by two or more lumps.
    let mut at_vertex: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut vertex = |b: &mut BodyBuilder, v: usize, face: usize| {
        let list = at_vertex.entry(v).or_default();
        list.push(face);
        *vertices.entry((v, lumps[face])).or_insert_with(|| {
            vertices_in_order.push(v);
            b.vertex(m.pool.points[v])
        })
    };
    let mut edges = BTreeMap::new();
    for (&e, list) in &uses {
        let ge = &g.edges[e];
        let (s, t) = (
            vertex(&mut b, ge.ends[0], list[0].0),
            vertex(&mut b, ge.ends[1], list[0].0),
        );
        edges.insert(e, b.edge(ge.curve.clone(), ge.range, s, t));
    }
    let mut carried = Vec::with_capacity(faces.len());
    for (i, f) in faces.iter().enumerate() {
        let face = b.face(f.surface.clone(), f.reversed, f.name);
        let from = &m.faces[f.face];
        carried.push(Carried {
            face,
            source: from.body,
            from: from.id,
        });
        for l in &f.loops {
            let coedges = l
                .iter()
                .map(|h| {
                    let range: Interval = h.range;
                    match h.edge {
                        Some(e) => CoedgeSpec::Edge {
                            edge: edges[&e],
                            reversed: h.reversed,
                            pcurve: h.pcurve.clone(),
                            range,
                        },
                        None => CoedgeSpec::Degenerate {
                            vertex: vertex(&mut b, h.ends[0], i),
                            pcurve: h.pcurve.clone(),
                            range,
                        },
                    }
                })
                .collect();
            b.add_loop(face, coedges);
        }
    }
    let built = if cx.opts.full_check {
        b.build(cx.tol)
    } else {
        // What is claimed to be an input face is compared with it, so a face
        // the operation changed is checked whatever is claimed.
        b.build_carrying(cx.tol, &bodies, &carried)
    };
    let built = built.map_err(|source| match source {
        TopoError::Invalid(defects) => {
            let at = defects.first().map(|d| d.entity);
            let involved = involved(m, faces, &vertices_in_order, &edges_in_order, at);
            cx.unsupported(format!(
                "the result would be invalid ({}), at {}",
                defects.first().map(ToString::to_string).unwrap_or_default(),
                involved.join(", ")
            ))
        }
        source => OpsError::Topology {
            operation: cx.op,
            source,
        },
    })?;
    // Lumps may touch at a point; a cavity touching the wall round it leaves
    // no material there.
    let ids: Vec<_> = built.face_ids().collect();
    let cavity = |i: usize| {
        let shell = built.face(ids[i]).map(|f| f.shell);
        shell.and_then(|s| built.shell(s)).is_some_and(|s| s.void)
    };
    let touching = at_vertex
        .values()
        .filter(|list| list.iter().any(|&i| lumps[i] != lumps[list[0]]));
    for list in touching {
        if let Some(&i) = list.iter().find(|&&i| cavity(i)) {
            return Err(cx.unsupported(format!(
                "the result would not be manifold: a cavity would touch the wall round it \
                 at a point, on {}",
                m.faces[faces[i].face].describe()
            )));
        }
    }
    Ok(built)
}

/// For each face, the first face of the set joined to it along edges.
fn lumps_of(faces: usize, uses: &BTreeMap<usize, Vec<(usize, bool)>>) -> Vec<usize> {
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut parent: Vec<usize> = (0..faces).collect();
    for list in uses.values() {
        for pair in list.windows(2) {
            let (a, b) = (root(&mut parent, pair[0].0), root(&mut parent, pair[1].0));
            parent[a.max(b)] = a.min(b);
        }
    }
    (0..faces).map(|i| root(&mut parent, i)).collect()
}

/// The input faces behind the entity of a defect.
fn involved(
    m: &Model,
    faces: &[Kept],
    vertices: &[usize],
    edges: &[usize],
    at: Option<Entity>,
) -> Vec<String> {
    let touches = |f: &Kept| {
        let mut halves = f.loops.iter().flatten();
        match at {
            Some(Entity::Vertex(v)) => vertices
                .get(v.index())
                .is_some_and(|v| halves.any(|h| h.ends.contains(v))),
            Some(Entity::Edge(e)) => edges
                .get(e.index())
                .is_some_and(|&e| halves.any(|h| h.edge == Some(e))),
            _ => false,
        }
    };
    // Loops and coedges were added face by face, in order.
    let loops = faces
        .iter()
        .enumerate()
        .flat_map(|(i, f)| f.loops.iter().map(move |l| (i, l.len())));
    let owner = match at {
        Some(Entity::Face(x)) => Some(x.index()),
        Some(Entity::Loop(x)) => loops.clone().nth(x.index()).map(|l| l.0),
        Some(Entity::Coedge(x)) => loops
            .flat_map(|(i, n)| std::iter::repeat_n(i, n))
            .nth(x.index()),
        _ => None,
    };
    faces
        .iter()
        .enumerate()
        .filter(|(i, f)| owner == Some(*i) || touches(f))
        .map(|(_, f)| m.faces[f.face].describe())
        .collect()
}

/// A last guard against lost or doubled material: the volume of the result
/// must lie within the bounds its operands set.
pub(crate) fn guard(op: Op, cx: &Cx, a: &Body, b: &Body, result: &Body) -> Result<(), OpsError> {
    let volume = |x: &Body| {
        // The sum of the faces' own integrals, which costs only what has not
        // been integrated before; anything doubtful is integrated anew.
        match x
            .summed_volume()
            .filter(|v| *v > 0.0 && !cx.opts.full_check)
        {
            Some(v) => Ok(v),
            None => mass_properties(x, 1e-6).map(|p| p.volume),
        }
    };
    let (va, vb, v) = (volume(a)?, volume(b)?, volume(result)?);
    let slack = 1e-5 * (va + vb);
    let (lo, hi) = match op {
        Op::Union => (va.max(vb), va + vb),
        Op::Subtract => ((va - vb).max(0.0), va),
        Op::Intersect => (0.0, va.min(vb)),
    };
    if v >= lo - slack && v <= hi + slack {
        Ok(())
    } else {
        Err(cx.unsupported(format!(
            "the result has volume {v}, outside [{lo}, {hi}] set by the operands"
        )))
    }
}
