//! Refusing blends that would cut through something else: no other part of the
//! boundary may lie inside the sliver between the edge and the blend face.

use mf_geom::ParamCurve;
use mf_math::{Aabb3, DVec2, DVec3};
use mf_topo::{Body, EdgeId};

use super::Cx;
use super::section::{Cut, Profile};
use super::strip::Strip;
use super::sweep::Sweep;
use crate::error::OpsError;

use crate::limits::{MISSED, ROUNDING};

use crate::reason::{Blends, Reason};
use mf_geom::Mm;

/// Slack of a box round a face, relative to its size: rounding only.
const BOX_ROUNDING: f64 = 1e-9;
/// Smallest margin round a blend, as a share of its size, so that the sampled
/// outlines cannot slip between two samples.
const SAMPLING_SHARE: f64 = 2e-3;
/// Overlap widths are reported to this many steps per millimetre (a
/// nanometre), so that rounding noise does not show in the message.
const REPORT_STEPS_PER_MM: f64 = 1e6;

/// Segments per side of the sliver outline.
const OUTLINE: usize = 64;
/// Samples per edge tested against it.
const SAMPLES: usize = 33;

fn outline(s: &Strip) -> Vec<DVec2> {
    let along = |i: usize, from_corner: bool| -> Vec<DVec2> {
        let (a, z) = (s.corner, s.section.ends[i]);
        (0..OUTLINE)
            .map(|k| {
                let f = k as f64 / OUTLINE as f64;
                let f = if from_corner { f } else { 1.0 - f };
                match s.profiles[i] {
                    Profile::Line { .. } => a.lerp(z, f),
                    Profile::Circle { centre, .. } => {
                        let turn = (a - centre).angle_to(z - centre);
                        centre + DVec2::from_angle(turn * f).rotate(a - centre)
                    }
                }
            })
            .collect()
    };
    let mut out = along(0, true);
    match s.section.cut {
        Cut::Arc { centre, sweep, .. } => out.extend((0..OUTLINE).map(|k| {
            let turn = sweep * k as f64 / OUTLINE as f64;
            centre + DVec2::from_angle(turn).rotate(s.section.ends[0] - centre)
        })),
        Cut::Segment { .. } => out.push(s.section.ends[0]),
    }
    out.push(s.section.ends[1]);
    out.extend(along(1, false));
    out
}

fn distance_to(polygon: &[DVec2], p: DVec2) -> (bool, f64) {
    let (mut inside, mut near) = (false, f64::INFINITY);
    for (i, &a) in polygon.iter().enumerate() {
        let b = polygon[(i + 1) % polygon.len()];
        let d = b - a;
        let t = if d.length_squared() > 0.0 {
            ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0)
        } else {
            0.0
        };
        near = near.min(p.distance(a + d * t));
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + d.x * (p.y - a.y) / d.y {
            inside = !inside;
        }
    }
    (inside, near)
}

/// A box holding every point that the test below could find inside the sliver
/// of `s`, or `None` where there is no such limit.
fn reach(s: &Strip, polygon: &[DVec2], full: bool, margin: f64) -> Option<Aabb3> {
    let (mut lo, mut hi) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
    for &q in polygon {
        lo = lo.min(q);
        hi = hi.max(q);
    }
    let f = s.sweep.frame();
    let (x, y, z) = match s.sweep {
        // A closed straight edge would be tested at every distance.
        Sweep::Linear(_) if full => return None,
        Sweep::Linear(_) => ([lo.x, hi.x], [lo.y, hi.y], [s.t.lo, s.t.hi]),
        // The whole turn: points are `radius` from the axis at `height`.
        Sweep::Revolved(_) => {
            let r = lo.x.abs().max(hi.x.abs());
            ([-r, r], [-r, r], [lo.y, hi.y])
        }
    };
    let corner = |i: usize| f.origin + f.x * x[i & 1] + f.y * y[i >> 1 & 1] + f.z * z[i >> 2];
    let b = Aabb3::from_points((0..8).map(corner));
    Some(b.inflate(margin + BOX_ROUNDING * (b.diagonal().length() + 1.0)))
}

