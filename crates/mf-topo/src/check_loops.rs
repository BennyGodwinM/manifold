//! Checks on how the loops of a face lie in parameter space, and on how faces
//! close up round a vertex.
//!
//! Pcurves are flattened adaptively: a pair of pieces is subdivided only while
//! their exact bounding boxes meet, until both are straight to within the
//! tolerance. Curves that stay apart are therefore never compared through
//! coarse chords, which could cross where the curves do not.

use mf_geom::{Curve2, ParamCurve, ParamSurface};
use mf_math::{Aabb2, DVec2, Interval, Sign, orient2d};

use crate::body::{Body, periods};
use crate::entity::Face;
use crate::ids::{CoedgeId, EdgeId, LoopId, VertexId};

/// Deepest bisection of one initial piece.
const MAX_DEPTH: u32 = 24;
/// Most piece pairs examined per face before the loops are declared to overlap.
const MAX_PAIRS: usize = 1_000_000;
/// Initial pieces per smooth span of a curved pcurve.
const SPLITS: usize = 4;
/// Contacts this many tolerances from a shared vertex count as at the vertex.
const VERTEX_SLACK: f64 = 4.0;
/// Tolerances by which the box of an outline is widened before it counts as
/// clear of new outlines: the same slack as at a vertex, so nothing is missed.
const BOX_SLACK: f64 = 4.0;

/// What is wrong with a face's loops.
pub(crate) enum LoopFault {
    /// A loop crosses itself.
    SelfIntersection(LoopId, DVec2),
    /// Two loops of the face cross.
    Crossing(LoopId, LoopId, DVec2),
    /// An inner loop is not inside the outer loop.
    Outside(LoopId),
}

struct Use<'a> {
    pcurve: &'a Curve2,
    range: Interval,
    shift: DVec2,
    edge: Option<EdgeId>,
    /// Start and end: parameter point and vertex.
    ends: Option<[(DVec2, VertexId); 2]>,
}

struct Ring<'a> {
    id: LoopId,
    uses: Vec<Use<'a>>,
    pieces: Vec<Piece>,
    bounds: Aabb2,
}

#[derive(Clone, Copy)]
struct Piece {
    ring: usize,
    at: usize,
    /// Fractions of the coedge's pcurve range.
    t0: f64,
    t1: f64,
    p0: DVec2,
    p1: DVec2,
    bounds: Aabb2,
    flat: bool,
    depth: u32,
}

fn piece(u: &Use, ring: usize, at: usize, (t0, t1): (f64, f64), depth: u32, eps: f64) -> Piece {
    let eval = |t: f64| u.pcurve.eval(u.range.lerp(t)) + u.shift;
    let (p0, p1) = (eval(t0), eval(t1));
    let range = Interval {
        lo: u.range.lerp(t0),
        hi: u.range.lerp(t1),
    };
    let straight = matches!(u.pcurve, Curve2::Line(_));
    let chord = p1 - p0;
    let flat = straight
        || depth >= MAX_DEPTH
        || [0.25, 0.5, 0.75].iter().all(|&f| {
            let q = eval(t0 + (t1 - t0) * f);
            let s = ((q - p0).dot(chord) / chord.length_squared()).clamp(0.0, 1.0);
            let s = if s.is_nan() { 0.0 } else { s };
            q.distance(p0 + chord * s) <= eps
        });
    let bounds = match u.pcurve.bounding_box(range) {
        Ok(b) if !straight => Aabb2 {
            min: b.min + u.shift,
            max: b.max + u.shift,
        },
        _ => Aabb2::from_points([p0, p1]),
    };
    Piece {
        ring,
        at,
        t0,
        t1,
        p0,
        p1,
        bounds,
        flat,
        depth,
    }
}

fn halves(u: &Use, p: &Piece, eps: f64) -> [Piece; 2] {
    let mid = 0.5 * (p.t0 + p.t1);
    [(p.t0, mid), (mid, p.t1)].map(|t| piece(u, p.ring, p.at, t, p.depth + 1, eps))
}

