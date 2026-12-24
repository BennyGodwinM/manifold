//! Clipping exact curves to both rectangles and building their pcurves.

use std::f64::consts::TAU;

use mf_math::{Aabb3, DVec2, Interval, Tol};

use super::super::curve_curve_3d;
use super::IntersectionCurve;
use super::pcurve::{Context, Track, pcurve};
use super::side::{Side, full_period};
use crate::curve::{Curve3, ParamCurve};
use crate::error::GeomError;
use crate::limits::SolveOptions;
use crate::surface::{ParamSurface, Surface};

/// Cuts closer than this share of the range are one cut.
const SAME_CUT: f64 = 1e-9;

/// Growth of a bounding box as a share of its diagonal, so that nothing on its
/// faces is lost.
const BOX_GROWTH: f64 = 0.01;
/// Arcs shorter than this many linear tolerances are not curves of their own.
const SHORTEST_ARC: f64 = 10.0;

/// A surface moving less than this per unit parameter does not move at all
/// (rounding noise of the derivative).
const FLAT_RATE: f64 = 1e-12;
/// Rounding allowance on a whole turn, in radians of curve parameter.
const TURN_SLACK: f64 = 1e-9;

/// A whole exact intersection curve, before clipping.
pub(crate) struct Exact {
    pub curve: Curve3,
    /// Part of the curve that is real: a whole turn, a ray or everything.
    pub range: Interval,
    pub tangent: bool,
}

/// Parameter range of an unbounded curve that can lie in the finite patches.
fn window(cx: &Context, curve: &Curve3, d: Interval) -> Result<Interval, GeomError> {
    if d.lo.is_finite() && d.hi.is_finite() {
        return Ok(d);
    }
    let mut range = d;
    for side in cx.sides {
        let Some(b) = side.bounds() else { continue };
        let Curve3::Line(line) = curve else { continue };
        let b: Aabb3 = b.inflate(1.0 + BOX_GROWTH * b.diagonal().length());
        let reach = b
            .corners()
            .iter()
            .map(|&c| (c - line.origin()).dot(line.direction()))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
                (lo.min(x), hi.max(x))
            });
        range.lo = range.lo.max(reach.0);
        range.hi = range.hi.min(reach.1);
    }
    Ok(range)
}

/// Lines have parameters affine in `t` on planes, cylinders and cones, so they
/// are clipped exactly, also when unbounded.
fn clip_line(cx: &Context, curve: &Curve3, mut range: Interval) -> Vec<Interval> {
    for side in cx.sides {
        let (t0, t1) = if range.lo.is_finite() && range.hi.is_finite() {
            (range.lo, range.hi)
        } else {
            (0.0, 1.0)
        };
        let uv0 = side.params(curve.eval(t0));
        let uv1 = side.unwrap(side.params(curve.eval(t1)), uv0);
        let rate = (uv1 - uv0) / (t1 - t0);
        for i in 0..2 {
            let r = side.range(i);
            let slack = side.slack(i);
            let flat = match side.periods()[i] {
                Some(_) => true,
                None => rate[i].abs() <= FLAT_RATE,
            };
            if flat {
                let mut x = DVec2::new(side.u.mid(), side.v.mid());
                for k in 0..2 {
                    if !x[k].is_finite() {
                        x[k] = 0.0;
                    }
                }
                x[i] = uv0[i];
                if side.shift_into(x).is_none() {
                    return Vec::new();
                }
                continue;
            }
            let a = t0 + (r.lo - slack - uv0[i]) / rate[i];
            let b = t0 + (r.hi + slack - uv0[i]) / rate[i];
            let exact_a = t0 + (r.lo - uv0[i]) / rate[i];
            let exact_b = t0 + (r.hi - uv0[i]) / rate[i];
            let (lo, hi) = (a.min(b), a.max(b));
            if lo > range.hi || hi < range.lo {
                return Vec::new();
            }
            range.lo = range.lo.max(exact_a.min(exact_b));
            range.hi = range.hi.min(exact_a.max(exact_b));
        }
    }
    let mut cuts = vec![range.lo, range.hi];
    for side in cx.sides {
        for s in side.singular_points() {
            let t = curve.closest_point(s, cx.tol);
            if t.distance <= cx.tol.linear && t.t > range.lo && t.t < range.hi {
                cuts.push(t.t);
            }
        }
    }
    cuts.sort_by(f64::total_cmp);
    cuts.windows(2)
        .filter(|w| w[1] - w[0] > SHORTEST_ARC * cx.tol.linear)
        .map(|w| Interval { lo: w[0], hi: w[1] })
        .collect()
}

