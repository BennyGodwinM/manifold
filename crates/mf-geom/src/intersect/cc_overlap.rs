//! Stretches where two curves coincide.
//!
//! Lines, conics and polynomial spans that share a stretch share it up to an
//! end of a range or a knot of one of them. So the first curve is cut at those
//! places and each part is either wholly on the second curve or not at all.

use mf_math::{Interval, Tol};

use super::CurveOverlap;
use super::arc::{Arc, Shape};
use super::piece::{Piece, project};
use crate::point::Point;

/// Tolerances of length below which a piece is no overlap: each of its ends
/// may be off by one.
const SHORTEST: f64 = 2.0;

/// Fewest and most samples checking an overlap; the degrees of the two curves
/// set the number between them.
const SAMPLE_RANGE: (usize, usize) = (17, 65);

fn degree<P: Point>(arc: &Arc<P>) -> usize {
    match &arc.shape {
        Shape::Line { .. } => 1,
        Shape::Conic(_) => 4,
        Shape::Nurbs(n) => n.degree(),
    }
}

/// Parameters of `a` where an end or knot of `b` lies on it.
fn cuts<P: Point>(a: &Arc<P>, pa: &[Piece<P>], b: &Arc<P>, tol: &Tol) -> Vec<f64> {
    let mut out = vec![a.range.lo, a.range.hi];
    out.extend(&a.knots);
    for &t in [b.range.lo, b.range.hi].iter().chain(&b.knots) {
        let p = b.eval(t);
        if let Some((s, gap)) = project(a, pa, p, tol)
            && gap <= tol.linear
        {
            out.push(s);
        }
    }
    out.sort_by(f64::total_cmp);
    let mut merged: Vec<f64> = Vec::new();
    for s in out {
        match merged.last_mut() {
            Some(last) if s - *last <= a.slack(s, tol) => {
                if s == a.range.hi {
                    *last = s;
                }
            }
            _ => merged.push(s),
        }
    }
    merged
}

/// The overlap over `[lo, hi]` of `a`, if all of it lies on `b`.
#[allow(clippy::too_many_arguments)]
fn test<P: Point>(
    a: &Arc<P>,
    b: &Arc<P>,
    pb: &[Piece<P>],
    lo: f64,
    hi: f64,
    tol: &Tol,
) -> Option<CurveOverlap> {
    let at = |f: f64| {
        let p = a.eval(lo + (hi - lo) * f);
        let (t, gap) = project(b, pb, p, tol)?;
        (gap <= tol.linear).then_some((t, p))
    };
    at(0.5)?;
    at(0.0)?;
    at(1.0)?;
    let n = (2 * degree(a) * degree(b) + 3).clamp(SAMPLE_RANGE.0, SAMPLE_RANGE.1);
    let mut samples = Vec::with_capacity(n);
    let mut length = 0.0;
    for i in 0..n {
        let (t, p) = at(i as f64 / (n - 1) as f64)?;
        if let Some(&(_, q)) = samples.last() {
            length += (p - q).length();
        }
        samples.push((t, p));
    }
    if length <= SHORTEST * tol.linear {
        return None;
    }
    // Unwrap the parameters on b; they must run one way.
    let mid = samples[n / 2].0;
    let mut ts = vec![0.0; n];
    ts[n / 2] = mid;
    for i in n / 2 + 1..n {
        ts[i] = ts[i - 1] + b.step(ts[i - 1], samples[i].0);
    }
    for i in (0..n / 2).rev() {
        ts[i] = ts[i + 1] + b.step(ts[i + 1], samples[i].0);
    }
    let same = ts[n - 1] > ts[0];
    let backwards = |w: &[f64]| (w[1] - w[0]) * if same { 1.0 } else { -1.0 } < -b.slack(mid, tol);
    if ts.windows(2).any(backwards) {
        return None;
    }
    let snap = |t: f64| {
        let slack = b.slack(b.range.clamp(t), tol);
        if t <= b.range.lo + slack {
            b.range.lo
        } else if t >= b.range.hi - slack {
            b.range.hi
        } else {
            t
        }
    };
    let ib = Interval::new(snap(ts[0]), snap(ts[n - 1]));
    Some(CurveOverlap {
        a: Interval { lo, hi },
        b: ib,
        same_direction: same,
    })
}

pub(crate) fn overlaps<P: Point>(
    a: &Arc<P>,
    pa: &[Piece<P>],
    b: &Arc<P>,
    pb: &[Piece<P>],
    tol: &Tol,
) -> Vec<CurveOverlap> {
    let mut out: Vec<CurveOverlap> = Vec::new();
    for w in cuts(a, pa, b, tol).windows(2) {
        let Some(o) = test(a, b, pb, w[0], w[1], tol) else {
            continue;
        };
        if let Some(last) = out.last_mut()
            && last.a.hi == o.a.lo
            && last.same_direction == o.same_direction
        {
            let (end, start) = if o.same_direction {
                (last.b.hi, o.b.lo)
            } else {
                (last.b.lo, o.b.hi)
            };
            if (end - start).abs() <= 2.0 * b.slack(start, tol) {
                last.a.hi = o.a.hi;
                last.b = last.b.union(&o.b);
                continue;
            }
        }
        out.push(o);
    }
    out
}
