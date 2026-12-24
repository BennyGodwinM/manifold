//! The curve-surface driver: overlaps, candidates, merging and classification.

use mf_math::{DVec3, Interval, Tol};

use super::arc::{Arc, line_angle};
use super::cs_overlap::{Target, overlaps};
use super::patch::patches;
use super::piece::pieces;
use super::solve::{Eval, minimise};
use super::{CurveSurface, HitKind, SurfaceHit, cs_closed, cs_general, cs_nurbs};
use crate::curve::{Curve3, check_range};
use crate::error::GeomError;
use crate::limits::SolveOptions;
use crate::surface::{ParamSurface, Surface};

/// Of the sagitta: an arc of curvature `k` leaves its tangent by `tol` after an
/// angle of `sqrt(2 tol k)`.
const SAGITTA: f64 = 2.0;

/// A candidate contact.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Raw {
    pub t: f64,
    /// Surface parameters if the solver already has them.
    pub uv: Option<(f64, f64)>,
    pub tangent: bool,
}

impl Raw {
    pub fn new(t: f64) -> Self {
        Raw {
            t,
            uv: None,
            tangent: false,
        }
    }
}

/// Distance of the curve point at `t` from the surface.
fn near_gap(curve: &Arc<DVec3>, target: &Target, t: f64) -> f64 {
    target.foot(curve.eval(curve.wrapped(t))).gap
}

/// Merges candidates along contacts that never leave the tolerance.
fn merge(curve: &Arc<DVec3>, target: &Target, mut raws: Vec<Raw>) -> Vec<(Raw, bool)> {
    raws.sort_by(|a, b| a.t.total_cmp(&b.t));
    let tol = &target.tol;
    let connected = |a: &Raw, b: &Raw| {
        let d = curve.step(a.t, b.t);
        [0.5, 0.25, 0.75, 0.125, 0.875]
            .into_iter()
            .all(|f| near_gap(curve, target, a.t + d * f) <= tol.linear)
    };
    let mut clusters: Vec<Vec<Raw>> = Vec::new();
    for r in raws {
        let mut joined = vec![r];
        let mut rest = Vec::with_capacity(clusters.len());
        for c in clusters {
            if [c.first(), c.last()]
                .iter()
                .flatten()
                .any(|m| connected(m, &r))
            {
                joined.splice(0..0, c);
            } else {
                rest.push(c);
            }
        }
        rest.push(joined);
        clusters = rest;
    }
    clusters
        .into_iter()
        .filter_map(|c| {
            let forced = c.iter().any(|r| r.tangent);
            let best = c.iter().min_by(|a, b| {
                let gap = |r: &Raw| near_gap(curve, target, r.t);
                (!a.tangent && forced)
                    .cmp(&(!b.tangent && forced))
                    .then_with(|| gap(a).total_cmp(&gap(b)))
                    .then(a.t.total_cmp(&b.t))
            })?;
            Some((*best, forced))
        })
        .collect()
}

/// Whether the contact angle, given the difference in normal curvature, cannot
/// be told from tangency.
fn touching(curve: &Arc<DVec3>, target: &Target, t: f64, (u, v): (f64, f64)) -> bool {
    let c = curve.derivs(t);
    let s = target.surface.derivs(u, v);
    let n = target.surface.normal(u, v);
    let Some(dir) = c[1].try_normalize() else {
        return false;
    };
    if n == DVec3::ZERO {
        return false;
    }
    let angle = std::f64::consts::FRAC_PI_2 - line_angle(dir, n);
    let bend = (c[2] - dir * c[2].dot(dir)).dot(n) / c[1].length_squared();
    // The surface direction closest to the tangent, in parameters.
    let (e, f, g) = (s.du.dot(s.du), s.du.dot(s.dv), s.dv.dot(s.dv));
    let det = e * g - f * f;
    let surface_bend = if det > 0.0 {
        let (x, y) = (dir.dot(s.du), dir.dot(s.dv));
        let (a, b) = ((g * x - f * y) / det, (e * y - f * x) / det);
        let along = (s.du * a + s.dv * b).length_squared();
        let second = s.duu * (a * a) + s.duv * (2.0 * a * b) + s.dvv * (b * b);
        if along > 0.0 {
            second.dot(n) / along
        } else {
            0.0
        }
    } else {
        0.0
    };
    let tol = &target.tol;
    angle <= tol.angular || angle * angle <= SAGITTA * tol.linear * (bend - surface_bend).abs()
}