fn segment_distance(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let d = b - a;
    let t = ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0);
    p.distance(a + d * if t.is_nan() { 0.0 } else { t })
}

/// Where two straight pieces cross, or where a coedge end of one lies on the
/// other.
fn contact(a: &Piece, b: &Piece, eps: f64) -> [Option<DVec2>; 5] {
    let opposite = |x: Sign, y: Sign| x != y && x != Sign::Zero && y != Sign::Zero;
    let mut out = [None; 5];
    if opposite(orient2d(a.p0, a.p1, b.p0), orient2d(a.p0, a.p1, b.p1))
        && opposite(orient2d(b.p0, b.p1, a.p0), orient2d(b.p0, b.p1, a.p1))
    {
        let (d, e) = (a.p1 - a.p0, b.p1 - b.p0);
        let t = (b.p0 - a.p0).perp_dot(e) / d.perp_dot(e);
        out[0] = Some(a.p0 + d * if t.is_finite() { t } else { 0.5 });
        return out;
    }
    let ends = |p: &Piece| [(p.t0 == 0.0, p.p0), (p.t1 == 1.0, p.p1)];
    let candidates = ends(a)
        .map(|(is, q)| (is, q, b))
        .into_iter()
        .chain(ends(b).map(|(is, q)| (is, q, a)));
    for (slot, (is_end, q, other)) in out[1..].iter_mut().zip(candidates) {
        if is_end && segment_distance(q, other.p0, other.p1) <= eps {
            *slot = Some(q);
        }
    }
    out
}

/// Whether both coedges reach the same vertex at `x`.
fn at_shared_vertex(a: &Use, b: &Use, x: DVec2, eps: f64) -> bool {
    let (Some(ea), Some(eb)) = (a.ends, b.ends) else {
        return false;
    };
    let near = |p: DVec2| p.distance(x) <= VERTEX_SLACK * eps;
    ea.iter()
        .any(|&(p, v)| near(p) && eb.iter().any(|&(q, w)| v == w && near(q)))
}

/// Searches one pair of pieces, subdividing as needed.
fn cross(rings: &[Ring], a: &Piece, b: &Piece, eps: f64, budget: &mut usize) -> Option<DVec2> {
    if !a.bounds.inflate(eps).intersects(&b.bounds) {
        return None;
    }
    let Some(left) = budget.checked_sub(1) else {
        return Some(a.p0);
    };
    *budget = left;
    let (ua, ub) = (&rings[a.ring].uses[a.at], &rings[b.ring].uses[b.at]);
    if !(a.flat && b.flat) {
        // Split the piece that is curved, and of two the larger.
        let size = |p: &Piece| p.bounds.diagonal().length_squared();
        let split_a = !a.flat && (b.flat || size(a) >= size(b));
        let (split, keep, u) = if split_a { (a, b, ua) } else { (b, a, ub) };
        return halves(u, split, eps)
            .iter()
            .find_map(|h| cross(rings, h, keep, eps, budget));
    }
    contact(a, b, eps)
        .into_iter()
        .flatten()
        .find(|&x| !at_shared_vertex(ua, ub, x, eps))
}

/// Whether a ray from `p` to `+u` crosses the curve piece an odd number of
/// times.
fn ray_parity(u: &Use, p: &Piece, q: DVec2, eps: f64) -> bool {
    if !p.flat && p.bounds.contains(q) {
        let [a, b] = halves(u, p, eps);
        return ray_parity(u, &a, q, eps) != ray_parity(u, &b, q, eps);
    }
    // With `q` outside the box, the chord crosses as often as the curve.
    chord_parity(p.p0, p.p1, q)
}

fn chord_parity(a: DVec2, b: DVec2, q: DVec2) -> bool {
    (a.y > q.y) != (b.y > q.y)
        && orient2d(a, b, q)
            == if b.y > a.y {
                Sign::Positive
            } else {
                Sign::Negative
            }
}