/// Parameters at which the curve may leave a rectangle.
fn breakpoints(cx: &Context, curve: &Curve3, range: Interval) -> Result<Vec<f64>, GeomError> {
    let mut cuts = Vec::new();
    let around = curve.bounding_box(range)?;
    for side in cx.sides {
        for (i, period) in side.periods().into_iter().enumerate() {
            let r = side.range(i);
            let mut values = Vec::new();
            if r.lo.is_finite() {
                values.push(r.lo);
            }
            if r.hi.is_finite() && !(period.is_some() && full_period(r)) {
                values.push(r.hi);
            }
            for x in values {
                let edge = if i == 0 {
                    side.surface.iso_curve_v(x)
                } else {
                    side.surface.iso_curve_u(x)
                };
                let edge = match edge {
                    Ok(e) => e,
                    Err(GeomError::Degenerate(_)) => continue,
                    Err(e) => return Err(e),
                };
                // The other coordinate, cut to what can reach the curve.
                let other = side.range(1 - i);
                let mut span = other;
                if let Surface::Cone(c) = &side.surface
                    && i == 0
                {
                    span = Interval {
                        lo: c.iso_v_param(other.lo),
                        hi: c.iso_v_param(other.hi),
                    };
                }
                if !(span.lo.is_finite() && span.hi.is_finite()) {
                    let Curve3::Line(l) = &edge else { continue };
                    let b = around.inflate(1.0);
                    let reach = b
                        .corners()
                        .iter()
                        .map(|&c| (c - l.origin()).dot(l.direction()).abs())
                        .fold(0.0, f64::max);
                    span = Interval {
                        lo: span.lo.max(-reach),
                        hi: span.hi.min(reach),
                    };
                }
                if span.lo.is_nan() || span.hi.is_nan() || span.lo >= span.hi {
                    continue;
                }
                let hit = curve_curve_3d(curve, range, &edge, span, cx.tol, cx.opts)?;
                cuts.extend(hit.points.iter().map(|h| h.t_a));
                cuts.extend(hit.overlaps.iter().flat_map(|o| [o.a.lo, o.a.hi]));
            }
        }
        for s in side.singular_points() {
            let t = curve.closest_point(s, cx.tol);
            if t.distance <= cx.tol.linear {
                let mut x = t.t;
                if curve.is_periodic() {
                    x = range.lo + (x - range.lo).rem_euclid(TAU);
                }
                if range.contains_exact(x) {
                    cuts.push(x);
                }
            }
        }
    }
    Ok(cuts)
}

/// Whether the parameters jump (at a seam) between the two sides of `t`.
fn jumps(cx: &Context, curve: &Curve3, left: Interval, right: Interval) -> bool {
    cx.sides.iter().any(|side| {
        let (Some(a), Some(b)) = (
            Track::new(side, curve, left),
            Track::new(side, curve, right),
        ) else {
            return true;
        };
        let p = side.eval(a.at(left.hi));
        let d = a.at(left.hi) - b.at(right.lo);
        let singular = side
            .singular_points()
            .iter()
            .any(|s| s.distance(p) <= SHORTEST_ARC * cx.tol.linear);
        singular
            || (0..2).any(|i| side.periods()[i].is_some_and(|period| d[i].abs() > 0.5 * period))
    })
}

