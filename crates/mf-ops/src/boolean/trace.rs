//! Traces the loops of an arrangement of half-edges in a face's parameter
//! plane.

use std::f64::consts::TAU;

use mf_geom::{Curve2, ParamCurve};
use mf_math::{Aabb2, DVec2};

use super::Cx;
use super::arrange::Half;
use super::input::FaceIn;
use super::region::{holds, inside, loop_box, param_step};
use crate::error::OpsError;

use crate::reason::{Face, Reason};

/// Steps along two curves leaving a corner in the same direction, as fractions
/// of their ranges, at which their turning is compared, nearest first.
const TURN_STEPS: [f64; 4] = [0.0, 0.02, 0.2, 0.6];
/// Shortest step, as a fraction, at which two curves can be told apart.
const TELLING_STEP: f64 = 0.02;

/// Parameter steps within which two points of a face are the same.
const SAME_STEPS: f64 = 64.0;
/// Turning angles (radians) that differ by no more than this are equal.
const SAME_TURN: f64 = 1e-12;
/// A circle pcurve closer than this to a full turn (radians) and larger than
/// this radius encloses area on its own.
const FULL_CIRCLE_SLACK: f64 = 1e-6;

/// Nodes of the arrangement: a vertex at one place of the parameter plane.
fn nodes(halves: &[Half], eps: DVec2) -> Vec<[usize; 2]> {
    let mut seen: std::collections::BTreeMap<usize, Vec<(DVec2, usize)>> = Default::default();
    let mut count = 0;
    let mut node = |v: usize, p: DVec2| {
        let list = seen.entry(v).or_default();
        let found = list.iter().find(|(q, _)| {
            let d = (p - *q).abs();
            d.x <= SAME_STEPS * eps.x && d.y <= SAME_STEPS * eps.y
        });
        if let Some(&(_, n)) = found {
            return n;
        }
        list.push((p, count));
        count += 1;
        count - 1
    };
    halves
        .iter()
        .map(|h| [node(h.ends[0], h.point(0.0)), node(h.ends[1], h.point(1.0))])
        .collect()
}

/// Direction leaving the start of a half-edge, by its tangent (`step` 0) or a
/// chord to the fraction `step`, in units where both parameters are lengths.
fn heading(h: &Half, step: f64, unit: DVec2) -> f64 {
    let d = if step == 0.0 {
        h.pcurve.derivs(h.range.lo)[1]
    } else {
        h.point(step) - h.point(0.0)
    };
    (d.y / unit.y).atan2(d.x / unit.x)
}

/// Turn from the way back to a candidate: clockwise, or counter-clockwise.
fn turn(back: &Half, next: &Half, clockwise: bool, step: f64, unit: DVec2) -> f64 {
    let d = heading(back, step, unit) - heading(next, step, unit);
    (if clockwise { d } else { -d }).rem_euclid(TAU)
}

/// The candidate with the smallest turn, looking further along the curves while
/// directions cannot be told apart.
fn choose(
    halves: &[Half],
    back: &Half,
    out: &[usize],
    clockwise: bool,
    unit: DVec2,
) -> Option<usize> {
    // A way with no choice needs no measuring.
    if let &[only] = out {
        return Some(only);
    }
    // Ends of parameter curves this close (in parameter units) are one corner.
    const SAME: f64 = 1e-7;
    let measure = |i: usize| {
        for step in TURN_STEPS {
            let a = turn(back, &halves[i], clockwise, step, unit);
            if a > SAME && a < TAU - SAME {
                return (a, step);
            }
        }
        (TAU, 0.6)
    };
    let mut best: Option<(usize, f64, f64)> = None;
    for &i in out {
        let (a, step) = measure(i);
        let better = match best {
            None => true,
            Some((j, b, other)) => {
                if (a - b).abs() > SAME {
                    a < b
                } else {
                    let far = step.max(other).max(TELLING_STEP);
                    let x = turn(back, &halves[i], clockwise, far, unit);
                    let y = turn(back, &halves[j], clockwise, far, unit);
                    if (x - y).abs() <= SAME_TURN {
                        return None;
                    }
                    x < y
                }
            }
        };
        if better {
            best = Some((i, a, step));
        }
    }
    best.map(|b| b.0)
}

/// Twice the signed area of a closed cycle in parameter space.
pub(crate) fn area(cycle: &[Half]) -> f64 {
    let Some(base) = cycle.first().map(|h| h.point(0.0)) else {
        return 0.0;
    };
    let mut sum = 0.0;
    let mut last = base;
    for h in cycle {
        for p in h.polyline() {
            sum += (last - base).perp_dot(p - base);
            last = p;
        }
    }
    sum
}