fn inside(ring: &Ring, q: DVec2, eps: f64) -> bool {
    let mut odd = false;
    for (i, p) in ring.pieces.iter().enumerate() {
        let u = &ring.uses[p.at];
        odd ^= ray_parity(u, p, q, eps);
        // Pcurves meet only to within the tolerance: close each crack, or a
        // ray could slip through it.
        let next = &ring.pieces[(i + 1) % ring.pieces.len()];
        let (a, b) = (p.p1, next.p0);
        odd ^= chord_parity(a, b, q);
    }
    odd
}

fn ring<'a>(body: &'a Body, id: LoopId, index: usize, eps: f64) -> Option<Ring<'a>> {
    let (coedges, winding) = body.loop_uv(id);
    if winding != DVec2::ZERO {
        // Reported as an open loop already; there is no region to speak of.
        return None;
    }
    let uses = coedges
        .iter()
        .map(|&(c, shift)| use_of(body, c, shift))
        .collect::<Option<Vec<_>>>()?;
    let mut ring = Ring {
        id,
        uses,
        pieces: Vec::new(),
        bounds: Aabb2::EMPTY,
    };
    build_pieces(&mut ring, index, eps);
    Some(ring)
}

fn use_of<'a>(body: &'a Body, id: CoedgeId, shift: DVec2) -> Option<Use<'a>> {
    let c = body.coedge(id)?;
    let ends = body.coedge_vertices(id).map(|(s, e)| {
        [
            (c.pcurve.eval(c.pcurve_range.lo) + shift, s),
            (c.pcurve.eval(c.pcurve_range.hi) + shift, e),
        ]
    });
    Some(Use {
        pcurve: &c.pcurve,
        range: c.pcurve_range,
        shift,
        edge: c.edge,
        ends,
    })
}

fn build_pieces(ring: &mut Ring, index: usize, eps: f64) {
    ring.pieces.clear();
    for (at, u) in ring.uses.iter().enumerate() {
        if matches!(u.pcurve, Curve2::Line(_)) {
            ring.pieces.push(piece(u, index, at, (0.0, 1.0), 0, eps));
            continue;
        }
        let length = u.range.length();
        for w in u.pcurve.breaks(u.range).windows(2) {
            let (a, b) = ((w[0] - u.range.lo) / length, (w[1] - u.range.lo) / length);
            let step = |k: usize| {
                if k == SPLITS {
                    b
                } else {
                    a + (b - a) * k as f64 / SPLITS as f64
                }
            };
            for k in 0..SPLITS {
                ring.pieces
                    .push(piece(u, index, at, (step(k), step(k + 1)), 0, eps));
            }
        }
    }
    ring.bounds = ring
        .pieces
        .iter()
        .fold(Aabb2::EMPTY, |b, p| b.union(&p.bounds));
}

/// Moves an inner ring by whole periods to where it lies inside the outer one,
/// and says whether there is such a place.
fn place(outer: &Ring, inner: &mut Ring, index: usize, period: DVec2, eps: f64) -> bool {
    let offsets = |period: f64, gap: f64| {
        if period > 0.0 {
            let k = (gap / period).round() * period;
            vec![k, k - period, k + period]
        } else {
            vec![0.0]
        }
    };
    let gap = outer.bounds.center() - inner.bounds.center();
    let Some(u) = inner.uses.first() else {
        return false;
    };
    // The middle of a coedge, so that touching at a vertex does not matter.
    let probe = u.pcurve.eval(u.range.mid()) + u.shift;
    let (us, vs) = (offsets(period.x, gap.x), offsets(period.y, gap.y));
    let found = us
        .iter()
        .flat_map(|&x| vs.iter().map(move |&y| DVec2::new(x, y)))
        .find(|&o| inside(outer, probe + o, eps));
    let offset = found.unwrap_or(DVec2::new(us[0], vs[0]));
    if offset != DVec2::ZERO {
        for u in &mut inner.uses {
            u.shift += offset;
            if let Some(ends) = &mut u.ends {
                for end in ends {
                    end.0 += offset;
                }
            }
        }
        build_pieces(inner, index, eps);
    }
    found.is_some()
}

