//! Subdivision search for curve-curve contacts.

use mf_math::Tol;

use super::CurveOverlap;
use super::arc::{Arc, line_angle, v3};
use super::cc_finish::Raw;
use super::piece::{Piece, closest_on_chords, segment_gap, within};
use super::solve::{Eval, minimise};
use crate::error::GeomError;
use crate::limits::SolveOptions;
use crate::point::Point;
use crate::reasons::Reason;

/// A piece deviating from straight by less than this share of the linear
/// tolerance is solved as straight.
const FLAT: f64 = 0.25;

/// Widest tangent cone for which disjoint cones prove a single crossing.
const NARROW: f64 = 0.35;

/// Local minimum of the distance between the curves inside the boxes.
pub(crate) fn polish<P: Point>(
    a: &Arc<P>,
    b: &Arc<P>,
    start: (f64, f64),
    (alo, ahi): (f64, f64),
    (blo, bhi): (f64, f64),
    tol: &Tol,
    opts: &SolveOptions,
) -> Result<Option<Raw>, GeomError> {
    let f = |x: [f64; 3]| {
        let (p, q) = (a.derivs(x[0]), b.derivs(x[1]));
        let mut e = Eval::new(v3(p[0]) - v3(q[0]));
        e.j[0] = v3(p[1]);
        e.j[1] = -v3(q[1]);
        e.k[0][0] = v3(p[2]);
        e.k[1][1] = -v3(q[2]);
        e
    };
    let s = minimise(
        2,
        f,
        [start.0, start.1, 0.0],
        [alo, blo, 0.0],
        [ahi, bhi, 0.0],
        tol,
        opts.max_iterations,
    );
    if s.gap <= tol.linear {
        Ok(Some(Raw::new(s.x[0], s.x[1], s.gap)))
    } else if s.converged {
        Ok(None)
    } else {
        Err(GeomError::Undecided(Reason::IterationLimit {
            limit: opts.max_iterations,
        }))
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn search<P: Point>(
    a: &Arc<P>,
    b: &Arc<P>,
    pa: &[Piece<P>],
    pb: &[Piece<P>],
    overlaps: &[CurveOverlap],
    tol: &Tol,
    opts: &SolveOptions,
    out: &mut Vec<Raw>,
) -> Result<(), GeomError> {
    let mut stack = Vec::new();
    for p in pa.iter().rev() {
        for q in pb.iter().rev() {
            stack.push((p.clone(), q.clone(), 0_usize));
        }
    }
    let mut cells = 0_usize;
    let flat = FLAT * tol.linear;
    while let Some((p, q, depth)) = stack.pop() {
        if segment_gap(p.a, p.b, q.a, q.b) > p.dev + q.dev + tol.linear {
            continue;
        }
        let covered = overlaps
            .iter()
            .any(|o| p.lo >= o.a.lo && p.hi <= o.a.hi && q.lo >= o.b.lo && q.hi <= o.b.hi);
        if covered {
            continue;
        }
        cells += 1;
        if cells > opts.max_cells {
            return Err(GeomError::Undecided(Reason::CellLimit {
                limit: opts.max_cells,
            }));
        }
        let crossing = p.half <= NARROW
            && q.half <= NARROW
            && line_angle(p.axis, q.axis) > p.half + q.half + tol.angular;
        let straight = p.dev <= flat && q.dev <= flat;
        let last = straight || p.size().max(q.size()) <= tol.linear;
        if crossing || last {
            let (aw, bw) = (a.window(p.lo, p.hi), b.window(q.lo, q.hi));
            let (am, bm) = (0.5 * (p.lo + p.hi), 0.5 * (q.lo + q.hi));
            let (x, y) = closest_on_chords(p.a, p.b, q.a, q.b);
            let starts = [
                (p.lo + (p.hi - p.lo) * x, q.lo + (q.hi - q.lo) * y),
                (am, bm),
                (p.lo, q.lo),
                (p.lo, q.hi),
                (p.hi, q.lo),
                (p.hi, q.hi),
            ];
            let used = if crossing && !last { 2 } else { starts.len() };
            let before = out.len();
            for &start in &starts[..used] {
                out.extend(polish(a, b, start, aw, bw, tol, opts)?);
            }
            // A crossing not yet found is looked for in smaller pieces; only
            // straight ones are trusted to hold none.
            let mine = |r: &Raw| within(r.s, p.lo, p.hi) && within(r.t, q.lo, q.hi);
            if last || out[before..].iter().any(mine) {
                continue;
            }
        }
        if depth >= opts.max_depth {
            return Err(GeomError::Undecided(Reason::DepthLimit {
                limit: opts.max_depth,
            }));
        }
        if p.size() >= q.size() {
            for half in p.split(a).into_iter().rev() {
                stack.push((half, q.clone(), depth + 1));
            }
        } else {
            for half in q.split(b).into_iter().rev() {
                stack.push((p.clone(), half, depth + 1));
            }
        }
    }
    Ok(())
}
