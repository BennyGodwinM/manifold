//! The curve-curve driver: collects candidate contacts, merges those belonging
//! to one contact and classifies them.

use mf_math::{Interval, Tol};

use super::arc::{Arc, Source, line_angle};
use super::cc_general::search;
use super::piece::{pieces, project};
use super::{CurveCurve, CurveHit, CurveOverlap, HitKind, cc_closed, cc_overlap};
use crate::error::GeomError;
use crate::limits::SolveOptions;
use crate::point::Point;

/// Of the sagitta: an arc of curvature `k` leaves its tangent by `tol` after an
/// angle of `sqrt(2 tol k)`.
const SAGITTA: f64 = 2.0;

/// A candidate contact.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Raw {
    pub s: f64,
    pub t: f64,
    pub gap: f64,
    /// Known to be tangential.
    pub tangent: bool,
}

impl Raw {
    pub fn new(s: f64, t: f64, gap: f64) -> Self {
        Raw {
            s,
            t,
            gap,
            tangent: false,
        }
    }
}

pub(crate) fn intersect<C: Source>(
    a: &C,
    range_a: Interval,
    b: &C,
    range_b: Interval,
    tol: &Tol,
    opts: &SolveOptions,
    closed: bool,
) -> Result<CurveCurve<C::Pt>, GeomError> {
    let a = Arc::new(a, range_a, tol)?;
    let b = Arc::new(b, range_b, tol)?;
    let pa = pieces(&a, &[])?;
    let pb = pieces(&b, &[])?;
    let overlaps = cc_overlap::overlaps(&a, &pa, &b, &pb, tol);

    let mut raws = Vec::new();
    // Contacts at range ends.
    for s in [a.range.lo, a.range.hi] {
        if let Some((t, gap)) = project(&b, &pb, a.eval(s), tol)
            && gap <= tol.linear
        {
            raws.push(Raw::new(s, t, gap));
        }
    }
    for t in [b.range.lo, b.range.hi] {
        if let Some((s, gap)) = project(&a, &pa, b.eval(t), tol)
            && gap <= tol.linear
        {
            raws.push(Raw::new(s, t, gap));
        }
    }
    let solved = closed && cc_closed::solve(&a, &b, tol, opts, &mut raws)?;
    if !solved {
        let cuts_a: Vec<f64> = overlaps.iter().flat_map(|o| [o.a.lo, o.a.hi]).collect();
        let cuts_b: Vec<f64> = overlaps.iter().flat_map(|o| [o.b.lo, o.b.hi]).collect();
        let pa = pieces(&a, &cuts_a)?;
        let pb = pieces(&b, &cuts_b)?;
        search(&a, &b, &pa, &pb, &overlaps, tol, opts, &mut raws)?;
    }
    let points = merge(&a, &b, raws, &overlaps, tol);
    Ok(CurveCurve { points, overlaps })
}

/// Whether the curves stay within tolerance from one contact to the other.
fn connected<P: Point>(a: &Arc<P>, b: &Arc<P>, x: &Raw, y: &Raw, tol: &Tol) -> bool {
    let (ds, dt) = (a.step(x.s, y.s), b.step(x.t, y.t));
    let span = |x: f64, d: f64| (x.min(x + d), x.max(x + d));
    let ((alo, ahi), (blo, bhi)) = (span(x.s, ds), span(x.t, dt));
    [0.5, 0.25, 0.75, 0.125, 0.875].into_iter().all(|f| {
        let (s, t) = (x.s + ds * f, x.t + dt * f);
        let on_b = b.local(a.eval(a.wrapped(s)), blo, bhi, t, tol).1;
        let on_a = a.local(b.eval(b.wrapped(t)), alo, ahi, s, tol).1;
        on_b <= tol.linear && on_a <= tol.linear
    })
}

fn inside(i: Interval, x: f64, slack: f64) -> bool {
    x >= i.lo - slack && x <= i.hi + slack
}

fn merge<P: Point>(
    a: &Arc<P>,
    b: &Arc<P>,
    raws: Vec<Raw>,
    overlaps: &[CurveOverlap],
    tol: &Tol,
) -> Vec<CurveHit<P>> {
    let mut kept: Vec<Raw> = raws
        .into_iter()
        .filter_map(|r| {
            let s = a.normalise(r.s, tol)?;
            let t = b.normalise(r.t, tol)?;
            let covered = overlaps.iter().any(|o| {
                inside(o.a, s, 2.0 * a.slack(s, tol)) && inside(o.b, t, 2.0 * b.slack(t, tol))
            });
            (!covered).then_some(Raw { s, t, ..r })
        })
        .collect();
    kept.sort_by(|x, y| x.s.total_cmp(&y.s).then(x.t.total_cmp(&y.t)));

    let mut clusters: Vec<Vec<Raw>> = Vec::new();
    for r in kept {
        // Every cluster this contact touches becomes one.
        let mut joined = vec![r];
        let mut rest = Vec::with_capacity(clusters.len());
        for c in clusters {
            let ends = [c.first(), c.last()];
            if ends.iter().flatten().any(|m| connected(a, b, m, &r, tol)) {
                joined.splice(0..0, c);
            } else {
                rest.push(c);
            }
        }
        rest.push(joined);
        clusters = rest;
    }

    let mut hits: Vec<CurveHit<P>> = clusters
        .into_iter()
        .filter_map(|c| {
            let forced = c.iter().any(|r| r.tangent);
            let best = c.iter().min_by(|x, y| {
                (!x.tangent && forced)
                    .cmp(&(!y.tangent && forced))
                    .then(x.gap.total_cmp(&y.gap))
                    .then(x.s.total_cmp(&y.s))
            })?;
            let (da, db) = (a.derivs(best.s), b.derivs(best.t));
            let kind = if forced || touching(&da, &db, tol) {
                HitKind::Tangent
            } else {
                HitKind::Transversal
            };
            Some(CurveHit {
                point: (da[0] + db[0]) * 0.5,
                t_a: best.s,
                t_b: best.t,
                kind,
            })
        })
        .collect();
    hits.sort_by(|x, y| x.t_a.total_cmp(&y.t_a).then(x.t_b.total_cmp(&y.t_b)));
    hits
}

/// Whether curves crossing at this angle, given how differently they bend,
/// cannot be told from touching ones: `angle² <= 2 tol |curvature difference|`.
fn touching<P: Point>(a: &[P; 4], b: &[P; 4], tol: &Tol) -> bool {
    let bend = |d: &[P; 4]| match d[1].unit() {
        Some(t) => (d[2] - t * d[2].dot(t)) / d[1].dot(d[1]),
        None => P::ZERO,
    };
    let angle = line_angle(a[1], b[1]);
    let curvature = (bend(a) - bend(b)).length();
    angle <= tol.angular || angle * angle <= SAGITTA * tol.linear * curvature
}