pub(crate) fn check(cx: &Cx, body: &Body, strips: &[Strip]) -> Result<(), OpsError> {
    let chosen: Vec<EdgeId> = strips.iter().map(|s| s.edge).collect();
    for s in strips {
        let polygon = outline(s);
        let size = polygon
            .iter()
            .fold(0.0_f64, |m, q| m.max(q.distance(s.corner)));
        // Above the sagitta of the flattened arcs.
        let margin = (MISSED * cx.tol.linear).max(SAMPLING_SHARE * size);
        let full = s.closed(body);
        let reach = reach(s, &polygon, full, margin);
        for id in body.edge_ids() {
            if chosen.contains(&id) {
                continue;
            }
            if let (Some(a), Some(b)) = (reach, body.edge_bounds(id))
                && !a.intersects(&b)
            {
                continue;
            }
            let Some(e) = body.edge(id) else { continue };
            for k in 0..SAMPLES {
                let p = e.curve.eval(e.range.lerp(k as f64 / (SAMPLES - 1) as f64));
                let (t, q) = s.sweep.coords(p, s.t.mid());
                let slack = match s.sweep {
                    Sweep::Linear(_) => margin,
                    Sweep::Revolved(_) => margin / s.corner.x.max(margin),
                };
                if !full && (t <= s.t.lo + slack || t >= s.t.hi - slack) {
                    continue;
                }
                let (inside, near) = distance_to(&polygon, q);
                if inside && near > margin {
                    return Err(cx.invalid(Reason::CutsThrough {
                        edge: s.edge,
                        other: id,
                    }));
                }
            }
        }
    }
    Ok(())
}

/// A straight blend on one flat face: its edge and how far onto the face the
/// blend reaches.
struct Band {
    /// A point of the edge and its direction.
    from: DVec3,
    along: DVec3,
    length: f64,
    /// From the edge towards the trim line, of unit length.
    into: DVec3,
    width: f64,
}

fn band(s: &Strip, side: usize) -> Option<Band> {
    let (Sweep::Linear(frame), Profile::Line { .. }) = (s.sweep, s.profiles[side]) else {
        return None;
    };
    let from = s.sweep.point(s.corner, s.t.lo);
    let off = s.sweep.point(s.section.ends[side], s.t.lo) - from;
    let off = off - frame.z * off.dot(frame.z);
    let width = off.length();
    Some(Band {
        from,
        along: frame.z,
        length: s.t.length(),
        into: off.try_normalize()?,
        width,
    })
}

/// By how much two blends facing each other across a flat face reach into each
/// other (zero where they exactly use it up), if they face each other at all.
fn excess(a: &Band, b: &Band, tol: f64) -> Option<f64> {
    let slack = ROUNDING;
    if a.along.cross(b.along).length() > slack || a.into.dot(b.into) > slack - 1.0 {
        return None;
    }
    let off = b.from - a.from;
    let across = off.dot(a.into);
    // Where the other edge lies along this one.
    let start = off.dot(a.along);
    let end = start + b.length * b.along.dot(a.along);
    let shared = a.length.min(start.max(end)) - start.min(end).max(0.0);
    (across > tol && shared > tol).then_some(a.width + b.width - across)
}

/// Refuses blends that overlap on a flat face, and fillets that use one up
/// exactly. Chamfers may use a face up exactly: it becomes their common edge.
pub(crate) fn overlaps(
    cx: &Cx,
    body: &Body,
    strips: &[Strip],
    fillet: bool,
) -> Result<(), OpsError> {
    let blends = if fillet {
        Blends::Fillets
    } else {
        Blends::Chamfers
    };
    for (n, s) in strips.iter().enumerate() {
        for g in &strips[n + 1..] {
            for (i, &face) in s.faces.iter().enumerate() {
                let Some(j) = g.side(face) else { continue };
                let (Some(a), Some(b)) = (band(s, i), band(g, j)) else {
                    continue;
                };
                let Some(over) = excess(&a, &b, cx.tol.linear) else {
                    continue;
                };
                if over > cx.tol.linear {
                    let over = (over * REPORT_STEPS_PER_MM).round() / REPORT_STEPS_PER_MM;
                    return Err(cx.invalid(Reason::BlendsOverlap {
                        blends: blends.clone(),
                        first: s.edge,
                        second: g.edge,
                        face: cx.describe(body, face),
                        over: Mm(over),
                    }));
                }
                if fillet && over >= -cx.tol.linear {
                    return Err(cx.unsupported(Reason::FaceUsedUp {
                        blends: blends.clone(),
                        first: s.edge,
                        second: g.edge,
                        face: cx.describe(body, face),
                    }));
                }
            }
        }
    }
    Ok(())
}
