//! Exact integrals over trimmed faces.
//!
//! A face integral is turned into integrals along its pcurves with Green's
//! theorem: `∬ f du dv = ∮ F dv` with `F(u, v) = ∫ f(t, v) dt` from a fixed
//! `u0` to `u`. The inner integral is split at the surface's smooth pieces and
//! the outer one at pcurve breaks and at their crossings of those pieces, so no
//! quadrature rule ever spans a kink.

use std::sync::OnceLock;

use mf_geom::{ParamCurve, ParamSurface, Surface, SurfaceDerivs};
use mf_math::quad::gauss_legendre;
use mf_math::{DVec2, Interval};

use crate::body::{Body, periods};
use crate::entity::Coedge;
use crate::error::TopoError;
use crate::ids::{Entity, FaceId, ShellId};

const INNER_ORDER: usize = 16;
const OUTER_ORDER: usize = 12;
/// Deepest bisection of one segment.
const MAX_DEPTH: usize = 30;
/// Most panels evaluated for one segment.
const MAX_PANELS: usize = 4000;
/// Samples used to find where a pcurve crosses a surface break.
const CROSS_SAMPLES: usize = 16;
/// Widest parameter rectangle accepted, in periods.
const MAX_PERIODS: f64 = 3.0;
/// Relative accuracy used to find the sign and size of shell volumes.
const SHELL_ACCURACY: f64 = 1e-8;

/// Gauss-Legendre nodes and weights on `[-1, 1]`, recovered from `mf_math`.
struct Rule(Vec<(f64, f64)>);

impl Rule {
    fn new(order: usize) -> Rule {
        let mut nodes = Vec::new();
        // The orders used here are tabulated, so neither call can fail.
        let _ = gauss_legendre(
            |x| {
                nodes.push(x);
                0.0
            },
            -1.0,
            1.0,
            order,
        );
        Rule(
            nodes
                .iter()
                .map(|&n| {
                    let w = gauss_legendre(|x| f64::from(u8::from(x == n)), -1.0, 1.0, order);
                    (n, w.unwrap_or(0.0))
                })
                .collect(),
        )
    }

    fn apply<const N: usize>(
        &self,
        a: f64,
        b: f64,
        f: &mut dyn FnMut(f64) -> [f64; N],
    ) -> [f64; N] {
        let c = 0.5 * a + 0.5 * b;
        let h = 0.5 * (b - a);
        let mut sum = [0.0; N];
        for &(x, w) in &self.0 {
            let y = f(c + h * x);
            for i in 0..N {
                sum[i] += w * h * y[i];
            }
        }
        sum
    }
}

fn inner_rule() -> &'static Rule {
    static R: OnceLock<Rule> = OnceLock::new();
    R.get_or_init(|| Rule::new(INNER_ORDER))
}

fn outer_rule() -> &'static Rule {
    static R: OnceLock<Rule> = OnceLock::new();
    R.get_or_init(|| Rule::new(OUTER_ORDER))
}

/// Bisects until a panel and its halves agree within `thresh`. `None` if the
/// values are not finite or agreement is far out of reach.
fn adaptive<const N: usize>(
    rule: &Rule,
    a: f64,
    b: f64,
    thresh: &[f64; N],
    f: &mut dyn FnMut(f64) -> [f64; N],
) -> Option<[f64; N]> {
    let mut total = [0.0; N];
    let mut stack = vec![(a, b, rule.apply(a, b, f), 0)];
    let mut panels = 0;
    while let Some((lo, hi, whole, depth)) = stack.pop() {
        let mid = 0.5 * lo + 0.5 * hi;
        let left = rule.apply(lo, mid, f);
        let right = rule.apply(mid, hi, f);
        panels += 2;
        let mut worst: f64 = 0.0;
        for i in 0..N {
            let diff = (left[i] + right[i] - whole[i]).abs();
            if !diff.is_finite() {
                return None;
            }
            if diff > thresh[i] {
                worst = worst.max(diff / thresh[i].max(f64::MIN_POSITIVE));
            }
        }
        if worst > 0.0 && depth < MAX_DEPTH && panels < MAX_PANELS && mid != lo && mid != hi {
            stack.push((mid, hi, right, depth + 1));
            stack.push((lo, mid, left, depth + 1));
        } else if worst > 1e6 {
            return None;
        } else {
            for i in 0..N {
                total[i] += left[i] + right[i];
            }
        }
    }
    Some(total)
}

/// Parameters along a pcurve between which the integrand is smooth.
fn segments(c: &Coedge, shift: DVec2, u_cuts: &[f64], v_cuts: &[f64]) -> Vec<f64> {
    let base = c.pcurve.breaks(c.pcurve_range);
    let mut out = base.clone();
    for w in base.windows(2) {
        let at = |i: usize| w[0] + (w[1] - w[0]) * i as f64 / CROSS_SAMPLES as f64;
        let pts: Vec<DVec2> = (0..=CROSS_SAMPLES)
            .map(|i| c.pcurve.eval(at(i)) + shift)
            .collect();
        for (axis, cuts) in [(0, u_cuts), (1, v_cuts)] {
            for &cut in cuts {
                for i in 0..CROSS_SAMPLES {
                    let (a, b) = (pts[i][axis] - cut, pts[i + 1][axis] - cut);
                    if a == 0.0 {
                        out.push(at(i));
                    }
                    if a * b < 0.0 {
                        let (mut lo, mut hi) = (at(i), at(i + 1));
                        for _ in 0..60 {
                            let mid = 0.5 * lo + 0.5 * hi;
                            if ((c.pcurve.eval(mid) + shift)[axis] - cut) * a > 0.0 {
                                lo = mid;
                            } else {
                                hi = mid;
                            }
                        }
                        out.push(0.5 * lo + 0.5 * hi);
                    }
                }
            }
        }
    }
    out.sort_by(f64::total_cmp);
    out.dedup();
    out
}

