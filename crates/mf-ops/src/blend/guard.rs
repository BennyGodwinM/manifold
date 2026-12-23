//! Refusing blends that would cut through something else: no other part of the
//! boundary may lie inside the sliver between the edge and the blend face.

use mf_geom::ParamCurve;
use mf_math::DVec2;
use mf_topo::{Body, EdgeId};

use super::Cx;
use super::section::{Cut, Profile};
use super::strip::Strip;
use super::sweep::Sweep;
use crate::error::OpsError;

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

pub(crate) fn check(cx: &Cx, body: &Body, strips: &[Strip]) -> Result<(), OpsError> {
    let chosen: Vec<EdgeId> = strips.iter().map(|s| s.edge).collect();
    for s in strips {
        let polygon = outline(s);
        let size = polygon
            .iter()
            .fold(0.0_f64, |m, q| m.max(q.distance(s.corner)));
        // Above the sagitta of the flattened arcs.
        let margin = (10.0 * cx.tol.linear).max(2e-3 * size);
        let full = s.closed(body);
        for id in body.edge_ids() {
            if chosen.contains(&id) {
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
                    return Err(cx.invalid(format!(
                        "the radius or setback is too large: the blend of edge {} would cut \
                         through edge {id}",
                        s.edge
                    )));
                }
            }
        }
    }
    Ok(())
}
