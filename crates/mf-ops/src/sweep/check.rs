//! Validation of profile loops: closure, orientation, crossing and nesting.

use mf_geom::{ParamCurve, SolveOptions, curve_curve_2d};
use mf_math::quad::gauss_legendre;
use mf_math::{Aabb2, DVec2, Interval, Tol};

use super::profile::{MAX_CURVES, Profile};
use super::seg::{Ring, Seg};
use crate::error::OpsError;
use crate::primitives::{bad, geom, span};

use crate::limits::MEET;

use crate::reason::Reason;
use mf_geom::Mm;

/// Gauss points per span for a loop's area: exact to degree 23.
const GAUSS_POINTS: usize = 12;
/// Times the square root of tolerance times length: how far two curves tangent
/// at a shared end may stay within tolerance of each other.
const TANGENT_REACH: f64 = 4.0;

/// Deepest bisection in the ray test.
const MAX_DEPTH: u32 = 48;

/// The loops of a profile as closed chains, outer first, not yet checked
/// against each other.
pub(super) fn rings(op: &'static str, p: &Profile, tol: &Tol) -> Result<Vec<Ring>, OpsError> {
    if !(tol.linear > 0.0 && tol.angular > 0.0) {
        return Err(bad(op, Reason::BadTolerance));
    }
    if p.outer.is_empty() || p.holes.iter().any(Vec::is_empty) {
        return Err(bad(op, Reason::EmptyLoop));
    }
    let total: usize = p.outer.len() + p.holes.iter().map(Vec::len).sum::<usize>();
    if total > MAX_CURVES {
        return Err(bad(op, Reason::TooManyCurves { limit: MAX_CURVES }));
    }
    let mut out = Vec::with_capacity(1 + p.holes.len());
    for chain in std::iter::once(&p.outer).chain(&p.holes) {
        let segs = chain
            .iter()
            .map(|c| Seg::new(op, c, tol))
            .collect::<Result<Vec<_>, _>>()?;
        let n = segs.len();
        for (i, s) in segs.iter().enumerate() {
            let next = &segs[(i + 1) % n];
            let gap = s.end().distance(next.start());
            if gap.is_nan() || gap > tol.linear {
                return Err(bad(
                    op,
                    Reason::LoopOpen {
                        first: s.element,
                        second: next.element,
                        gap: Mm(gap),
                    },
                ));
            }
        }
        out.push(Ring::new(segs));
    }
    Ok(out)
}

/// Signed area enclosed by a ring (positive counter-clockwise).
fn area(ring: &Ring) -> f64 {
    let o = ring.points.first().copied().unwrap_or_default();
    let mut sum = 0.0;
    for s in &ring.segs {
        for w in s.curve.breaks(s.range).windows(2) {
            let f = |t: f64| {
                let d = s.curve.derivs(t);
                0.5 * (d[0] - o).perp_dot(d[1])
            };
            sum += gauss_legendre(f, w[0], w[1], GAUSS_POINTS).unwrap_or(f64::NAN);
        }
    }
    sum
}

/// Checks that the rings bound a region and turns the first counter-clockwise
/// and the others clockwise.
pub(super) fn region(op: &'static str, rings: Vec<Ring>, tol: &Tol) -> Result<Vec<Ring>, OpsError> {
    crossings(op, &rings, tol)?;
    let mut out = Vec::with_capacity(rings.len());
    for (i, ring) in rings.into_iter().enumerate() {
        let a = area(&ring);
        let box_ = bounds(op, &ring)?;
        if a.is_nan() || a.abs() <= tol.linear * box_.diagonal().length() {
            return Err(bad(op, Reason::ProfileNoArea));
        }
        out.push(if (a > 0.0) == (i == 0) {
            ring
        } else {
            ring.reversed()
        });
    }
    if let Some((outer, holes)) = out.split_first() {
        for (i, hole) in holes.iter().enumerate() {
            let Some(probe) = hole.segs.first().map(Seg::middle) else {
                continue;
            };
            if !inside(op, outer, probe)? {
                return Err(bad(op, Reason::HoleOutside { hole: i }));
            }
            for (j, other) in holes.iter().enumerate() {
                if i != j && inside(op, other, probe)? {
                    return Err(bad(op, Reason::HoleInHole { hole: i, other: j }));
                }
            }
        }
    }
    Ok(out)
}

