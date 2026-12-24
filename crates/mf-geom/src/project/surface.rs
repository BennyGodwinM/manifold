//! NURBS surface projection by multi-start damped Newton.

use mf_math::{DVec3, Interval};

use super::SurfaceProjection;
use crate::curve::Curve3;
use crate::limits::{ROUNDING_ULPS, SolveOptions};
use crate::surface::{NurbsSurface, ParamSurface, SurfaceDerivs};

/// Rounding units within which two values or two distances are the same.
const SAME_VALUE: f64 = 4.0 * f64::EPSILON;

/// Step halvings of one line search: below 2^-48 a step is rounding noise.
const HALVINGS: usize = 48;

/// One knot cell of the surface.
#[derive(Clone, Copy)]
struct Cell {
    u: Interval,
    v: Interval,
    spans: (usize, usize),
}

/// Damped Newton inside one cell: parameters pushed against an edge are held.
fn polish(
    s: &NurbsSurface,
    p: DVec3,
    cell: Cell,
    (mut u, mut v): (f64, f64),
    max_iterations: usize,
) -> SurfaceProjection {
    let at = |u: f64, v: f64| -> SurfaceDerivs { s.derivs_in_spans(u, v, cell.spans) };
    let mut current = SurfaceProjection::new(u, v, at(u, v).p, p);
    for _ in 0..max_iterations {
        let d = at(u, v);
        let r = d.p - p;
        let g = [r.dot(d.du), r.dot(d.dv)];
        let held = |x: f64, range: Interval, g: f64| {
            (x <= range.lo && g >= 0.0) || (x >= range.hi && g <= 0.0)
        };
        let free_u = !held(u, cell.u, g[0]) && d.du.length_squared() > 0.0;
        let free_v = !held(v, cell.v, g[1]) && d.dv.length_squared() > 0.0;
        let full = [
            d.du.dot(d.du) + r.dot(d.duu),
            d.du.dot(d.dv) + r.dot(d.duv),
            d.dv.dot(d.dv) + r.dot(d.dvv),
        ];
        let gauss = [d.du.dot(d.du), d.du.dot(d.dv), d.dv.dot(d.dv)];
        let definite = |h: &[f64; 3]| h[0] > 0.0 && h[0] * h[2] - h[1] * h[1] > 0.0;
        // Curvature terms give quadratic convergence; drop them only where the
        // Hessian is not positive (per direction when one is held).
        let line = |i: usize| if full[i] > 0.0 { full[i] } else { gauss[i] };
        let h = if definite(&full) { full } else { gauss };
        let (mut su, mut sv) = match (free_u, free_v) {
            (true, true) if definite(&h) => {
                let det = h[0] * h[2] - h[1] * h[1];
                (
                    (h[1] * g[1] - h[2] * g[0]) / det,
                    (h[1] * g[0] - h[0] * g[1]) / det,
                )
            }
            (true, true) => (-g[0] / line(0), -g[1] / line(2)),
            (true, false) if line(0) > 0.0 => (-g[0] / line(0), 0.0),
            (false, true) if line(2) > 0.0 => (0.0, -g[1] / line(2)),
            _ => break,
        };
        // Halve the step until the distance does not grow. Clamping a joint
        // step to the cell can turn it uphill, so fall back to one direction
        // at a time.
        let alone_u = if free_u && line(0) > 0.0 {
            -g[0] / line(0)
        } else {
            0.0
        };
        let alone_v = if free_v && line(2) > 0.0 {
            -g[1] / line(2)
        } else {
            0.0
        };
        let mut advanced = false;
        'directions: for (mut tu, mut tv) in [(su, sv), (alone_u, 0.0), (0.0, alone_v)] {
            for _ in 0..HALVINGS {
                let nu = cell.u.clamp(u + tu);
                let nv = cell.v.clamp(v + tv);
                if nu == u && nv == v {
                    break;
                }
                let trial = SurfaceProjection::new(nu, nv, at(nu, nv).p, p);
                // Rounding noise in the distance must not stop convergence.
                if trial.distance <= current.distance * (1.0 + SAME_VALUE) {
                    current = trial;
                    (su, sv) = (nu - u, nv - v);
                    u = nu;
                    v = nv;
                    advanced = true;
                    break 'directions;
                }
                tu *= 0.5;
                tv *= 0.5;
            }
        }
        let tiny = |step: f64, x: f64| step.abs() <= SAME_VALUE * x.abs().max(1.0);
        if !advanced || (tiny(su, u) && tiny(sv, v)) {
            break;
        }
    }
    // Report a minimum on a cell edge on the edge itself.
    let snap = |x: f64, r: Interval| {
        let near = ROUNDING_ULPS * ROUNDING_ULPS * f64::EPSILON * r.length().max(x.abs());
        if x - r.lo <= near {
            r.lo
        } else if r.hi - x <= near {
            r.hi
        } else {
            x
        }
    };
    let (su, sv) = (snap(u, cell.u), snap(v, cell.v));
    if (su, sv) != (u, v) {
        let there = SurfaceProjection::new(su, sv, at(su, sv).p, p);
        if there.distance <= current.distance * (1.0 + ROUNDING_ULPS * f64::EPSILON) {
            current = there;
        }
    }
    current
}

