//! Damped Newton (Levenberg-Marquardt) minimisation of a gap length in up to
//! three bounded unknowns. It converges quadratically at crossings and at
//! simple tangential contacts, where Newton on the equations is singular.

use mf_math::{DVec3, Tol};

/// Share of the linear tolerance below which a step in model space changes
/// nothing.
const TINY_STEP: f64 = 1e-7;
/// Floor of a column's scaling as a share of the largest, so that a flat
/// parameter cannot make the system singular.
const SCALE_FLOOR: f64 = 1e-12;
/// Damping below this is rounding noise: take plain Gauss-Newton steps.
const DAMPING_OFF: f64 = 1e-12;
/// First damping tried after a rejected undamped step.
const DAMPING_FIRST: f64 = 1e-9;
/// Damping at which a step is far below `f64` resolution: stop.
const DAMPING_MAX: f64 = 1e18;

/// Residual, its first derivatives `j[i]` and second derivatives `k[i][l]`
/// (upper triangle).
pub(crate) struct Eval {
    pub r: DVec3,
    pub j: [DVec3; 3],
    pub k: [[DVec3; 3]; 3],
}

impl Eval {
    pub fn new(r: DVec3) -> Self {
        Eval {
            r,
            j: [DVec3::ZERO; 3],
            k: [[DVec3::ZERO; 3]; 3],
        }
    }
}

pub(crate) struct Solved {
    pub x: [f64; 3],
    pub gap: f64,
    /// False when the iteration limit stopped the search.
    pub converged: bool,
}

/// Cholesky solve of the free unknowns; `None` if not positive definite.
fn solve(n: usize, a: &[[f64; 3]; 3], b: [f64; 3], free: [bool; 3]) -> Option<[f64; 3]> {
    let mut l = [[0.0; 3]; 3];
    for i in 0..n {
        if !free[i] {
            continue;
        }
        for k in 0..=i {
            if !free[k] {
                continue;
            }
            let s: f64 = a[i][k] - (0..k).map(|m| l[i][m] * l[k][m]).sum::<f64>();
            if i == k {
                if s <= 0.0 || !s.is_finite() {
                    return None;
                }
                l[i][i] = s.sqrt();
            } else {
                l[i][k] = s / l[k][k];
            }
        }
    }
    let mut y = [0.0; 3];
    for i in 0..n {
        if free[i] {
            y[i] = (b[i] - (0..i).map(|m| l[i][m] * y[m]).sum::<f64>()) / l[i][i];
        }
    }
    let mut x = [0.0; 3];
    for i in (0..n).rev() {
        if free[i] {
            x[i] = (y[i] - (i + 1..n).map(|m| l[m][i] * x[m]).sum::<f64>()) / l[i][i];
        }
    }
    Some(x)
}

/// Minimises `|r(x)|` over the box `[lo, hi]` from `x0`.
pub(crate) fn minimise(
    n: usize,
    f: impl Fn([f64; 3]) -> Eval,
    x0: [f64; 3],
    lo: [f64; 3],
    hi: [f64; 3],
    tol: &Tol,
    max_iter: usize,
) -> Solved {
    let mut x = x0;
    for i in 0..n {
        x[i] = x[i].max(lo[i]).min(hi[i]);
    }
    let mut e = f(x);
    let mut lambda = 0.0_f64;
    let mut iterations = 0;
    let done = |x, e: &Eval, converged| Solved {
        x,
        gap: e.r.length(),
        converged,
    };
    // Model-space step below which nothing changes at this tolerance.
    let tiny = TINY_STEP * tol.linear;
    loop {
        if e.r == DVec3::ZERO {
            return done(x, &e, true);
        }
        let mut g = [0.0; 3];
        let mut h = [[0.0; 3]; 3];
        let mut free = [false; 3];
        let mut scale = [0.0; 3];
        let big = (0..n).map(|i| e.j[i].length_squared()).fold(0.0, f64::max);
        for i in 0..n {
            g[i] = e.r.dot(e.j[i]);
            scale[i] = e.j[i]
                .length_squared()
                .max(SCALE_FLOOR * big)
                .max(f64::MIN_POSITIVE);
            free[i] = !(x[i] <= lo[i] && g[i] > 0.0 || x[i] >= hi[i] && g[i] < 0.0);
            for k in 0..=i {
                h[i][k] = e.j[i].dot(e.j[k]) + e.r.dot(e.k[k][i]);
            }
        }
        if (0..n).all(|i| !free[i] || g[i] == 0.0) {
            return done(x, &e, true);
        }
        if iterations >= max_iter {
            return done(x, &e, false);
        }
        iterations += 1;
        loop {
            let mut a = h;
            for i in 0..n {
                a[i][i] += lambda * scale[i];
            }
            let step = solve(n, &a, [-g[0], -g[1], -g[2]], free);
            if let Some(step) = step {
                let mut next = x;
                let mut size = 0.0_f64;
                for i in 0..n {
                    next[i] = (x[i] + step[i]).max(lo[i]).min(hi[i]);
                    size = size.max((next[i] - x[i]).abs() * e.j[i].length());
                }
                let trial = f(next);
                if trial.r.length() < e.r.length() {
                    x = next;
                    e = trial;
                    lambda *= 0.1;
                    if lambda < DAMPING_OFF {
                        lambda = 0.0;
                    }
                    if size <= tiny {
                        return done(x, &e, true);
                    }
                    break;
                }
                if size <= tiny {
                    return done(x, &e, true);
                }
            }
            lambda = (lambda * 10.0).max(DAMPING_FIRST);
            if lambda > DAMPING_MAX {
                return done(x, &e, true);
            }
        }
    }
}
