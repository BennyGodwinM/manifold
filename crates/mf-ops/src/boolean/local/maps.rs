//! How the entities of the modelled part stand to those of the body, and what
//! becomes of the loops left out of the model.

use std::collections::BTreeMap;

use mf_geom::ParamCurve;
use mf_topo::{Body, VertexId};

use super::super::arrange::SubFace;
use super::super::assemble::{Kept, Slot};
use super::super::input::{Model, Partial};
use super::super::region::inside;
use super::super::split::Graph;
use super::{NONE, Refused};

/// How the model's entities stand to those of the first body.
pub(crate) struct Maps {
    /// Per face of the first body, its place in the model or `NONE`.
    pub faces: Vec<u32>,
    /// Per modelled edge of the first body, its id there.
    pub edges: Vec<u32>,
    /// Per pool vertex that the first body put there, its id there.
    pub vertices: Vec<u32>,
    /// Per edge of the first body, its place in the model or `NONE`.
    pub edge_at: Vec<u32>,
    /// Whether the second body has a vertex at one of the first's.
    pub shared_vertices: Vec<usize>,
}

impl Maps {
    pub(super) fn base_vertex(&self, v: usize) -> Option<VertexId> {
        self.vertices
            .get(v)
            .map(|&x| VertexId::from_index(x as usize))
    }

    /// The graph edges that are frozen, having checked that nothing cuts,
    /// joins or lies along one.
    pub(super) fn frozen_edges(&self, g: &Graph, partial: &Partial) -> Result<Vec<bool>, Refused> {
        let mut out = vec![false; g.edges.len()];
        let mut users = vec![0u8; g.edges.len()];
        for pieces in &g.pieces {
            for p in pieces {
                users[p.edge] = users[p.edge].saturating_add(1);
            }
        }
        for (k, &i) in self.edges.iter().enumerate() {
            if !partial.frozen[i as usize] {
                continue;
            }
            let [p] = g.pieces[k][..] else {
                return Err("a frozen edge is cut");
            };
            if p.flipped || users[p.edge] != 1 {
                return Err("a frozen edge is shared");
            }
            out[p.edge] = true;
        }
        let imprinted = g.imprints.iter().flatten().any(|i| out[i.edge]);
        let touched = g
            .edges
            .iter()
            .enumerate()
            .any(|(i, e)| out[i] && e.ends.iter().any(|v| self.shared_vertices.contains(v)));
        if imprinted || touched {
            return Err("the second body reaches a frozen edge");
        }
        Ok(out)
    }

    /// Whether the freed vertices that carried faces share may be left as they
    /// are: each must still have more or less than two edges, or the whole
    /// operation might join them.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn may_leave(
        &self,
        a: &Body,
        g: &Graph,
        partial: &Partial,
        kept: &[Kept],
        outer: &[(usize, VertexId)],
        keeps: bool,
    ) -> Result<(), Refused> {
        if outer.is_empty() {
            return Ok(());
        }
        let d = a.data();
        for &(v, base) in outer {
            // Edges of carried faces that are not modelled.
            let beyond = d
                .edges
                .iter()
                .enumerate()
                .filter(|(i, e)| {
                    keeps && self.edge_at[*i] == NONE && (e.start == base || e.end == base)
                })
                .count();
            let mut here: Vec<usize> = kept
                .iter()
                .flat_map(|k| k.loops.iter().flatten())
                .filter(|h| h.ends.contains(&v))
                .filter_map(|h| h.edge)
                .collect();
            if keeps {
                let frozen = self.edges.iter().enumerate().filter(|&(_, &i)| {
                    let e = &d.edges[i as usize];
                    partial.frozen[i as usize] && (e.start == base || e.end == base)
                });
                here.extend(frozen.map(|(k, _)| g.pieces[k][0].edge));
            }
            here.sort_unstable();
            here.dedup();
            // A vertex no modelled face has keeps the two edges it had, and
            // they can be joined only between the same two loops.
            if v == usize::MAX {
                if beyond == 2 && one_edge_divided(a, base) {
                    return Err("a carried vertex divides an edge in two");
                }
            } else if here.len() + beyond == 2 {
                return Err("a carried vertex divides an edge in two");
            }
        }
        Ok(())
    }
}

