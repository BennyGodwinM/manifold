//! The same operation done on the faces it can reach.
//!
//! A face of the first body whose box stays clear of the second body's box is
//! *carried*: it lies wholly outside the second body, so a union or difference
//! keeps it as it is and an intersection drops it. The stages of the whole
//! operation run on a model of the other faces, and the result is spliced into
//! the first body. An edge between a carried face and a modelled one is
//! *frozen*: nothing of the second body comes near it.
//!
//! The answer is, entity for entity and name for name, the one the whole
//! operation gives. Wherever that is not certain (something would cut or join
//! across a frozen edge, or anything fails) the whole operation is run
//! instead, so refusals and their messages are also its own.

mod maps;
mod sew;

use mf_geom::Surface;
use mf_math::Aabb3;
use mf_topo::Body;
use mf_topo::timing::scope;

pub(crate) use maps::Maps;
use maps::{order_loops, place_left_out};
use sew::{Parts, splice};

use super::arrange;
use super::assemble;
use super::input::{Model, Partial};
use super::merge::may_join;
use super::{BooleanOptions, Cx, Op, classify, contact, cuts, heal, merge, split};
use crate::error::OpsError;

const NONE: u32 = u32::MAX;

/// Tolerances by which boxes are widened when choosing the modelled faces:
/// more than any stage widens them by.
const REACH: f64 = 32.0;

/// Why the whole operation has to run.
pub(super) type Refused = &'static str;

/// What the local way needs of the first body to be sure of itself.
pub(super) fn applies(a: &Body, cx: &Cx) -> Result<(), Refused> {
    let opts: &BooleanOptions = cx.opts;
    if opts.full_check {
        return Err("full check asked for");
    }
    if opts.split_touching_lumps {
        return Err("touching lumps are split");
    }
    if !a.is_checked(cx.tol) {
        return Err("the first body has not been checked");
    }
    let _t = scope("bool 0 separated");
    if !a.is_separated(cx.tol) {
        return Err("parts of the first body come within tolerance of each other");
    }
    Ok(())
}

/// Which faces of `a` are modelled.
fn choose(cx: &Cx, a: &Body, b: &Body) -> Result<Partial, Refused> {
    let _t = scope("bool 0 choose");
    let margin = REACH * cx.tol.linear;
    let reach = b.bounding_box().inflate(margin);
    let d = a.data();
    let mut active = vec![false; d.faces.len()];
    let mut all = Aabb3::EMPTY;
    for f in a.face_ids() {
        let g = a.face_geometry(f).ok_or("a face without geometry")?;
        if g.failed {
            return Err("a face without a box");
        }
        let bounds = g.bounds();
        all = all.union(&bounds);
        active[f.index()] = bounds.inflate(margin).intersects(&reach);
    }
    let face_of = |c: usize| d.loops[d.coedges[c].loop_.index()].face.index();
    // Faces that the joining of faces could make one, wherever they are.
    if cx.opts.merge_faces || cx.opts.merge_instances {
        for (i, c) in d.coedges.iter().enumerate() {
            if let Some(m) = c.mate {
                let (x, y) = (face_of(i), face_of(m.index()));
                if x < y && may_join(cx, &d.faces[x], &d.faces[y]) {
                    active[x] = true;
                    active[y] = true;
                }
            }
        }
    }
    // Inner loops of modelled planes that nothing comes near, between faces
    // that are not modelled: they stay as they are too.
    let mut left_out = vec![false; d.loops.len()];
    for f in a.face_ids() {
        let face = &d.faces[f.index()];
        if !active[f.index()] || face.loops.len() < 2 || !matches!(face.surface, Surface::Plane(_))
        {
            continue;
        }
        let g = a.face_geometry(f).ok_or("a face without geometry")?;
        for (rank, &l) in face.loops.iter().enumerate().skip(1) {
            let clear = g
                .loop_edges
                .get(rank)
                .is_some_and(|b| !b.inflate(margin).intersects(&reach));
            let carried = |c: mf_topo::CoedgeId| {
                let m = d.coedges[c.index()].mate;
                m.is_some_and(|m| !active[face_of(m.index())])
            };
            if clear && a.coedges_of_loop(l).all(carried) {
                left_out[l.index()] = true;
            }
        }
    }
    let mut frozen = vec![false; d.edges.len()];
    let mut outer = vec![false; d.vertices.len()];
    let carried = |c: usize| !active[face_of(c)] || left_out[d.coedges[c].loop_.index()];
    for (i, c) in d.coedges.iter().enumerate() {
        if !carried(i) {
            continue;
        }
        if let Some(e) = c.edge {
            let edge = &d.edges[e.index()];
            outer[edge.start.index()] = true;
            outer[edge.end.index()] = true;
            if let Some(m) = c.mate
                && !carried(m.index())
            {
                frozen[e.index()] = true;
            }
        }
        if let Some(v) = c.vertex {
            outer[v.index()] = true;
        }
    }
    Ok(Partial {
        active,
        frozen,
        outer,
        left_out,
        bounds: all,
        reach,
    })
}