/// Surface parameters refined together with the point.
fn refine_uv(target: &Target, p: DVec3, start: (f64, f64), opts: &SolveOptions) -> (f64, f64) {
    let (du, dv) = target.surface.domain();
    let f = |x: [f64; 3]| {
        let s = target.surface.derivs(x[0], x[1]);
        let mut e = Eval::new(s.p - p);
        e.j[0] = s.du;
        e.j[1] = s.dv;
        e.k[0][0] = s.duu;
        e.k[0][1] = s.duv;
        e.k[1][1] = s.dvv;
        e
    };
    let s = minimise(
        2,
        f,
        [start.0, start.1, 0.0],
        [du.lo, dv.lo, 0.0],
        [du.hi, dv.hi, 0.0],
        &target.tol,
        opts.max_iterations,
    );
    (s.x[0], s.x[1])
}

fn check_bounds(r: Interval) -> Result<(), GeomError> {
    if r.lo <= r.hi {
        Ok(())
    } else {
        Err(GeomError::EmptyRange)
    }
}

pub(crate) fn intersect(
    curve: &Curve3,
    range: Interval,
    surface: &Surface,
    (u, v): (Interval, Interval),
    tol: &Tol,
    opts: &SolveOptions,
    closed: bool,
) -> Result<CurveSurface, GeomError> {
    check_range(range)?;
    check_bounds(u)?;
    check_bounds(v)?;
    let curve = Arc::new(curve, range, tol)?;
    // A NURBS surface is cut to the bounds; parameters are unchanged.
    let cut;
    let (surface, u, v) = match surface {
        Surface::Nurbs(s) => {
            let (du, dv) = s.domain();
            let (u, v) = (u.intersect(&du), v.intersect(&dv));
            cut = Surface::Nurbs(s.sub_patch(u, v)?);
            (&cut, u, v)
        }
        _ => (surface, u, v),
    };
    let target = Target {
        surface,
        patches: match surface {
            Surface::Nurbs(s) => patches(s),
            _ => Vec::new(),
        },
        max_iter: opts.max_iterations,
        u,
        v,
        tol: *tol,
    };
    let (reported, skip) = overlaps(&curve, &target, opts);
    let cuts: Vec<f64> = skip.iter().flat_map(|i| [i.lo, i.hi]).collect();

    let mut raws: Vec<Raw> = [curve.range.lo, curve.range.hi]
        .into_iter()
        .filter(|&t| near_gap(&curve, &target, t) <= tol.linear)
        .map(Raw::new)
        .collect();
    let solved = closed && cs_closed::solve(&curve, surface, tol, opts, &mut raws)?;
    if !solved {
        let parts = pieces(&curve, &cuts)?;
        match surface {
            Surface::Nurbs(s) => {
                cs_nurbs::search(
                    &curve,
                    &parts,
                    s,
                    &target.patches,
                    &skip,
                    tol,
                    opts,
                    &mut raws,
                )?;
            }
            _ => cs_general::search(&curve, &parts, surface, &skip, tol, opts, &mut raws)?,
        }
    }

    // Keep what is on the surface, inside the range and off the overlaps.
    raws.retain_mut(|r| {
        let Some(t) = curve.normalise(r.t, tol) else {
            return false;
        };
        r.t = t;
        let slack = 2.0 * curve.slack(t, tol);
        let covered = skip.iter().any(|i| t >= i.lo - slack && t <= i.hi + slack);
        !covered && near_gap(&curve, &target, t) <= tol.linear
    });
    // One hit per contact.
    let mut points = Vec::new();
    for (raw, tangent) in merge(&curve, &target, raws) {
        let p = curve.eval(raw.t);
        let foot = match raw.uv {
            Some(uv) => {
                let uv = refine_uv(&target, p, uv, opts);
                target.place(uv, (target.surface.eval(uv.0, uv.1) - p).length())
            }
            None => target.foot(p),
        };
        if !foot.inside {
            continue;
        }
        let tangent = tangent || touching(&curve, &target, raw.t, (foot.u, foot.v));
        points.push(SurfaceHit {
            point: p,
            t: raw.t,
            u: foot.u,
            v: foot.v,
            kind: if tangent {
                HitKind::Tangent
            } else {
                HitKind::Transversal
            },
        });
    }
    points.sort_by(|a, b| a.t.total_cmp(&b.t));
    Ok(CurveSurface {
        points,
        overlaps: reported,
    })
}