/// Whether a face's parameter rectangle is small enough to integrate over.
pub(crate) fn bounded(surface: &Surface, u: Interval, v: Interval) -> bool {
    let (pu, pv) = periods(surface);
    let ok = |r: Interval, p: Option<f64>| {
        r.lo.is_finite()
            && r.hi.is_finite()
            && p.is_none_or(|p| r.length() <= MAX_PERIODS * p && r.lo.abs() <= 1e3 * p)
    };
    ok(u, pu) && ok(v, pv)
}

/// Integral of `f(derivs)` with respect to `du dv` over the region of parameter
/// space bounded by a face's loops. The measure is positive for a correctly
/// wound face whatever its sense.
///
/// `scale` gives the typical magnitude of each component; the quadrature refines
/// until the estimated error of each is within `accuracy * scale`.
pub fn integrate_face<const N: usize>(
    body: &Body,
    face: FaceId,
    accuracy: f64,
    scale: [f64; N],
    f: &dyn Fn(&SurfaceDerivs) -> [f64; N],
) -> Result<[f64; N], TopoError> {
    let fail = || TopoError::Integration(Entity::Face(face));
    let data = body.face(face).ok_or_else(fail)?;
    let surface = &data.surface;
    let (u, v) = body.face_param_bounds(face).ok_or_else(fail)?;
    if !bounded(surface, u, v) {
        return Err(fail());
    }
    let cuts = |b: Vec<f64>| b.get(1..b.len().saturating_sub(1)).unwrap_or(&[]).to_vec();
    let u_cuts = cuts(surface.breaks_u(u));
    let v_cuts = cuts(surface.breaks_v(v));
    let u0 = u.lo;
    let accuracy = accuracy.max(64.0 * f64::EPSILON);
    let thresh: [f64; N] = std::array::from_fn(|i| accuracy * scale[i].abs());
    let rational = matches!(surface, Surface::Nurbs(_));
    let inner_thresh: [f64; N] = std::array::from_fn(|i| thresh[i] / v.length().max(1.0));
    let mut failed = false;
    let mut total = [0.0; N];
    for &l in &data.loops {
        for (c, shift) in body.loop_uv(l).0 {
            let co = body.coedge(c).ok_or_else(fail)?;
            let mut g = |s: f64| {
                let d = co.pcurve.derivs(s);
                let p = d[0] + shift;
                let dv = d[1].y;
                let mut out = [0.0; N];
                if dv == 0.0 || p.x == u0 {
                    return out;
                }
                let (lo, hi, sign) = if p.x > u0 {
                    (u0, p.x, dv)
                } else {
                    (p.x, u0, -dv)
                };
                for w in surface.breaks_u(Interval { lo, hi }).windows(2) {
                    let mut h = |t: f64| f(&surface.derivs(t, p.y));
                    let part = if rational {
                        adaptive(inner_rule(), w[0], w[1], &inner_thresh, &mut h)
                    } else {
                        Some(inner_rule().apply(w[0], w[1], &mut h))
                    };
                    match part {
                        Some(part) => {
                            for i in 0..N {
                                out[i] += part[i] * sign;
                            }
                        }
                        None => failed = true,
                    }
                }
                out
            };
            for w in segments(co, shift, &u_cuts, &v_cuts).windows(2) {
                let part = adaptive(outer_rule(), w[0], w[1], &thresh, &mut g).ok_or_else(fail)?;
                for i in 0..N {
                    total[i] += part[i];
                }
            }
        }
    }
    if failed || total.iter().any(|x| !x.is_finite()) {
        return Err(fail());
    }
    // Green's theorem gives the signed measure; loops of a reversed face run
    // clockwise in parameter space.
    let sense = if data.reversed { -1.0 } else { 1.0 };
    Ok(total.map(|x| x * sense))
}

/// Signed volume enclosed by a shell: positive when the face normals point away
/// from the enclosed region.
pub fn shell_volume(body: &Body, shell: ShellId) -> Result<f64, TopoError> {
    let b = body.bounding_box();
    let centre = b.center();
    let size = b.diagonal().length().max(f64::MIN_POSITIVE);
    let noise = 64.0 * f64::EPSILON * (1.0 + centre.length() / size);
    let mut volume = 0.0;
    for &f in body.faces_of_shell(shell) {
        let reversed = body.face(f).is_some_and(|f| f.reversed);
        let [flux] = integrate_face(
            body,
            f,
            SHELL_ACCURACY.max(noise),
            [size * size * size],
            &|d| [(d.p - centre).dot(d.du.cross(d.dv)) / 3.0],
        )?;
        volume += if reversed { -flux } else { flux };
    }
    Ok(volume)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovered_rules_integrate_polynomials_exactly() {
        for rule in [inner_rule(), outer_rule()] {
            let [a, b] = rule.apply(0.0, 2.0, &mut |x| [1.0, x.powi(7)]);
            assert!((a - 2.0).abs() < 1e-14 && (b - 32.0).abs() < 1e-12);
        }
    }

    #[test]
    fn adaptive_resolves_a_smooth_peak() {
        let v = adaptive(outer_rule(), -1.0, 1.0, &[1e-12], &mut |x| {
            [1.0 / (1e-2 + x * x)]
        });
        let exact = 2.0 * 10.0 * 10f64.atan();
        assert!(v.is_some_and(|[v]| (v - exact).abs() < 1e-10));
    }

    #[test]
    fn adaptive_rejects_non_finite_values() {
        assert!(adaptive(outer_rule(), 0.0, 1.0, &[1e-9], &mut |_| [f64::NAN]).is_none());
    }
}