/// `n + 1` evenly spaced values of `r`, ends exact.
fn lattice(r: Interval, n: usize) -> Vec<f64> {
    (0..=n)
        .map(|i| {
            if i == n {
                r.hi
            } else {
                r.lo + r.length() * i as f64 / n as f64
            }
        })
        .collect()
}

/// Deterministic multi-start search over the whole surface, cell by cell so
/// that creases do not mislead the iteration.
pub(crate) fn nurbs_surface(
    s: &NurbsSurface,
    p: DVec3,
    options: &SolveOptions,
) -> SurfaceProjection {
    let (ur, vr) = s.domain();
    let (pu, pv) = s.degrees();
    let (nu, nv) = (
        options.surface_samples.max(pu + 1),
        options.surface_samples.max(pv + 1),
    );
    let mut seeds: Vec<(f64, Cell, (f64, f64))> = Vec::new();
    let mut cells = Vec::new();
    for ub in s.breaks_u(ur).windows(2) {
        for vb in s.breaks_v(vr).windows(2) {
            let cell = Cell {
                u: Interval::new(ub[0], ub[1]),
                v: Interval::new(vb[0], vb[1]),
                spans: s.spans_of(ub[0], vb[0]),
            };
            cells.push(cell);
            let us = lattice(cell.u, nu);
            let vs = lattice(cell.v, nv);
            let mut d = Vec::with_capacity(us.len() * vs.len());
            for &u in &us {
                for &v in &vs {
                    d.push(s.derivs_in_spans(u, v, cell.spans).p.distance(p));
                }
            }
            let w = vs.len();
            for k in 0..d.len() {
                let (i, j) = (k / w, k % w);
                let minimum = (i.saturating_sub(1)..(i + 2).min(us.len()))
                    .all(|a| (j.saturating_sub(1)..(j + 2).min(w)).all(|b| d[k] <= d[a * w + b]));
                if minimum {
                    seeds.push((d[k], cell, (us[i], vs[j])));
                }
            }
        }
    }
    // A minimum on a domain edge or a crease can hide between the samples, so
    // the knot lines are searched as curves.
    let mut best: Option<SurfaceProjection> = None;
    let along_u = s.breaks_v(vr).into_iter().map(|v| (true, v));
    let along_v = s.breaks_u(ur).into_iter().map(|u| (false, u));
    for (is_u, fixed) in along_u.chain(along_v) {
        let curve = if is_u {
            s.iso_curve_u(fixed)
        } else {
            s.iso_curve_v(fixed)
        };
        let Ok(Curve3::Nurbs(curve)) = curve else {
            continue;
        };
        let t = curve.closest_point_with(p, options).t;
        let (u, v) = if is_u { (t, fixed) } else { (fixed, t) };
        let found = SurfaceProjection::new(u, v, s.eval(u, v), p);
        for &cell in &cells {
            if cell.u.contains_exact(u) && cell.v.contains_exact(v) {
                seeds.push((found.distance, cell, (u, v)));
            }
        }
        if best.is_none_or(|b| found.distance < b.distance) {
            best = Some(found);
        }
    }
    // Stable sort: ties keep cell and lattice order.
    seeds.sort_by(|a, b| a.0.total_cmp(&b.0));
    seeds.truncate(options.max_candidates.max(1));
    for (_, cell, start) in seeds {
        // A seed on a collapsed edge has no tangent to follow; also start
        // from just inside the cell.
        let d = s.derivs_in_spans(start.0, start.1, cell.spans);
        if d.du.length_squared() == 0.0 || d.dv.length_squared() == 0.0 {
            let inside = (
                start.0 + (cell.u.mid() - start.0) / nu as f64,
                start.1 + (cell.v.mid() - start.1) / nv as f64,
            );
            let r = polish(s, p, cell, inside, options.max_iterations);
            if best.is_none_or(|b| r.distance <= b.distance) {
                best = Some(r);
            }
        }
        let r = polish(s, p, cell, start, options.max_iterations);
        if best.is_none_or(|b| r.distance <= b.distance) {
            best = Some(r);
        }
    }
    best.unwrap_or_else(|| SurfaceProjection::new(ur.lo, vr.lo, s.eval(ur.lo, vr.lo), p))
}
