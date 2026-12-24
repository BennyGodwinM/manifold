//! Joining the two halves of an edge that joining faces left divided: two
//! edges on one line, circle or ellipse, between the same two faces, at a
//! vertex nothing else uses.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;

use mf_geom::{Curve3, ParamCurve};
use mf_math::{DVec2, DVec3, Interval};

use super::Cx;
use super::arrange::Half;
use super::assemble::Kept;
use super::input::Model;
use super::merge::turns;
use super::pcurve::{in_window, pcurve, reversed};
use super::split::{Graph, GraphEdge};

use crate::limits::ROUNDING;

/// The edge `a` carried on through vertex `v` over the edge `b`, if `b` is its
/// continuation on the same curve.
fn carried_on(cx: &Cx, m: &Model, a: &GraphEdge, b: &GraphEdge, v: usize) -> Option<GraphEdge> {
    if matches!(a.curve, Curve3::Nurbs(_)) || a.ends[0] == a.ends[1] || b.ends[0] == b.ends[1] {
        return None;
    }
    let forward = a.ends[1] == v;
    let far = if b.ends[0] == v { b.ends[1] } else { b.ends[0] };
    let period = a.curve.period();
    // The parameter of a point, on the turn that follows (or precedes) `a`.
    let along = |p: DVec3| -> Option<f64> {
        let found = a.curve.closest_point(p, cx.tol);
        if a.curve.eval(found.t).distance(p) > cx.tol.linear {
            return None;
        }
        Some(match period {
            None => found.t,
            Some(t) if forward => a.range.hi + (found.t - a.range.hi).rem_euclid(t),
            Some(t) => a.range.lo - (a.range.lo - found.t).rem_euclid(t),
        })
    };
    let closes = far == a.ends[usize::from(!forward)];
    let end = match period {
        Some(t) if closes && forward => a.range.lo + t,
        Some(t) if closes => a.range.hi - t,
        _ => along(m.pool.points[far])?,
    };
    let range = if forward {
        Interval {
            lo: a.range.lo,
            hi: end,
        }
    } else {
        Interval {
            lo: end,
            hi: a.range.hi,
        }
    };
    let beyond = |t: f64| {
        if forward {
            t > a.range.hi && t < range.hi
        } else {
            t < a.range.lo && t > range.lo
        }
    };
    let on = [0.25, 0.5, 0.75]
        .iter()
        .all(|&f| along(b.curve.eval(b.range.lerp(f))).is_some_and(beyond));
    if !on || period.is_some_and(|_| range.hi - range.lo > TAU + ROUNDING) {
        return None;
    }
    let ends = if forward {
        [a.ends[0], far]
    } else {
        [far, a.ends[1]]
    };
    Some(GraphEdge {
        curve: a.curve.clone(),
        range,
        ends,
    })
}

/// Two edges to become one: `pair`, meeting at `v`, as the graph edge `index`.
struct Joint {
    pair: [usize; 2],
    v: usize,
    edge: GraphEdge,
    index: usize,
}

/// A loop with the two halves through `v` replaced by one.
struct Change {
    at: (usize, usize),
    first: usize,
    half: Half,
}

/// The replacement in the loop `at` of the faces, if it uses the edges there.
fn change(cx: &Cx, m: &Model, faces: &[Kept], at: (usize, usize), joint: &Joint) -> Option<Change> {
    let Joint { pair, v, index, .. } = *joint;
    let joined = &joint.edge;
    let face = &faces[at.0];
    let l = &face.loops[at.1];
    let n = l.len();
    let used = |h: &Half| h.edge.is_some_and(|e| pair.contains(&e));
    let first = (0..n).find(|&k| {
        let (x, y) = (&l[k], &l[(k + 1) % n]);
        used(x) && used(y) && x.edge != y.edge && x.ends[1] == v && y.ends[0] == v
    })?;
    let (x, y) = (&l[first], &l[(first + 1) % n]);
    let back = if x.edge == Some(pair[0]) {
        x.reversed
    } else {
        y.reversed
    };
    let window = m.faces[face.face].window;
    let found = pcurve(&face.surface, &joined.curve, joined.range, cx.tol)
        .and_then(|p| in_window(&face.surface, window, p, cx.tol))?;
    let (curve, range) = if back { reversed(&found) } else { found };
    let mut half = Half {
        edge: Some(index),
        reversed: back,
        pcurve: curve,
        range,
        shift: DVec2::ZERO,
        ends: [x.ends[0], y.ends[1]],
    };
    half.shift = turns(&face.surface, half.point(0.0), x.point(0.0));
    Some(Change { at, first, half })
}

