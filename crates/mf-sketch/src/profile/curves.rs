//! Entities to curves, and curves to closed chains.

use mf_math::{DVec2, Tol};

use super::{Diagnostic, ProfileEdge};
use crate::entity::{EntityId, Geometry};
use crate::error::SketchError;
use crate::shape::{self, Built};
use crate::sketch::Sketch;

/// A curve with its ends, or a loop on its own.
pub(super) struct Piece {
    pub edge: ProfileEdge,
    pub ends: Option<[DVec2; 2]>,
}

pub(super) fn pieces(
    s: &Sketch,
    tol: &Tol,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<Vec<Piece>, SketchError> {
    let mut out = Vec::new();
    for (id, e) in s.entities() {
        if e.construction || matches!(e.geometry, Geometry::Point { .. }) {
            continue;
        }
        match shape::build(s, &e.geometry, tol)? {
            Built::Curve(c) => out.push(Piece {
                edge: ProfileEdge {
                    curve: c.curve,
                    range: c.range,
                    reversed: false,
                    source: id,
                },
                ends: c.ends,
            }),
            Built::Zero => diagnostics.push(Diagnostic::ZeroLength { entity: id }),
            Built::Invalid => diagnostics.push(Diagnostic::Invalid { entity: id }),
        }
    }
    Ok(out)
}

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// Node of every end point: ends within tolerance share one.
fn nodes(ends: &[DVec2], tol: &Tol) -> Vec<usize> {
    let mut order: Vec<usize> = (0..ends.len()).collect();
    order.sort_by(|&a, &b| ends[a].x.total_cmp(&ends[b].x).then(a.cmp(&b)));
    let mut parent: Vec<usize> = (0..ends.len()).collect();
    for (k, &i) in order.iter().enumerate() {
        for &j in &order[k + 1..] {
            if ends[j].x - ends[i].x > tol.linear {
                break;
            }
            if ends[i].distance(ends[j]) <= tol.linear {
                let (a, b) = (root(&mut parent, i), root(&mut parent, j));
                parent[a.max(b)] = a.min(b);
            }
        }
    }
    (0..ends.len()).map(|i| root(&mut parent, i)).collect()
}

/// Joins pieces end to end. Only components where every node joins exactly two
/// ends become loops.
pub(super) fn chain(
    pieces: Vec<Piece>,
    tol: &Tol,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<Vec<ProfileEdge>> {
    let mut loops = Vec::new();
    let mut open: Vec<(ProfileEdge, [DVec2; 2])> = Vec::new();
    for p in pieces {
        match p.ends {
            Some(ends) => open.push((p.edge, ends)),
            None => loops.push(vec![p.edge]),
        }
    }
    let ends: Vec<DVec2> = open.iter().flat_map(|p| p.1).collect();
    let node = nodes(&ends, tol);
    // End indices at each node; end `2k + e` is end `e` of piece `k`.
    let mut at: Vec<Vec<usize>> = vec![Vec::new(); ends.len()];
    for (i, &n) in node.iter().enumerate() {
        at[n].push(i);
    }
    for list in at.iter().filter(|l| l.len() > 2) {
        let mut entities: Vec<EntityId> = list.iter().map(|&i| open[i / 2].0.source).collect();
        entities.sort_unstable();
        entities.dedup();
        diagnostics.push(Diagnostic::Branch {
            at: ends[list[0]],
            entities,
        });
    }
    let mut seen = vec![false; open.len()];
    for first in 0..open.len() {
        if seen[first] {
            continue;
        }
        // Gather the connected component.
        let mut members = vec![first];
        seen[first] = true;
        let (mut loose, mut branched) = (false, false);
        let mut next = 0;
        while next < members.len() {
            let k = members[next];
            next += 1;
            for e in [2 * k, 2 * k + 1] {
                let list = &at[node[e]];
                loose |= list.len() == 1;
                branched |= list.len() > 2;
                for &i in list {
                    if !seen[i / 2] {
                        seen[i / 2] = true;
                        members.push(i / 2);
                    }
                }
            }
        }
        if loose {
            let mut entities: Vec<EntityId> = members.iter().map(|&k| open[k].0.source).collect();
            entities.sort_unstable();
            diagnostics.push(Diagnostic::OpenChain { entities });
        }
        if loose || branched {
            continue;
        }
        let mut edges = Vec::with_capacity(members.len());
        let mut entry = 2 * first;
        for _ in 0..members.len() {
            let mut edge = open[entry / 2].0.clone();
            edge.reversed = entry % 2 == 1;
            edges.push(edge);
            let exit = entry ^ 1;
            let Some(&other) = at[node[exit]].iter().find(|&&i| i != exit) else {
                break;
            };
            entry = other;
        }
        loops.push(edges);
    }
    loops
}
