//! Where points of a curve fall on a surface, and the stretches of the curve
//! lying in it.

use mf_math::{DVec3, Interval, Tol};

use super::arc::Arc;
use super::patch::{Patch, project};
use crate::limits::SolveOptions;
use crate::surface::{ParamSurface, Surface};

/// Tolerances of length below which a piece is no overlap: each of its ends
/// may be off by one.
const SHORTEST: f64 = 2.0;

/// Bisection steps: enough to halve an interval down to `f64` resolution.
const BISECTIONS: usize = 60;

/// Where a point of the curve falls on the surface.
#[derive(Clone, Copy)]
pub(crate) struct Foot {
    pub u: f64,
    pub v: f64,
    pub gap: f64,
    /// `(u, v)` is inside the bounds, away from their edge or on it.
    pub inside: bool,
    /// Strictly inside, for finding where a curve on the surface leaves.
    pub interior: bool,
}

pub(crate) struct Target<'a> {
    pub surface: &'a Surface,
    /// Bezier patches of a NURBS surface, empty otherwise.
    pub patches: Vec<Patch>,
    pub max_iter: usize,
    pub u: Interval,
    pub v: Interval,
    pub tol: Tol,
}

impl Target<'_> {
    /// `x` moved by periods into `r`; whether it is in, and strictly in.
    fn fit(x: f64, r: Interval, period: Option<f64>, slack: f64) -> (f64, bool, bool) {
        let mut x = x;
        if let Some(p) = period {
            x = r.lo + (x - r.lo).rem_euclid(p);
            if x > r.hi + slack && x - p >= r.lo - slack {
                x -= p;
            }
        }
        let full = period.is_some_and(|p| r.hi - r.lo >= p);
        let inside = full || (x >= r.lo - slack && x <= r.hi + slack);
        let interior = full || (x > r.lo + slack && x < r.hi - slack);
        (
            if inside && !full { r.clamp(x) } else { x },
            inside,
            interior,
        )
    }

    pub fn place(&self, (u, v): (f64, f64), gap: f64) -> Foot {
        let d = self.surface.derivs(u, v);
        let slack = |w: DVec3| {
            let speed = w.length();
            (speed > self.tol.linear).then(|| self.tol.linear / speed)
        };
        // At a pole or apex any parameter names the point.
        let (u, iu, su) = match slack(d.du) {
            Some(s) => Self::fit(u, self.u, self.surface.period_u(), s),
            None => (self.u.clamp(u), true, true),
        };
        let (v, iv, sv) = match slack(d.dv) {
            Some(s) => Self::fit(v, self.v, self.surface.period_v(), s),
            None => (self.v.clamp(v), true, true),
        };
        Foot {
            u,
            v,
            gap,
            inside: iu && iv,
            interior: su && sv,
        }
    }

    pub fn foot(&self, p: DVec3) -> Foot {
        if let Surface::Nurbs(s) = self.surface {
            return match project(s, &self.patches, p, &self.tol, self.max_iter) {
                Some((uv, gap)) => self.place(uv, gap),
                None => Foot {
                    u: self.u.lo,
                    v: self.v.lo,
                    gap: f64::INFINITY,
                    inside: false,
                    interior: false,
                },
            };
        }
        let r = self.surface.closest_point(p, &self.tol);
        self.place((r.u, r.v), r.distance)
    }

    pub fn on(&self, f: &Foot) -> bool {
        f.gap <= self.tol.linear && f.inside
    }

    /// Identifies the polynomial piece of a NURBS surface under a foot.
    fn span(&self, f: &Foot) -> (usize, usize) {
        match self.surface {
            Surface::Nurbs(s) => s.spans_of(f.u, f.v),
            _ => (0, 0),
        }
    }
}

/// Parameters where a curve may stop lying on the surface: range ends, knots,
/// a cone's apex, and crossings of the bounds or of surface knot lines.
fn cuts(curve: &Arc<DVec3>, target: &Target, opts: &SolveOptions) -> Vec<f64> {
    let mut base = vec![curve.range.lo, curve.range.hi];
    base.extend(&curve.knots);
    if let Surface::Cone(c) = target.surface {
        let f = c.frame();
        let apex = f.origin + f.z * c.apex_v();
        let (t, gap) = curve.project(apex, opts);
        if gap <= target.tol.linear {
            base.push(t);
        }
    }
    base.sort_by(f64::total_cmp);
    base.dedup();
    let mut out = base.clone();
    for w in base.windows(2) {
        let at = |i: usize, n: usize| w[0] + (w[1] - w[0]) * i as f64 / n as f64;
        let foot = |t: f64| target.foot(curve.eval(t));
        if !(0..=8).any(|i| target.on(&foot(at(i, 8)))) {
            continue;
        }
        const N: usize = 32;
        let key = |f: &Foot| (f.interior, target.span(f));
        let mut last = (w[0], foot(w[0]));
        for i in 1..=N {
            let next = (at(i, N), foot(at(i, N)));
            let on = target.on(&last.1) || target.on(&next.1);
            if on && key(&last.1) != key(&next.1) {
                let (mut lo, mut hi) = (last.0, next.0);
                for _ in 0..BISECTIONS {
                    let mid = 0.5 * lo + 0.5 * hi;
                    if key(&foot(mid)) == key(&last.1) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                let t = 0.5 * lo + 0.5 * hi;
                let reach = 4.0 * curve.slack(t, &target.tol);
                if base.iter().all(|b| (b - t).abs() > reach) {
                    out.push(t);
                }
            }
            last = next;
        }
    }
    out.sort_by(f64::total_cmp);
    out.dedup_by(|b, a| *b - *a <= curve.slack(*b, &target.tol) && !base.contains(b));
    out
}

/// Stretches lying in the surface: those inside the bounds, and all of them.
pub(crate) fn overlaps(
    curve: &Arc<DVec3>,
    target: &Target,
    opts: &SolveOptions,
) -> (Vec<Interval>, Vec<Interval>) {
    let tol = &target.tol;
    let (mut reported, mut skip): (Vec<Interval>, Vec<Interval>) = (Vec::new(), Vec::new());
    for w in cuts(curve, target, opts).windows(2) {
        let at = |f: f64| {
            let p = curve.eval(w[0] + (w[1] - w[0]) * f);
            let foot = target.foot(p);
            (foot.gap <= tol.linear).then_some((p, foot))
        };
        if at(0.5).is_none() || at(0.0).is_none() || at(1.0).is_none() {
            continue;
        }
        const N: usize = 32;
        let samples: Option<Vec<_>> = (0..=N).map(|i| at(i as f64 / N as f64)).collect();
        let Some(samples) = samples else {
            continue;
        };
        let length: f64 = samples.windows(2).map(|s| s[0].0.distance(s[1].0)).sum();
        if length <= SHORTEST * tol.linear {
            continue;
        }
        let add = |list: &mut Vec<Interval>| match list.last_mut() {
            Some(last) if last.hi == w[0] => last.hi = w[1],
            _ => list.push(Interval { lo: w[0], hi: w[1] }),
        };
        add(&mut skip);
        if samples.iter().all(|s| s.1.inside) {
            add(&mut reported);
        }
    }
    (reported, skip)
}