/// Joins the edges through the vertex `v`, if it divides one edge in two.
fn at_vertex(
    cx: &Cx,
    m: &Model,
    g: &mut Graph,
    faces: &mut [Kept],
    v: usize,
    around: &BTreeSet<(usize, usize)>,
) -> bool {
    let mut uses: Vec<(usize, usize, usize)> = Vec::new();
    for &(f, l) in around {
        for h in faces[f].loops[l].iter().filter(|h| h.ends.contains(&v)) {
            let Some(e) = h.edge else {
                return false;
            };
            uses.push((e, f, l));
        }
    }
    uses.sort_unstable();
    let edges: BTreeSet<usize> = uses.iter().map(|u| u.0).collect();
    let [a, b] = edges.iter().copied().collect::<Vec<_>>()[..] else {
        return false;
    };
    let on = |e: usize| -> Vec<(usize, usize)> {
        uses.iter()
            .filter(|u| u.0 == e)
            .map(|u| (u.1, u.2))
            .collect()
    };
    let loops = on(a);
    if loops.len() != 2 || loops != on(b) {
        return false;
    }
    let Some(edge) = carried_on(cx, m, &g.edges[a], &g.edges[b], v) else {
        return false;
    };
    let joint = Joint {
        pair: [a, b],
        v,
        edge,
        index: g.edges.len(),
    };
    let mut places = loops;
    places.dedup();
    // A seam is in one loop once each way: nothing to join there.
    if places.len() < 2 {
        return false;
    }
    let changes: Option<Vec<Change>> = places
        .iter()
        .map(|&at| change(cx, m, faces, at, &joint))
        .collect();
    let Some(changes) = changes else {
        return false;
    };
    g.edges.push(joint.edge);
    for c in changes {
        let l = &mut faces[c.at.0].loops[c.at.1];
        let next = (c.first + 1) % l.len();
        l[c.first] = c.half;
        l.remove(next);
    }
    true
}

/// Joins edges at every vertex in `freed` that divides one edge in two.
pub(crate) fn heal(cx: &Cx, m: &Model, g: &mut Graph, faces: &mut [Kept], freed: &BTreeSet<usize>) {
    // The loops through each vertex: joining edges takes a vertex out of its
    // loops and leaves the others' as they were.
    let mut around: BTreeMap<usize, BTreeSet<(usize, usize)>> = BTreeMap::new();
    for (f, face) in faces.iter().enumerate() {
        for (l, loop_) in face.loops.iter().enumerate() {
            for v in loop_.iter().flat_map(|h| h.ends) {
                if freed.contains(&v) {
                    around.entry(v).or_default().insert((f, l));
                }
            }
        }
    }
    for (&v, loops) in &around {
        at_vertex(cx, m, g, faces, v, loops);
    }
}

/// The vertices of the result that the first operand did not have: where the
/// second one divided an edge and then left nothing behind.
pub(crate) fn added(m: &Model, faces: &[Kept]) -> BTreeSet<usize> {
    let had: BTreeSet<usize> = m
        .faces
        .iter()
        .filter(|f| f.body == 0)
        .flat_map(|f| f.edges.iter().map(|e| e.0))
        .flat_map(|e| m.edges[e].ends)
        .collect();
    let halves = faces.iter().flat_map(|f| f.loops.iter().flatten());
    halves
        .flat_map(|h| h.ends)
        .filter(|v| !had.contains(v))
        .collect()
}
