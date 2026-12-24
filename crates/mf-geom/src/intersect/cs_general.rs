//! Subdivision of the curve against an analytic surface, using its distance
//! function `g`: on a piece `g` differs from its value at the middle of the
//! chord by at most the linear term, half the curvature term and the distance
//! of the piece from the chord.

use mf_math::Tol;

use super::arc::Arc;
use super::cs_finish::Raw;
use super::implicit::field;
use super::piece::{Piece, within};
use super::solve::{Eval, minimise};
use crate::error::GeomError;
use crate::limits::SolveOptions;
use crate::reasons::Reason;
use crate::surface::Surface;
use mf_math::{DVec3, Interval};

/// A piece deviating from straight by less than this share of the linear
/// tolerance is solved as straight.
const FLAT: f64 = 0.25;

/// Local minimum of `|g|` along the curve within `[lo, hi]`.
pub(crate) fn polish(
    curve: &Arc<DVec3>,
    surface: &Surface,
    start: f64,
    (lo, hi): (f64, f64),
    tol: &Tol,
    opts: &SolveOptions,
) -> Result<Option<Raw>, GeomError> {
    let f = |x: [f64; 3]| {
        let d = curve.derivs(x[0]);
        let mut e = Eval::new(DVec3::ZERO);
        if let Some(s) = field(surface, d[0]) {
            let slope = s.grad.dot(d[1]);
            e.r.x = s.g;
            e.j[0].x = slope;
            e.k[0][0].x = s.second(d[1]) + s.grad.dot(d[2]);
        }
        e
    };
    let s = minimise(
        1,
        f,
        [start, 0.0, 0.0],
        [lo, 0.0, 0.0],
        [hi, 0.0, 0.0],
        tol,
        opts.max_iterations,
    );
    if s.gap <= tol.linear {
        Ok(Some(Raw::new(s.x[0])))
    } else if s.converged {
        Ok(None)
    } else {
        Err(GeomError::Undecided(Reason::IterationLimit {
            limit: opts.max_iterations,
        }))
    }
}

pub(crate) fn search(
    curve: &Arc<DVec3>,
    pieces: &[Piece<DVec3>],
    surface: &Surface,
    skip: &[Interval],
    tol: &Tol,
    opts: &SolveOptions,
    out: &mut Vec<Raw>,
) -> Result<(), GeomError> {
    let mut stack: Vec<(Piece<DVec3>, usize)> =
        pieces.iter().rev().map(|p| (p.clone(), 0)).collect();
    let mut cells = 0_usize;
    while let Some((p, depth)) = stack.pop() {
        if skip.iter().any(|i| p.lo >= i.lo && p.hi <= i.hi) {
            continue;
        }
        let half = (p.b - p.a) * 0.5;
        let Some(s) = field(surface, p.a + half) else {
            return Ok(());
        };
        let reach = half.length() + p.dev;
        if s.g.abs() > reach + tol.linear {
            continue;
        }
        let bend = s.bend_bound(reach);
        let curved = 0.5 * bend * half.length_squared();
        if bend.is_finite() && s.g.abs() > s.grad.dot(half).abs() + curved + p.dev + tol.linear {
            continue;
        }
        cells += 1;
        if cells > opts.max_cells {
            return Err(GeomError::Undecided(Reason::CellLimit {
                limit: opts.max_cells,
            }));
        }
        // The slope of g along the curve cannot vanish: at most one zero.
        let monotone = bend.is_finite()
            && p.half < 1.0
            && s.grad.dot(p.axis).abs() > bend * reach + p.half + tol.angular;
        let flat = p.dev + curved <= FLAT * tol.linear;
        let last = flat || p.size() <= tol.linear;
        if monotone || last {
            let window = curve.window(p.lo, p.hi);
            let starts = [0.5 * (p.lo + p.hi), p.lo, p.hi];
            let before = out.len();
            for &start in &starts {
                out.extend(polish(curve, surface, start, window, tol, opts)?);
            }
            if last || out[before..].iter().any(|r| within(r.t, p.lo, p.hi)) {
                continue;
            }
        }
        if depth >= opts.max_depth {
            return Err(GeomError::Undecided(Reason::DepthLimit {
                limit: opts.max_depth,
            }));
        }
        for q in p.split(curve).into_iter().rev() {
            stack.push((q, depth + 1));
        }
    }
    Ok(())
}
