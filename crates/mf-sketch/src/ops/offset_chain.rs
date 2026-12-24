//! The geometry of offsetting: ordering the chain, corner joins and removal of
//! the parts of a closed result that come too near the original.

use mf_math::angle::normalize_positive;
use mf_math::{DVec2, Tol};

use super::curve::meet;
use super::offset_elem::{Elem, Kind, angle_of, signed_area};
use super::{CornerJoin, EditOptions};
use crate::entity::{EntityId, Geometry};
use crate::error::SketchError;
use crate::shape::Shape;
use crate::sketch::Sketch;

fn element(s: &Sketch, id: EntityId, key: usize) -> Result<Elem, SketchError> {
    let (kind, center_point) = match s.entity(id)?.geometry {
        Geometry::Line { start, end } => (
            Kind::Line {
                a: s.point(start)?,
                b: s.point(end)?,
            },
            None,
        ),
        Geometry::Arc {
            center,
            start,
            end,
            ccw,
        } => {
            let c = s.point(center)?;
            let (u, v) = (s.point(start)? - c, s.point(end)? - c);
            let turn = angle_of(v) - angle_of(u);
            let sweep = if ccw {
                normalize_positive(turn)
            } else {
                -normalize_positive(-turn)
            };
            let arc = Kind::Arc {
                c,
                r: u.length(),
                from: angle_of(u),
                sweep,
            };
            (arc, Some(center))
        }
        _ => {
            return Err(SketchError::WrongKind {
                id,
                expected: "sketch.kind.line_or_arc",
            });
        }
    };
    Ok(Elem {
        kind,
        source: Some(id),
        center_point,
        key,
    })
}

fn reversed(e: Elem) -> Elem {
    e.part(1.0, 0.0)
}

/// Orders the entities head to tail, running along the first one in its own
/// direction, and says whether they close.
pub(super) fn chain(
    s: &Sketch,
    ids: &[EntityId],
    tol: &Tol,
) -> Result<(Vec<Elem>, bool), SketchError> {
    let mut rest = Vec::new();
    for (i, &id) in ids.iter().enumerate() {
        let e = element(s, id, i)?;
        if e.length() <= tol.linear || ids[..i].contains(&id) {
            return Err(SketchError::Operation("sketch.degenerate_entity"));
        }
        rest.push(e);
    }
    if rest.is_empty() {
        return Err(SketchError::Operation("sketch.nothing_selected"));
    }
    let ends: Vec<DVec2> = rest.iter().flat_map(Elem::ends).collect();
    let joins = |p: DVec2| ends.iter().filter(|q| q.distance(p) <= tol.linear).count();
    if ends.iter().any(|&p| joins(p) > 2) {
        return Err(SketchError::Operation("sketch.chain_branches"));
    }
    let mut out = vec![rest.remove(0)];
    // Grow forward from the tail, then backward from the head.
    for forward in [true, false] {
        loop {
            let tip = if forward {
                out.last().map(|e| e.ends()[1])
            } else {
                out.first().map(|e| e.ends()[0])
            };
            let Some(tip) = tip else { break };
            let found = rest
                .iter()
                .position(|e| e.ends().iter().any(|p| p.distance(tip) <= tol.linear));
            let Some(i) = found else { break };
            let mut e = rest.remove(i);
            let [a, _] = e.ends();
            if (a.distance(tip) <= tol.linear) != forward {
                e = reversed(e);
            }
            if forward {
                out.push(e);
            } else {
                out.insert(0, e);
            }
        }
    }
    if !rest.is_empty() {
        return Err(SketchError::Operation("sketch.chain_not_connected"));
    }
    let closed = match (out.first(), out.last()) {
        (Some(a), Some(b)) => a.ends()[0].distance(b.ends()[1]) <= tol.linear,
        _ => false,
    };
    Ok((out, closed))
}

/// Offset of one element to the left by `d` (right if negative); `None` if an
/// arc vanishes.
fn shifted(e: &Elem, d: f64, tol: &Tol) -> Option<Elem> {
    let kind = match e.kind {
        Kind::Line { a, b } => {
            let n = (b - a).normalize_or_zero().perp() * d;
            Kind::Line { a: a + n, b: b + n }
        }
        Kind::Arc { c, r, from, sweep } => {
            let r = r - d * sweep.signum();
            if r <= tol.linear {
                return None;
            }
            Kind::Arc { c, r, from, sweep }
        }
    };
    Some(Elem { kind, ..*e })
}