/// For a loop that is one whole circle, 1 if it runs counter-clockwise and -1
/// if clockwise.
fn circle_turn(cycle: &[Half]) -> Option<f64> {
    match cycle {
        [h] => match &h.pcurve {
            Curve2::Circle(c)
                if h.range.length() >= TAU - FULL_CIRCLE_SLACK
                    && c.radius() > FULL_CIRCLE_SLACK =>
            {
                Some(if c.clockwise() { -1.0 } else { 1.0 })
            }
            _ => None,
        },
        _ => None,
    }
}

/// The loops of a set of half-edges, outer loops with their holes.
pub(crate) fn trace(
    cx: &Cx,
    face: &FaceIn,
    turned_over: bool,
    halves: Vec<Half>,
    mut twin: Vec<Option<usize>>,
) -> Result<Vec<Vec<Vec<Half>>>, OpsError> {
    let fail = |why: fn(Face) -> Reason| cx.unsupported(why(face.describe()));
    let eps = param_step(&face.surface, face.window, cx.tol.linear);
    let ends = nodes(&halves, eps);
    twin.resize(halves.len(), None);
    // Drop imprinted curves that end nowhere: they separate nothing.
    let mut live = vec![true; halves.len()];
    loop {
        let mut degree = std::collections::BTreeMap::<usize, usize>::new();
        for (i, n) in ends.iter().enumerate() {
            if live[i] {
                *degree.entry(n[0]).or_default() += 1;
                *degree.entry(n[1]).or_default() += 1;
            }
        }
        let dangling = (0..halves.len()).find(|&i| {
            live[i]
                && twin[i].is_some()
                && ends[i][0] != ends[i][1]
                && (degree[&ends[i][0]] == 2 || degree[&ends[i][1]] == 2)
        });
        let Some(i) = dangling else { break };
        live[i] = false;
        if let Some(j) = twin[i] {
            live[j] = false;
        }
    }
    let mut leaving = std::collections::BTreeMap::<usize, Vec<usize>>::new();
    for i in 0..halves.len() {
        if live[i] {
            leaving.entry(ends[i][0]).or_default().push(i);
        }
    }
    // Angles are compared in units of length per parameter.
    let unit = eps;
    let inward = face.reversed != turned_over;
    let clockwise = !inward;
    let mut used = vec![false; halves.len()];
    let mut cycles: Vec<Vec<usize>> = Vec::new();
    for start in 0..halves.len() {
        if !live[start] || used[start] {
            continue;
        }
        let mut cycle = Vec::new();
        let mut i = start;
        loop {
            used[i] = true;
            cycle.push(i);
            let h = &halves[i];
            let back = h.twin();
            let out: Vec<usize> = leaving
                .get(&ends[i][1])
                .map(|v| v.iter().copied().filter(|&j| twin[i] != Some(j)).collect())
                .unwrap_or_default();
            let next = choose(&halves, &back, &out, clockwise, unit)
                .ok_or_else(|| fail(|face| Reason::LoopsTangential { face }))?;
            if next == start {
                break;
            }
            if used[next] {
                return Err(fail(|face| Reason::LoopsUntraceable { face }));
            }
            i = next;
        }
        cycles.push(cycle);
    }
    let sense = if inward { -1.0 } else { 1.0 };
    let mut outers = Vec::new();
    let mut holes = Vec::new();
    for c in cycles {
        let loop_: Vec<Half> = c.iter().map(|&i| halves[i].clone()).collect();
        // Of a whole circle that winds the wrong way only the sign is needed,
        // and its winding gives that.
        let turning = circle_turn(&loop_).map(|t| t * sense);
        let a = turning
            .filter(|t| *t < 0.0)
            .unwrap_or_else(|| area(&loop_) * sense);
        if a > 0.0 {
            outers.push((c, a, loop_));
        } else if a < 0.0 {
            holes.push((c, loop_));
        } else {
            return Err(fail(|face| Reason::LoopNoArea { face }));
        }
    }
    let mut out: Vec<Vec<Vec<Half>>> = outers.iter().map(|o| vec![o.2.clone()]).collect();
    // A probe outside the box of a loop is not inside it: ask only the others.
    let boxes: Vec<Option<Aabb2>> = outers
        .iter()
        .map(|o| loop_box(o.2.iter().map(|h| (&h.pcurve, h.range, h.shift)), eps))
        .collect();
    for (ids, hole) in holes {
        let probe = hole[0].point(0.5);
        let owner = outers
            .iter()
            .enumerate()
            .filter(|(k, (outer, _, l))| {
                // The other side of the hole's own curves cannot hold it.
                boxes[*k].is_none_or(|b| holds(&b, probe))
                    && !ids
                        .iter()
                        .any(|&i| twin[i].is_some_and(|j| outer.contains(&j)))
                    && inside([l.iter().map(|h| (&h.pcurve, h.range, h.shift))], probe)
            })
            .min_by(|a, b| a.1.1.total_cmp(&b.1.1))
            .map(|(k, _)| k)
            .ok_or_else(|| fail(|face| Reason::HoleWithoutOuter { face }))?;
        out[owner].push(hole);
    }
    Ok(out)
}