/// Whether the two edges at a vertex are used by the same two loops.
fn one_edge_divided(a: &Body, v: VertexId) -> bool {
    let d = a.data();
    let mut loops: Vec<(usize, usize)> = d
        .coedges
        .iter()
        .filter_map(|c| {
            let e = &d.edges[c.edge?.index()];
            (e.start == v || e.end == v).then_some((c.edge?.index(), c.loop_.index()))
        })
        .collect();
    loops.sort_unstable();
    matches!(loops[..], [p, q, r, s]
        if p.0 == q.0 && r.0 == s.0 && p.1 == r.1 && q.1 == s.1 && p.1 != q.1)
}

/// Gives each loop left out of the model to the piece of its face it lies in.
pub(super) fn place_left_out(a: &Body, m: &Model, pieces: &mut [SubFace]) -> Result<(), Refused> {
    for (f, face) in m.faces.iter().enumerate() {
        if face.left_out.is_empty() {
            continue;
        }
        let of_face: Vec<usize> = (0..pieces.len()).filter(|&i| pieces[i].face == f).collect();
        for &rank in &face.left_out {
            let owner = if let [only] = of_face[..] {
                only
            } else {
                // A point of the loop, on the turn of the face's window.
                let l = a.face(face.id).and_then(|x| x.loops.get(rank as usize));
                let shift = face.geometry.shifts.get(rank as usize);
                let c = l.and_then(|&l| a.loop_(l)).map(|l| l.first_coedge);
                let at = c
                    .and_then(|c| a.coedge(c))
                    .zip(shift.and_then(|s| s.first()))
                    .map(|(c, &s)| c.pcurve.eval(c.pcurve_range.mid()) + s)
                    .ok_or("a missing loop")?;
                let mut holding = of_face.iter().copied().filter(|&i| {
                    let loops = pieces[i]
                        .loops
                        .iter()
                        .map(|l| l.iter().map(|h| (&h.pcurve, h.range, h.shift)));
                    inside(loops, at)
                });
                match (holding.next(), holding.next()) {
                    (Some(one), None) => one,
                    _ => return Err("a loop left out cannot be placed"),
                }
            };
            pieces[owner].left_out.push(rank);
        }
    }
    Ok(())
}

/// The order of the loops of a face not joined to another, as tracing all of
/// them would give it: the outer one, then by the place of the first input
/// loop each came from.
pub(super) fn order_loops(m: &Model, g: &Graph, kept: &mut [Kept]) {
    for f in kept.iter_mut().filter(|f| !f.left_out.is_empty()) {
        // Where each graph edge was on the input face.
        let face = &m.faces[f.at];
        let mut places = BTreeMap::new();
        let mut at = 0u32;
        for l in &face.loops {
            while face.left_out.contains(&at) {
                at += 1;
            }
            for e in l.iter().filter_map(|u| u.edge) {
                for piece in &g.pieces[e] {
                    places.entry(piece.edge).or_insert(at);
                }
            }
            at += 1;
        }
        let mut rest = f.left_out.clone();
        rest.sort_unstable_by_key(|x| x.1);
        let mut rest = rest.into_iter().peekable();
        let mut order = vec![Slot::Loop(0)];
        for (i, l) in f.loops.iter().enumerate().skip(1) {
            let place = l
                .iter()
                .filter_map(|h| places.get(&h.edge?).copied())
                .min()
                // Made of intersection curves alone: after all of those.
                .unwrap_or(u32::MAX);
            while let Some((face, rank)) = rest.next_if(|x| x.1 < place) {
                order.push(Slot::LeftOut(face, rank));
            }
            order.push(Slot::Loop(i));
        }
        order.extend(rest.map(|(face, rank)| Slot::LeftOut(face, rank)));
        f.order = order;
    }
}
