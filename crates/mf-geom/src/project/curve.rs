//! Curve projection: exact ellipse foot point and NURBS search.

use mf_math::Interval;

use super::CurveProjection;
use crate::curve::{Nurbs, ParamCurve};
use crate::limits::{ROUNDING_ULPS, SolveOptions};
use crate::point::{Point, angle_between};

/// Rounding units within which two values or two distances are the same.
const SAME_VALUE: f64 = 4.0 * f64::EPSILON;
/// Rounding units of a parameter step below which the iteration has stalled.
const STALLED: f64 = 2.0 * f64::EPSILON;

/// Newton steps for the foot on an ellipse; it converges in a few from the
/// start used.
const FOOT_STEPS: usize = 8;

/// Eccentric angle of the point of the ellipse `(a cos t, b sin t)` closest to
/// `(y0, y1)`. Ties (query on an axis of symmetry) are broken towards positive
/// coordinates.
pub(crate) fn ellipse_foot(a: f64, b: f64, y0: f64, y1: f64) -> f64 {
    if (a - b).abs() <= SAME_VALUE * a.max(b) {
        return if y0 == 0.0 && y1 == 0.0 {
            0.0
        } else {
            y1.atan2(y0)
        };
    }
    if a < b {
        return std::f64::consts::FRAC_PI_2 - ellipse_foot(b, a, y1, y0);
    }
    let (z0, z1) = (y0.abs(), y1.abs());
    let (x0, x1) = if z1 > 0.0 && z0 > 0.0 {
        // Eberly: bisection on the Lagrange multiplier.
        let (n0, n1) = (z0 / a, z1 / b);
        let ratio = (a / b) * (a / b);
        let g = n0 * n0 + n1 * n1 - 1.0;
        if g == 0.0 {
            (z0, z1)
        } else {
            let m = ratio * n0;
            let mut lo = n1 - 1.0;
            let mut hi = if g < 0.0 { 0.0 } else { m.hypot(n1) - 1.0 };
            let mut s = 0.5 * (lo + hi);
            while s > lo && s < hi {
                let (p, q) = (m / (s + ratio), n1 / (s + 1.0));
                let g = p * p + q * q - 1.0;
                if g > 0.0 {
                    lo = s;
                } else if g < 0.0 {
                    hi = s;
                } else {
                    break;
                }
                s = 0.5 * (lo + hi);
            }
            (ratio * z0 / (s + ratio), z1 / (s + 1.0))
        }
    } else if z1 > 0.0 {
        (0.0, b)
    } else {
        let numer = a * z0;
        let denom = a * a - b * b;
        if numer < denom {
            let x = numer / denom;
            (a * x, b * (1.0 - x * x).max(0.0).sqrt())
        } else {
            (a, 0.0)
        }
    };
    let x0 = if y0 < 0.0 { -x0 } else { x0 };
    let x1 = if y1 < 0.0 { -x1 } else { x1 };
    // Newton polish of the orthogonality condition.
    let f = |t: f64| {
        let (s, c) = t.sin_cos();
        let value = (b * b - a * a) * s * c + a * y0 * s - b * y1 * c;
        let slope = (b * b - a * a) * (c * c - s * s) + a * y0 * c + b * y1 * s;
        (value, slope)
    };
    let mut t = (x1 / b).atan2(x0 / a);
    for _ in 0..FOOT_STEPS {
        let (value, slope) = f(t);
        let next = t - value / slope;
        if !(slope > 0.0 && f(next).0.abs() < value.abs()) {
            break;
        }
        t = next;
    }
    t
}

/// Safeguarded Newton on `(C - p) · C' = 0` inside `[a, b]`, which lies in the
/// knot span `span`.
fn polish<P: Point>(
    curve: &Nurbs<P>,
    p: P,
    span: usize,
    (mut a, mut b): (f64, f64),
    mut t: f64,
    max_iterations: usize,
) -> CurveProjection<P> {
    let ends = [a, b];
    let at = |t: f64| curve.derivs_in_span(t, span);
    let mut best = CurveProjection::new(t, at(t)[0], p);
    // A seed on a bracket end may sit on a point of zero speed, where the
    // condition holds trivially; search from inside.
    if a < b && (t <= a || t >= b) {
        t = 0.5 * a + 0.5 * b;
    }
    for _ in 0..max_iterations {
        let d = at(t);
        let r = d[0] - p;
        let distance = r.length();
        if distance < best.distance {
            best = CurveProjection {
                t,
                point: d[0],
                distance,
            };
        }
        let f = r.dot(d[1]);
        if f == 0.0 || a >= b {
            break;
        }
        if f > 0.0 {
            b = t;
        } else {
            a = t;
        }
        let slope = d[1].dot(d[1]) + r.dot(d[2]);
        let mut next = t - f / slope;
        if !(slope > 0.0 && next > a && next < b) {
            next = 0.5 * a + 0.5 * b;
        }
        if (next - t).abs() <= STALLED * t.abs().max(b.abs()) || next == a || next == b {
            // Keep the last iterate: it satisfies orthogonality best.
            let last = CurveProjection::new(next, at(next)[0], p);
            if last.distance <= best.distance * (1.0 + SAME_VALUE) {
                best = last;
            }
            break;
        }
        t = next;
    }
    // A minimum at a span end is reported at the end itself, not a rounding
    // step inside it.
    for end in ends {
        let there = CurveProjection::new(end, at(end)[0], p);
        if there.distance <= best.distance * (1.0 + ROUNDING_ULPS * f64::EPSILON)
            && (end - best.t).abs()
                <= ROUNDING_ULPS
                    * ROUNDING_ULPS
                    * f64::EPSILON
                    * (ends[1] - ends[0]).abs().max(end.abs())
        {
            best = there;
        }
    }
    best
}

