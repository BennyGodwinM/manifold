//! Subdivision of curve pieces against Bezier patches.

use mf_math::{Aabb3, DVec3, Interval, Tol};

use super::arc::Arc;
use super::cs_finish::Raw;
use super::patch::{Patch, extent};
use super::piece::{Piece, within};
use super::solve::{Eval, minimise};
use crate::error::GeomError;
use crate::limits::SolveOptions;
use crate::reasons::Reason;
use crate::surface::{NurbsSurface, ParamSurface};

/// A piece deviating from straight by less than this share of the linear
/// tolerance is solved as straight.
const FLAT: f64 = 0.25;

const NARROW: f64 = 0.35;

/// Points whose hull, widened by the returned radius, holds the piece.
fn hull(p: &Piece<DVec3>) -> (Vec<DVec3>, f64) {
    match &p.hom {
        Some(c) => (c.iter().map(|h| h.point()).collect(), 0.0),
        None => (vec![p.a, p.b], p.dev),
    }
}

/// Whether some direction separates the two by more than the tolerance.
fn apart(p: &Piece<DVec3>, q: &Patch, tol: &Tol) -> bool {
    let (points, r) = hull(p);
    let reach = r + tol.linear;
    if !Aabb3::from_points(points.iter().copied())
        .inflate(reach)
        .intersects(&q.bounds)
    {
        return true;
    }
    let across = p.axis.cross(q.normal);
    [
        q.normal,
        across.normalize_or_zero(),
        p.axis.cross(across).normalize_or_zero(),
    ]
    .into_iter()
    .filter(|a| *a != DVec3::ZERO)
    .any(|axis| {
        let (a, b) = (extent(&points, axis), extent(&q.points, axis));
        a.0 - b.1 > reach || b.0 - a.1 > reach
    })
}

#[allow(clippy::too_many_arguments)]
fn polish(
    curve: &Arc<DVec3>,
    surface: &NurbsSurface,
    start: [f64; 3],
    lo: [f64; 3],
    hi: [f64; 3],
    tol: &Tol,
    opts: &SolveOptions,
) -> Result<Option<Raw>, GeomError> {
    let f = |x: [f64; 3]| {
        let c = curve.derivs(x[0]);
        let s = surface.derivs(x[1], x[2]);
        let mut e = Eval::new(c[0] - s.p);
        e.j = [c[1], -s.du, -s.dv];
        e.k[0][0] = c[2];
        e.k[1][1] = -s.duu;
        e.k[1][2] = -s.duv;
        e.k[2][2] = -s.dvv;
        e
    };
    let s = minimise(3, f, start, lo, hi, tol, opts.max_iterations);
    if s.gap <= tol.linear {
        Ok(Some(Raw {
            uv: Some((s.x[1], s.x[2])),
            ..Raw::new(s.x[0])
        }))
    } else if s.converged {
        Ok(None)
    } else {
        Err(GeomError::Undecided(Reason::IterationLimit {
            limit: opts.max_iterations,
        }))
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn search(
    curve: &Arc<DVec3>,
    pieces: &[Piece<DVec3>],
    surface: &NurbsSurface,
    patches: &[Patch],
    skip: &[Interval],
    tol: &Tol,
    opts: &SolveOptions,
    out: &mut Vec<Raw>,
) -> Result<(), GeomError> {
    let mut stack = Vec::new();
    for p in pieces.iter().rev() {
        for q in patches.iter().rev() {
            stack.push((p.clone(), q.clone(), 0_usize));
        }
    }
    let (du, dv) = surface.domain();
    let mut cells = 0_usize;
    let flat = FLAT * tol.linear;
    while let Some((p, q, depth)) = stack.pop() {
        if skip.iter().any(|i| p.lo >= i.lo && p.hi <= i.hi) || apart(&p, &q, tol) {
            continue;
        }
        cells += 1;
        if cells > opts.max_cells {
            return Err(GeomError::Undecided(Reason::CellLimit {
                limit: opts.max_cells,
            }));
        }
        let crossing = p.half <= NARROW
            && q.spread <= NARROW
            && p.axis.dot(q.normal).abs() > (p.half + q.spread + tol.angular).sin();
        let straight = p.dev <= flat && q.thickness <= flat && q.normal != DVec3::ZERO;
        let last = straight || p.size().max(q.size()) <= tol.linear;
        if crossing || last {
            let (tlo, thi) = curve.window(p.lo, p.hi);
            let (wu, wv) = (q.u.hi - q.u.lo, q.v.hi - q.v.lo);
            let lo = [tlo, (q.u.lo - wu).max(du.lo), (q.v.lo - wv).max(dv.lo)];
            let hi = [thi, (q.u.hi + wu).min(du.hi), (q.v.hi + wv).min(dv.hi)];
            let mid = [0.5 * (p.lo + p.hi), q.u.mid(), q.v.mid()];
            let starts = [mid, [p.lo, mid[1], mid[2]], [p.hi, mid[1], mid[2]]];
            let used = if crossing && !last { 1 } else { starts.len() };
            let before = out.len();
            for &start in &starts[..used] {
                out.extend(polish(curve, surface, start, lo, hi, tol, opts)?);
            }
            let mine = |r: &Raw| {
                within(r.t, p.lo, p.hi)
                    && r.uv.is_some_and(|(u, v)| {
                        within(u, q.u.lo, q.u.hi) && within(v, q.v.lo, q.v.hi)
                    })
            };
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
            for half in p.split(curve).into_iter().rev() {
                stack.push((half, q.clone(), depth + 1));
            }
        } else {
            for half in q.split().into_iter().rev() {
                stack.push((p.clone(), half, depth + 1));
            }
        }
    }
    Ok(())
}