/// The box of the pcurves of a loop.
fn outline(body: &Body, id: LoopId) -> Option<Aabb2> {
    let mut out = Aabb2::EMPTY;
    for (c, shift) in body.loop_uv(id).0 {
        let c = body.coedge(c)?;
        let b = c.pcurve.bounding_box(c.pcurve_range).ok()?;
        out = out.union(&Aabb2 {
            min: b.min + shift,
            max: b.max + shift,
        });
    }
    Some(out)
}

/// The loops to look at, by rank: all but those of `known` that lie away from
/// every other. The outer loop stays in front.
fn wanted(body: &Body, face: &Face, period: DVec2, known: &[bool], eps: f64) -> Vec<LoopId> {
    let is_known = |l: &LoopId| known.get(l.index()) == Some(&true);
    // A new outer loop must be tried against every inner one.
    let new_outer = !face.loops.first().is_some_and(is_known);
    if period != DVec2::ZERO || new_outer || !face.loops.iter().any(is_known) {
        return face.loops.clone();
    }
    let fresh: Option<Vec<Aabb2>> = face
        .loops
        .iter()
        .filter(|l| !is_known(l))
        .map(|&l| outline(body, l))
        .collect();
    let Some(fresh) = fresh else {
        return face.loops.clone();
    };
    face.loops
        .iter()
        .enumerate()
        .filter(|&(rank, l)| {
            rank == 0
                || !is_known(l)
                || outline(body, *l).is_none_or(|b| {
                    let wide = b.inflate(BOX_SLACK * eps);
                    fresh.iter().any(|f| wide.intersects(f))
                })
        })
        .map(|x| *x.1)
        .collect()
}

/// Every way the loops of one face are badly placed. `eps` is the tolerance in
/// parameter units. Loops marked in `known` are taken to lie well among
/// themselves; only what involves another loop is looked for.
fn examine(body: &Body, face: &Face, eps: f64, known: &[bool]) -> Vec<LoopFault> {
    let (pu, pv) = periods(&face.surface);
    let period = DVec2::new(pu.unwrap_or(0.0), pv.unwrap_or(0.0));
    let looked = wanted(body, face, period, known, eps);
    let mut rings = Vec::with_capacity(looked.len());
    for (i, &l) in looked.iter().enumerate() {
        match ring(body, l, i, eps) {
            Some(r) => rings.push(r),
            None => return Vec::new(),
        }
    }
    let is_known: Vec<bool> = looked
        .iter()
        .map(|l| known.get(l.index()) == Some(&true))
        .collect();
    let mut out = Vec::new();
    if let Some((outer, inners)) = rings.split_first_mut() {
        for (i, inner) in inners.iter_mut().enumerate() {
            // Without periods nothing moves, so a pair already seen needs no
            // second placing.
            if period == DVec2::ZERO && is_known[0] && is_known[i + 1] {
                continue;
            }
            if !place(outer, inner, i + 1, period, eps) {
                out.push(LoopFault::Outside(inner.id));
            }
        }
    }

    // Sweep along u over all pieces of all loops.
    let mut all: Vec<&Piece> = rings.iter().flat_map(|r| &r.pieces).collect();
    all.sort_by(|a, b| a.bounds.min.x.total_cmp(&b.bounds.min.x));
    let mut reported = Vec::new();
    let mut budget = MAX_PAIRS;
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            if b.bounds.min.x > a.bounds.max.x + eps {
                break;
            }
            if is_known[a.ring] && is_known[b.ring] {
                continue;
            }
            if a.ring == b.ring {
                let (ua, ub) = (&rings[a.ring].uses[a.at], &rings[b.ring].uses[b.at]);
                if a.at == b.at {
                    // Lines and conics cannot cross themselves within a period.
                    if !matches!(ua.pcurve, Curve2::Nurbs(_)) || a.t1 == b.t0 || b.t1 == a.t0 {
                        continue;
                    }
                } else if ua.edge.is_some() && ua.edge == ub.edge {
                    // A slit: the two sides of one edge may coincide.
                    continue;
                }
            }
            let pair = (a.ring.min(b.ring), a.ring.max(b.ring));
            if reported.contains(&pair) {
                continue;
            }
            if let Some(x) = cross(&rings, a, b, eps, &mut budget) {
                reported.push(pair);
                out.push(if pair.0 == pair.1 {
                    LoopFault::SelfIntersection(rings[pair.0].id, x)
                } else {
                    LoopFault::Crossing(rings[pair.0].id, rings[pair.1].id, x)
                });
            }
            if budget == 0 {
                return out;
            }
        }
    }
    out
}

