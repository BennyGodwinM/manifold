//! One discretisation per edge, shared by every face that uses it.

use std::f64::consts::TAU;

use mf_geom::{Curve3, ParamCurve};
use mf_math::DVec2;
use mf_topo::{Body, CoedgeId, EdgeId};

use crate::error::TessError;
use crate::face::FacePlan;
use crate::options::TessOptions;
use crate::to_f32;

/// Samples of an edge from its start to its end.
pub(crate) struct EdgeSamples {
    /// Fractions of the edge range, from 0 to 1.
    pub fractions: Vec<f64>,
    /// Positions; the ends are the vertex points.
    pub points: Vec<[f32; 3]>,
}

/// Coedges of each edge.
pub(crate) fn edge_uses(body: &Body) -> Vec<Vec<CoedgeId>> {
    let mut uses = vec![Vec::new(); body.edge_ids().len()];
    for c in body.coedge_ids() {
        if let Some(e) = body.coedge(c).and_then(|c| c.edge) {
            uses[e.index()].push(c);
        }
    }
    uses
}

/// How many grid steps a pcurve piece spans; `(lo, hi)` are fractions of it.
pub(crate) fn steps_spanned(
    eval: impl Fn(f64) -> DVec2,
    lo: f64,
    hi: f64,
    step: [Option<f64>; 2],
) -> f64 {
    const PIECES: u32 = 8;
    let mut length = DVec2::ZERO;
    let mut prev = eval(lo);
    for i in 1..=PIECES {
        let p = eval(lo + (hi - lo) * f64::from(i) / f64::from(PIECES));
        length += (p - prev).abs();
        prev = p;
    }
    let u = step[0].map_or(0.0, |s| length.x / s);
    let v = step[1].map_or(0.0, |s| length.y / s);
    u.max(v)
}

/// Whole segments needed for `x` grid steps, forgiving rounding noise.
pub(crate) fn segments(x: f64, cap: usize) -> usize {
    // Round-off of the step count, not a tolerance on the model.
    const NOISE: f64 = 1e-9;
    ((x * (1.0 - NOISE)).ceil().max(1.0) as usize).min(cap)
}

pub(crate) fn sample_edge(
    body: &Body,
    id: EdgeId,
    uses: &[CoedgeId],
    plans: &[FacePlan],
    options: &TessOptions,
) -> Result<EdgeSamples, TessError> {
    let fail = |reason| TessError::Edge { edge: id, reason };
    let edge = body.edge(id).ok_or(fail("tess.unknown_edge"))?;
    let (start, end) = match (body.vertex(edge.start), body.vertex(edge.end)) {
        (Some(a), Some(b)) => (a.point, b.point),
        _ => return Err(fail("tess.unknown_vertex")),
    };
    let range = edge.range;
    let cap = options.max_points_per_face;
    let at = |f: f64| range.lo + (range.hi - range.lo) * f;
    // Half the chord limit leaves room for the triangles beside the edge.
    let params = edge.curve.sample(
        range,
        0.5 * options.chord_tol,
        options.angle_tol,
        cap.saturating_add(1),
    );
    if params.len() < 2 || range.hi <= range.lo {
        return Err(fail("tess.edge_curve_cannot_be_sampled"));
    }
    let base: Vec<f64> = params
        .iter()
        .map(|t| (t - range.lo) / (range.hi - range.lo))
        .collect();

    // Grid steps that each face needs over a fraction interval of the edge.
    let need = |lo: f64, hi: f64| {
        let mut x: f64 = 0.0;
        for &c in uses {
            let (Some(co), Some(face)) = (body.coedge(c), body.face_of_coedge(c)) else {
                continue;
            };
            let Some(plan) = plans.get(face.index()) else {
                continue;
            };
            let r = co.pcurve_range;
            let eval = |f: f64| {
                let g = if co.reversed { 1.0 - f } else { f };
                co.pcurve.eval(r.lo + (r.hi - r.lo) * g)
            };
            x = x.max(steps_spanned(eval, lo, hi, plan.step));
        }
        if let Some(limit) = options.max_edge_len {
            const PIECES: u32 = 16;
            let mut length = 0.0;
            let mut prev = edge.curve.eval(at(lo));
            for i in 1..=PIECES {
                let p = edge
                    .curve
                    .eval(at(lo + (hi - lo) * f64::from(i) / f64::from(PIECES)));
                length += p.distance(prev);
                prev = p;
            }
            x = x.max(length / limit);
        }
        x
    };

    // Fewest segments regardless of tolerances.
    let closed = edge.start == edge.end;
    let turn = match edge.curve {
        Curve3::Circle(_) | Curve3::Ellipse(_) => {
            let share = (range.hi - range.lo) / TAU;
            (f64::from(options.min_segments_per_circle) * share).ceil() as usize
        }
        _ => 1,
    };
    let curved = !matches!(edge.curve, Curve3::Line(_));
    let least = turn
        .max(if closed { 3 } else { 1 })
        .max(if curved { 2 } else { 1 });

    // Where a face's grid is capped its boundary must not be much denser than
    // the grid, or its triangles would reach across the face.
    let capped = uses
        .iter()
        .filter_map(|&c| body.face_of_coedge(c))
        .any(|f| plans.get(f.index()).is_some_and(|p| p.capped));
    let chord_segments = if capped { 1 } else { base.len() - 1 };

    let uniform = |n: usize| -> Vec<f64> { (0..=n).map(|i| i as f64 / n as f64).collect() };
    let fractions = if matches!(edge.curve, Curve3::Line(_) | Curve3::Circle(_)) {
        // Constant speed: even spacing is optimal and matches face grids.
        let n = chord_segments.max(segments(need(0.0, 1.0), cap)).max(least);
        uniform(n)
    } else {
        let mut out = vec![0.0];
        let pieces = if capped { &[0.0, 1.0][..] } else { &base[..] };
        for w in pieces.windows(2) {
            let k = segments(need(w[0], w[1]), cap);
            if out.len() + k > cap {
                out.push(w[1]);
                continue;
            }
            out.extend((1..=k).map(|i| w[0] + (w[1] - w[0]) * i as f64 / k as f64));
        }
        if out.len() <= least {
            uniform(least)
        } else {
            out
        }
    };
    let last = fractions.len() - 1;
    let points: Vec<[f32; 3]> = fractions
        .iter()
        .enumerate()
        .map(|(i, &f)| {
            to_f32(if i == 0 {
                start
            } else if i == last {
                end
            } else {
                edge.curve.eval(at(f))
            })
        })
        .collect();
    if points.iter().flatten().any(|x| !x.is_finite()) {
        return Err(fail("tess.edge_point_is_not_representable"));
    }
    Ok(EdgeSamples { fractions, points })
}