/// Runs the operation on the modelled faces; `Err` where only the whole
/// operation can say.
pub(super) fn run(op: Op, cx: &Cx, a: &Body, b: &Body) -> Result<Body, Refused> {
    let partial = choose(cx, a, b)?;
    let modelled = partial.active.iter().filter(|&&x| x).count() + b.face_ids().len();
    if modelled > cx.opts.max_faces {
        return Err("more faces within reach than the face limit");
    }
    let failed = |_: OpsError| "a stage failed";
    let t = scope("bool 1 model");
    let (mut model, maps) = Model::partial(cx, a, b, &partial).map_err(failed)?;
    drop(t);
    let t = scope("bool 2 cuts");
    let cuts = cuts::find(cx, &mut model).map_err(failed)?;
    drop(t);
    let t = scope("bool 3 split");
    let mut graph = split::split(cx, &mut model, cuts).map_err(failed)?;
    drop(t);
    let frozen = maps.frozen_edges(&graph, &partial)?;
    let t = scope("bool 4 arrange");
    let mut pieces = arrange::faces(cx, &model, &graph).map_err(failed)?;
    drop(t);
    place_left_out(a, &model, &mut pieces)?;
    // Rays need whole faces: a face with loops left out is taken from the body.
    let mut whole = maps.faces.clone();
    for f in model.faces.iter().filter(|f| !f.left_out.is_empty()) {
        whole[f.id.index()] = NONE;
    }
    let counts = contact::piece_counts(model.faces.len(), &pieces);
    let t = scope("bool 5 classify");
    let far = classify::Carriers {
        base: a,
        modelled: &whole,
        bounds: partial.bounds,
        frozen: &frozen,
        met: Default::default(),
    };
    let pieces = classify::classify(cx, &model, &graph, pieces, Some(&far)).map_err(failed)?;
    drop(t);
    let carries = partial.active.contains(&false);
    if let Some(body) =
        contact::whole(op, cx, &graph, &pieces, &model, [a, b], carries).map_err(failed)?
    {
        return Ok(body);
    }
    let mut kept = assemble::select(op, &model, pieces);
    order_loops(&model, &graph, &mut kept);
    let keeps = carries && op != Op::Intersect;
    if kept.is_empty() && !keeps {
        return Err("nothing is left");
    }
    let sheets: Vec<_> = kept.iter().map(|k| (k.face, k.loops.as_slice())).collect();
    let t = scope("bool 6 self touch");
    contact::self_touch(cx, &model, &graph, &sheets, &counts).map_err(failed)?;
    drop(t);
    let t = scope("bool 7 merge");
    if cx.opts.merge_faces || cx.opts.merge_instances {
        let (merged, mut freed) = merge::merge(cx, &model, &graph, kept).map_err(failed)?;
        kept = merged;
        freed.extend(heal::added(&model, &kept));
        // A vertex that carried faces share keeps their edges: it can only be
        // left alone, and only if it does not divide one edge in two.
        let mut outer = Vec::new();
        freed.retain(|&v| {
            let beyond = maps.base_vertex(v).filter(|x| partial.outer[x.index()]);
            outer.extend(beyond.map(|x| (v, x)));
            beyond.is_none()
        });
        // Loops left out of a face that was joined to another were freed too.
        for k in kept.iter().filter(|k| k.joined) {
            for &(f, rank) in &k.left_out {
                let id = model.faces[f].id;
                let l = a.face(id).and_then(|x| x.loops.get(rank as usize).copied());
                let l = l.ok_or("a missing loop")?;
                let ends = a.coedges_of_loop(l).filter_map(|c| a.coedge_vertices(c));
                outer.extend(ends.map(|(start, _)| (usize::MAX, start)));
            }
        }
        maps.may_leave(a, &graph, &partial, &kept, &outer, keeps)?;
        heal::heal(cx, &model, &mut graph, &mut kept, &freed);
    }
    drop(t);
    let t = scope("bool 8 build");
    let body = splice(
        cx,
        &Parts {
            a,
            b,
            model: &model,
            graph: &graph,
            maps: &maps,
            partial: &partial,
            keeps,
        },
        &kept,
    )?;
    drop(t);
    if cx.opts.check_volume {
        let _t = scope("bool 9 volume check");
        assemble::guard(op, cx, a, b, &body).map_err(failed)?;
    }
    Ok(body)
}