/// The kept pieces of a bounded curve.
fn clip_bounded(cx: &Context, curve: &Curve3, range: Interval) -> Result<Vec<Interval>, GeomError> {
    // An arc of a closed curve is clipped as any other bounded range: only a
    // whole turn may be joined round from its end to its start.
    let periodic = curve.is_periodic() && range.length() >= TAU - TURN_SLACK;
    let mut cuts = breakpoints(cx, curve, range)?;
    let small = SAME_CUT * range.length();
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() <= small);
    let mut pieces = Vec::new();
    if periodic {
        if cuts.len() > 1 && cuts[cuts.len() - 1] - cuts[0] >= TAU - small {
            cuts.pop();
        }
        if cuts.is_empty() {
            pieces.push(range);
        }
        for i in 0..cuts.len() {
            let lo = cuts[i];
            let hi = if i + 1 < cuts.len() {
                cuts[i + 1]
            } else {
                cuts[0] + TAU
            };
            pieces.push(Interval { lo, hi });
        }
    } else {
        cuts.retain(|&t| t > range.lo + small && t < range.hi - small);
        cuts.insert(0, range.lo);
        cuts.push(range.hi);
        pieces.extend(cuts.windows(2).map(|w| Interval { lo: w[0], hi: w[1] }));
    }
    pieces.retain(|p| {
        let m = curve.eval(p.mid());
        cx.sides.iter().all(|s| s.shift_into(s.params(m)).is_some())
    });
    // Join pieces split by a break that no parameter jumps across.
    let mut joined: Vec<Interval> = Vec::new();
    for p in pieces {
        match joined.last_mut() {
            Some(last) if (last.hi - p.lo).abs() <= small && !jumps(cx, curve, *last, p) => {
                last.hi = p.hi;
            }
            _ => joined.push(p),
        }
    }
    if periodic && joined.len() > 1 {
        let (first, last) = (joined[0], joined[joined.len() - 1]);
        if (last.hi - TAU - first.lo).abs() <= small && !jumps(cx, curve, last, first) {
            joined[0] = Interval {
                lo: last.lo - TAU,
                hi: first.hi,
            };
            joined.pop();
        }
    }
    // A single piece covering the whole turn is closed wherever it starts.
    if periodic && joined.len() == 1 && joined[0].length() >= TAU - small {
        let p = joined[0];
        if !jumps(cx, curve, p, p) {
            joined[0] = range;
        }
    }
    joined
        .retain(|p| curve.eval(p.lo).distance(curve.eval(p.mid())) > SHORTEST_ARC * cx.tol.linear);
    Ok(joined)
}

/// Clips an exact curve and builds the records.
pub(crate) fn finish(
    sides: &[Side; 2],
    exact: &Exact,
    tol: &Tol,
    opts: &SolveOptions,
    out: &mut Vec<IntersectionCurve>,
) -> Result<(), GeomError> {
    let cx = Context { sides, tol, opts };
    let curve = &exact.curve;
    let range = window(&cx, curve, exact.range)?;
    if range.lo > range.hi {
        return Ok(());
    }
    let pieces = if matches!(curve, Curve3::Line(_)) {
        clip_line(&cx, curve, range)
    } else {
        clip_bounded(&cx, curve, range)?
    };
    for p in pieces {
        let (pcurve_a, range_a) = pcurve(&cx, &sides[0], curve, p)?;
        let (pcurve_b, range_b) = pcurve(&cx, &sides[1], curve, p)?;
        let finite = p.lo.is_finite() && p.hi.is_finite();
        out.push(IntersectionCurve {
            curve: curve.clone(),
            range: p,
            closed: finite && curve.eval(p.lo).distance(curve.eval(p.hi)) <= tol.linear,
            pcurve_a,
            range_a,
            pcurve_b,
            range_b,
            tangent: exact.tangent,
        });
    }
    Ok(())
}