/// [`examine`] with the tolerance converted to parameter units at the middle of
/// the face, whose parameter bounds are given.
pub(crate) fn face_loops(
    body: &Body,
    face: &Face,
    (u, v): (Interval, Interval),
    tol: f64,
    known: &[bool],
) -> Vec<LoopFault> {
    let d = face.surface.derivs(u.mid(), v.mid());
    let scale = d.du.length().max(d.dv.length());
    let eps = if scale > 0.0 && scale.is_finite() {
        tol / scale
    } else {
        tol
    };
    examine(body, face, eps, known)
}

/// Vertices whose faces do not form one fan, with the number of fans. Each
/// corner of each loop joins two edge ends; a manifold vertex joins them all.
/// With `only`, just the vertices marked in it are looked at.
pub(crate) fn split_vertices(body: &Body, only: Option<&[bool]>) -> Vec<(VertexId, usize)> {
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let d = body.data();
    let wanted = |v: VertexId| only.is_none_or(|o| o.get(v.index()) == Some(&true));
    // Two nodes per edge: its start end and its end end.
    let mut parent: Vec<usize> = (0..2 * d.edges.len()).collect();
    // Loops made only of degenerate coedges are a fan of their own.
    let mut lone = vec![0usize; d.vertices.len()];
    // (vertex, node) of the start and end of each coedge that has an edge.
    let mut corners = Vec::new();
    for l in body.loop_ids() {
        corners.clear();
        corners.extend(body.coedges_of_loop(l).filter_map(|c| {
            let c = &d.coedges[c.index()];
            let e = c.edge?;
            let edge = &d.edges[e.index()];
            let start = (edge.start, 2 * e.index());
            let end = (edge.end, 2 * e.index() + 1);
            Some(if c.reversed {
                (end, start)
            } else {
                (start, end)
            })
        }));
        if corners.is_empty() {
            if let Some(v) = body
                .coedges_of_loop(l)
                .find_map(|c| d.coedges[c.index()].vertex)
            {
                lone[v.index()] += 1;
            }
            continue;
        }
        for (i, &(_, (v, end))) in corners.iter().enumerate() {
            let ((w, start), _) = corners[(i + 1) % corners.len()];
            // A break here is reported as a disconnected loop.
            if v == w && wanted(v) {
                let (a, b) = (root(&mut parent, end), root(&mut parent, start));
                parent[a.max(b)] = a.min(b);
            }
        }
    }
    let mut fans = lone;
    for (i, e) in d.edges.iter().enumerate() {
        for (node, v) in [(2 * i, e.start), (2 * i + 1, e.end)] {
            if wanted(v) && root(&mut parent, node) == node {
                fans[v.index()] += 1;
            }
        }
    }
    fans.into_iter()
        .enumerate()
        .map(|(v, n)| (VertexId::from_index(v), n))
        .filter(|&(v, n)| n > 1 && wanted(v))
        .collect()
}