/// Intersection of the supporting line or circle nearest to `near`.
fn support_meet(
    a: &Elem,
    b: &Elem,
    near: DVec2,
    reach: f64,
    tol: &Tol,
    o: &EditOptions,
) -> Result<Option<DVec2>, SketchError> {
    let (Some(x), Some(y)) = (a.support(reach), b.support(reach)) else {
        return Ok(None);
    };
    let id = |e: &Elem| e.source.unwrap_or(EntityId(0));
    let hits = meet((id(a), &x), x.range, (id(b), &y), tol, o)?;
    Ok(hits
        .points
        .iter()
        .map(|h| h.point)
        .min_by(|p, q| p.distance(near).total_cmp(&q.distance(near))))
}

fn cross_each_other(a: &Elem, b: &Elem, tol: &Tol, o: &EditOptions) -> Result<bool, SketchError> {
    let (Some(x), Some(y)) = (a.shape(), b.shape()) else {
        return Ok(false);
    };
    let id = |e: &Elem| e.source.unwrap_or(EntityId(0));
    Ok(!meet((id(a), &x), x.range, (id(b), &y), tol, o)?
        .points
        .is_empty())
}

/// Offsets the elements and makes neighbours meet. Inside corners of a closed
/// chain whose offsets cross are left to the later clipping.
fn joined(
    list: &[Elem],
    closed: bool,
    d: f64,
    join: CornerJoin,
    tol: &Tol,
    o: &EditOptions,
) -> Result<Vec<Elem>, SketchError> {
    let collapse = SketchError::Operation("sketch.offset_collapses");
    let mut kept: Vec<(usize, Elem)> = list
        .iter()
        .enumerate()
        .filter_map(|(i, e)| shifted(e, d, tol).map(|s| (i, s)))
        .collect();
    if kept.is_empty() {
        return Err(collapse);
    }
    let all: Vec<DVec2> = list.iter().flat_map(Elem::ends).collect();
    let reach = all.iter().map(|p| p.distance(all[0])).fold(0.0, f64::max) * 2.0 + d.abs() * 8.0;
    let n = kept.len();
    let corners = if closed && n > 1 { n } else { n - 1 };
    let mut arcs: Vec<(usize, Elem)> = Vec::new();
    for k in 0..corners {
        let next = (k + 1) % n;
        let (i, a) = kept[k];
        let (_, b) = kept[next];
        let (end, start) = (a.ends()[1], b.ends()[0]);
        if end.distance(start) <= tol.linear {
            continue;
        }
        let original = &list[i];
        let following = &list[(i + 1) % list.len()];
        let turn = original.tangent(1.0).perp_dot(following.tangent(0.0));
        let outer = turn * d <= 0.0;
        let vertex = original.ends()[1];
        let near = end.midpoint(start);
        let meeting = if outer && join == CornerJoin::Arc {
            None
        } else if !outer && closed && cross_each_other(&a, &b, tol, o)? {
            continue;
        } else {
            let near = if outer { vertex } else { near };
            support_meet(&a, &b, near, reach, tol, o)?
        };
        match meeting {
            Some(x) => {
                kept[k].1.set_end(1, x);
                kept[next].1.set_end(0, x);
            }
            None if outer => {
                let from = angle_of(end - vertex);
                let raw = angle_of(start - vertex) - from;
                // Left offsets go round a corner clockwise.
                let sweep = if d > 0.0 {
                    -normalize_positive(-raw)
                } else {
                    normalize_positive(raw)
                };
                let arc = Elem {
                    kind: Kind::Arc {
                        c: vertex,
                        r: d.abs(),
                        from,
                        sweep,
                    },
                    source: None,
                    center_point: None,
                    key: list.len() + k,
                };
                arcs.push((k, arc));
            }
            None => return Err(collapse),
        }
    }
    let mut out = Vec::new();
    for (k, (_, e)) in kept.into_iter().enumerate() {
        out.push(e);
        out.extend(arcs.iter().filter(|a| a.0 == k).map(|a| a.1));
    }
    Ok(out)
}

/// Offset of an open chain. Self-intersections are not removed.
pub(super) fn offset_open(
    list: &[Elem],
    d: f64,
    join: CornerJoin,
    tol: &Tol,
    o: &EditOptions,
) -> Result<Vec<Elem>, SketchError> {
    let out = joined(list, false, d, join, tol, o)?;
    // Nothing may have turned round or vanished.
    for e in &out {
        let Some(src) = e.source else { continue };
        let Some(was) = list.iter().find(|w| w.source == Some(src)) else {
            continue;
        };
        let turned = match (was.kind, e.kind) {
            (Kind::Line { .. }, _) => was.tangent(0.0).dot(e.tangent(0.0)) <= 0.0,
            (Kind::Arc { sweep: a, .. }, Kind::Arc { sweep: b, .. }) => a * b <= 0.0,
            _ => false,
        };
        if turned || e.length() <= tol.linear {
            return Err(SketchError::Operation("sketch.offset_collapses"));
        }
    }
    Ok(out)
}