/// Sample parameters of one knot span: evenly spaced, then halved wherever the
/// tangent turns by more than a sixteenth of a half turn, so that both branches
/// of a hairpin are seen.
fn samples<P: Point>(curve: &Nurbs<P>, span: usize, (a, b): (f64, f64), n: usize) -> Vec<f64> {
    const DEPTH: usize = 10;
    let turn_limit = std::f64::consts::PI / 16.0;
    let tangent = |t: f64| curve.derivs_in_span(t, span)[1];
    let mut out = vec![a];
    let mut from = tangent(a);
    let mut stack: Vec<(f64, usize)> = (1..=n)
        .rev()
        .map(|i| {
            let t = if i == n {
                b
            } else {
                a + (b - a) * i as f64 / n as f64
            };
            (t, 0)
        })
        .collect();
    while let Some((t, depth)) = stack.pop() {
        let prev = out[out.len() - 1];
        let mid = 0.5 * prev + 0.5 * t;
        let to = tangent(t);
        if depth < DEPTH && mid > prev && mid < t && angle_between(from, to) > turn_limit {
            stack.push((t, depth + 1));
            stack.push((mid, depth + 1));
        } else {
            out.push(t);
            from = to;
        }
    }
    out
}

/// Deterministic multi-start search over the whole curve, one knot span at a
/// time so that kinks do not mislead the iteration.
pub(crate) fn nurbs_curve<P: Point>(
    curve: &Nurbs<P>,
    p: P,
    options: &SolveOptions,
) -> CurveProjection<P> {
    struct Seed {
        distance: f64,
        span: usize,
        bracket: (f64, f64),
        t: f64,
    }
    let domain: Interval = curve.domain();
    let per_span = options.curve_samples.max(2 * (curve.degree() + 1));
    let mut seeds = Vec::new();
    for w in curve.breaks(domain).windows(2) {
        let span = curve.span_of(w[0]);
        // A span collapsed to a point would only yield seeds that differ by
        // rounding noise and crowd out real ones.
        if curve.is_point_span(span) {
            seeds.push(Seed {
                distance: (curve.derivs_in_span(w[0], span)[0] - p).length(),
                span,
                bracket: (w[0], w[0]),
                t: w[0],
            });
            continue;
        }
        let ts = samples(curve, span, (w[0], w[1]), per_span);
        let last = ts.len() - 1;
        // Distance and the sign of its derivative at every sample.
        let (d, f): (Vec<f64>, Vec<f64>) = ts
            .iter()
            .map(|&t| {
                let c = curve.derivs_in_span(t, span);
                ((c[0] - p).length(), (c[0] - p).dot(c[1]))
            })
            .unzip();
        for i in 0..=last {
            if (i == 0 || d[i] <= d[i - 1]) && (i == last || d[i] < d[i + 1]) {
                seeds.push(Seed {
                    distance: d[i],
                    span,
                    bracket: (ts[i.saturating_sub(1)], ts[(i + 1).min(last)]),
                    t: ts[i],
                });
            }
            // A minimum inside an interval that the samples do not reveal.
            if i < last && f[i] < 0.0 && f[i + 1] > 0.0 {
                seeds.push(Seed {
                    distance: d[i].min(d[i + 1]),
                    span,
                    bracket: (ts[i], ts[i + 1]),
                    t: 0.5 * ts[i] + 0.5 * ts[i + 1],
                });
            }
        }
    }
    // Stable sort: ties keep parameter order.
    seeds.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    seeds.truncate(options.max_candidates.max(1));
    let mut best: Option<CurveProjection<P>> = None;
    for s in seeds {
        let r = polish(curve, p, s.span, s.bracket, s.t, options.max_iterations);
        if best.is_none_or(|b| r.distance < b.distance) {
            best = Some(r);
        }
    }
    best.unwrap_or_else(|| CurveProjection::new(domain.lo, curve.eval(domain.lo), p))
}