fn bounds(op: &'static str, ring: &Ring) -> Result<Aabb2, OpsError> {
    let mut b = Aabb2::EMPTY;
    for s in &ring.segs {
        b = b.union(&geom(op, s.curve.bounding_box(s.range))?);
    }
    Ok(b)
}

/// No two curves may meet, except neighbours at their shared junction.
fn crossings(op: &'static str, rings: &[Ring], tol: &Tol) -> Result<(), OpsError> {
    let mut all = Vec::new();
    for (r, ring) in rings.iter().enumerate() {
        for (i, s) in ring.segs.iter().enumerate() {
            let b = geom(op, s.curve.bounding_box(s.range))?;
            all.push((r, i, s, b));
        }
    }
    all.sort_by(|a, b| a.3.min.x.total_cmp(&b.3.min.x));
    let options = SolveOptions::default();
    for (k, &(ra, i, a, box_a)) in all.iter().enumerate() {
        for &(rb, j, b, box_b) in &all[k + 1..] {
            if box_b.min.x > box_a.max.x + tol.linear {
                break;
            }
            if !box_a.inflate(tol.linear).intersects(&box_b) {
                continue;
            }
            let found = geom(
                op,
                curve_curve_2d(&a.curve, a.range, &b.curve, b.range, tol, &options),
            )?;
            let fail = || {
                Err(bad(
                    op,
                    Reason::CurvesCross {
                        first: a.element,
                        second: b.element,
                    },
                ))
            };
            if !found.overlaps.is_empty() {
                return fail();
            }
            if found.points.is_empty() {
                continue;
            }
            // Junctions the two share, with how far from each a contact may
            // be reported.
            let mut joints = Vec::new();
            if ra == rb {
                let ring = &rings[ra];
                let n = ring.segs.len();
                for (from, to, s, t) in [(i, j, a, b), (j, i, b, a)] {
                    if (from + 1) % n == to {
                        joints.push((ring.points[to], slack(s, t, tol)?));
                    }
                }
            }
            if found
                .points
                .iter()
                .any(|h| !joints.iter().any(|&(p, d)| h.point.distance(p) <= d))
            {
                return fail();
            }
        }
    }
    Ok(())
}

/// How far from the junction of `a` and `b` their contact can reach: curves
/// that leave it at a small angle stay within tolerance over a stretch.
fn slack(a: &Seg, b: &Seg, tol: &Tol) -> Result<f64, OpsError> {
    let sine = a
        .tangent_at(a.range.hi)
        .perp_dot(b.tangent_at(b.range.lo))
        .abs();
    let length = |s: &Seg| geom("profile", s.curve.length(s.range, tol));
    let tangent = TANGENT_REACH * (tol.linear * length(a)?.min(length(b)?)).sqrt();
    Ok((MEET * tol.linear / sine)
        .min(tangent)
        .max(MEET * tol.linear))
}

fn chord(a: DVec2, b: DVec2, q: DVec2) -> bool {
    (a.y > q.y) != (b.y > q.y) && a.x + (q.y - a.y) / (b.y - a.y) * (b.x - a.x) > q.x
}

/// Parity of the crossings of the ray from `q` towards `+x` with one piece.
fn parity(op: &'static str, s: &Seg, r: Interval, q: DVec2, depth: u32) -> Result<bool, OpsError> {
    let (a, b) = (s.curve.eval(r.lo), s.curve.eval(r.hi));
    if !s.is_line() && depth < MAX_DEPTH {
        // Outside the box the chord crosses as often as the curve.
        if geom(op, s.curve.bounding_box(r))?.contains(q) {
            let m = r.mid();
            return Ok(parity(op, s, span(r.lo, m), q, depth + 1)?
                != parity(op, s, span(m, r.hi), q, depth + 1)?);
        }
    }
    Ok(chord(a, b, q))
}

fn inside(op: &'static str, ring: &Ring, q: DVec2) -> Result<bool, OpsError> {
    let n = ring.segs.len();
    let mut odd = false;
    for (i, s) in ring.segs.iter().enumerate() {
        odd ^= parity(op, s, s.range, q, 0)?;
        odd ^= chord(s.end(), ring.segs[(i + 1) % n].start(), q);
    }
    Ok(odd)
}