/// Even-odd test against a fine polygon of the chain.
fn inside(list: &[Elem], p: DVec2) -> bool {
    let mut odd = false;
    for e in list {
        let steps = match e.kind {
            Kind::Line { .. } => 1,
            Kind::Arc { sweep, .. } => (sweep.abs() * 64.0).ceil() as usize + 1,
        };
        for k in 0..steps {
            let a = e.at(k as f64 / steps as f64);
            let b = e.at((k + 1) as f64 / steps as f64);
            if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
                odd = !odd;
            }
        }
    }
    odd
}

/// Makes `next`, which follows `e` on the same line or circle, part of it.
fn absorb(e: &mut Elem, next: &Elem) {
    let end = next.ends()[1];
    match (&mut e.kind, next.kind) {
        (Kind::Line { b, .. }, _) => *b = end,
        (Kind::Arc { sweep, .. }, Kind::Arc { sweep: more, .. }) => *sweep += more,
        _ => {}
    }
}

/// Cuts the joined offset where it meets itself, keeps the parts on the right
/// side and no nearer than the distance, and chains them into loops.
pub(super) fn offset_closed(
    list: &[Elem],
    d: f64,
    join: CornerJoin,
    tol: &Tol,
    o: &EditOptions,
) -> Result<Vec<Vec<Elem>>, SketchError> {
    let raw = joined(list, true, d, join, tol, o)?;
    let area = signed_area(list);
    let inward = area * d > 0.0;
    let shapes: Vec<Option<Shape>> = raw.iter().map(Elem::shape).collect();
    let mut cuts: Vec<Vec<f64>> = vec![vec![0.0, 1.0]; raw.len()];
    for i in 0..raw.len() {
        for j in i + 1..raw.len() {
            let (Some(a), Some(b)) = (&shapes[i], &shapes[j]) else {
                continue;
            };
            let id = |e: &Elem| e.source.unwrap_or(EntityId(0));
            let hits = meet((id(&raw[i]), a), a.range, (id(&raw[j]), b), tol, o)?;
            for h in hits.points {
                cuts[i].push(h.t_a / a.range.hi);
                cuts[j].push(h.t_b / b.range.hi);
            }
            for x in hits.overlaps {
                cuts[i].extend([x.a.lo / a.range.hi, x.a.hi / a.range.hi]);
                cuts[j].extend([x.b.lo / b.range.hi, x.b.hi / b.range.hi]);
            }
        }
    }
    let mut parts = Vec::new();
    for (e, mut at) in raw.iter().zip(cuts) {
        at.sort_by(f64::total_cmp);
        let mut from = 0.0;
        for f in at {
            let f = f.clamp(0.0, 1.0);
            if (f - from) * e.length() <= 2.0 * tol.linear {
                continue;
            }
            let p = e.part(from, f);
            from = f;
            let clear = [0.25, 0.5, 0.75].iter().all(|&g| {
                let q = p.at(g);
                list.iter()
                    .all(|w| w.distance(q) >= d.abs() - 4.0 * tol.linear)
            });
            if clear && inside(list, p.at(0.5)) == inward {
                parts.push(p);
            }
        }
    }
    let near = |a: DVec2, b: DVec2| a.distance(b) <= 4.0 * tol.linear;
    let mut used = vec![false; parts.len()];
    let mut loops = Vec::new();
    for first in 0..parts.len() {
        if used[first] {
            continue;
        }
        used[first] = true;
        let mut out = vec![parts[first]];
        let start = parts[first].ends()[0];
        let closed = loop {
            let tip = out[out.len() - 1].ends()[1];
            if near(tip, start) {
                break true;
            }
            let Some(i) = (0..parts.len()).find(|&i| !used[i] && near(parts[i].ends()[0], tip))
            else {
                break false;
            };
            used[i] = true;
            // Two parts of one element in a row are one again.
            let last = out.len() - 1;
            if out[last].key == parts[i].key {
                absorb(&mut out[last], &parts[i]);
            } else {
                out.push(parts[i]);
            }
        };
        if !closed {
            continue;
        }
        if out.len() > 2 && out[0].key == out[out.len() - 1].key {
            let head = out.remove(0);
            let last = out.len() - 1;
            absorb(&mut out[last], &head);
        }
        let size: f64 = out.iter().map(Elem::length).sum();
        let enclosed = signed_area(&out);
        if enclosed * area > 0.0 && enclosed.abs() > tol.linear * size {
            loops.push(out);
        }
    }
    if loops.is_empty() {
        return Err(SketchError::Operation("sketch.offset_collapses"));
    }
    Ok(loops)
}
