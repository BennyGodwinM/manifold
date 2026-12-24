//! Damped Newton (Levenberg-Marquardt) for small systems `r(x) = 0` with up to
//! four unknowns and seven residuals, with a numerical Jacobian.

/// Finite difference step as a share of the unknown's scale: the cube-root
/// of machine epsilon region that suits central differences.
const DIFFERENCE_STEP: f64 = 1e-6;
/// Smallest scale an unknown is differenced at, so the step never vanishes.
const SMALLEST_SCALE: f64 = 1e-3;
/// Damping at which a step is below `f64` resolution: stop.
const DAMPING_MAX: f64 = 1e12;
/// Damping below this is rounding noise: take plain Gauss-Newton steps.
const DAMPING_MIN: f64 = 1e-10;
pub(crate) const UNKNOWNS: usize = 4;
pub(crate) const ROWS: usize = 8;

pub(crate) type Vector = [f64; UNKNOWNS];
pub(crate) type Residual = [f64; ROWS];

pub(crate) struct Root {
    pub x: Vector,
    /// Largest residual magnitude.
    pub error: f64,
}

fn norm2(r: &Residual) -> f64 {
    r.iter().map(|v| v * v).sum()
}

fn largest(r: &Residual) -> f64 {
    r.iter().fold(0.0, |m, v| m.max(v.abs()))
}

/// Gaussian elimination with partial pivoting.
fn solve(n: usize, mut a: [[f64; UNKNOWNS]; UNKNOWNS], mut b: Vector) -> Option<Vector> {
    for k in 0..n {
        let p = (k..n).max_by(|&i, &j| a[i][k].abs().total_cmp(&a[j][k].abs()))?;
        a.swap(k, p);
        b.swap(k, p);
        if a[k][k].is_nan() || a[k][k].abs() <= f64::MIN_POSITIVE {
            return None;
        }
        for i in k + 1..n {
            let f = a[i][k] / a[k][k];
            for j in k..n {
                a[i][j] -= f * a[k][j];
            }
            b[i] -= f * b[k];
        }
    }
    let mut x = [0.0; UNKNOWNS];
    for i in (0..n).rev() {
        let s: f64 = (i + 1..n).map(|j| a[i][j] * x[j]).sum();
        x[i] = (b[i] - s) / a[i][i];
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

/// Minimises `|f(x)|` from `x0`. `scale[i]` is a typical size of `x[i]`, used
/// for the difference step.
pub(crate) fn root(
    n: usize,
    f: impl Fn(Vector) -> Residual,
    x0: Vector,
    scale: Vector,
    goal: f64,
    max_iterations: usize,
) -> Root {
    let mut x = x0;
    let mut r = f(x);
    let mut lambda = 0.0_f64;
    let mut slow = 0;
    for _ in 0..max_iterations {
        if largest(&r) <= goal {
            break;
        }
        let mut j = [[0.0; UNKNOWNS]; ROWS];
        for k in 0..n {
            let h = DIFFERENCE_STEP * scale[k].max(SMALLEST_SCALE);
            let (mut hi, mut lo) = (x, x);
            hi[k] += h;
            lo[k] -= h;
            let (a, b) = (f(hi), f(lo));
            for m in 0..ROWS {
                j[m][k] = (a[m] - b[m]) / (2.0 * h);
            }
        }
        let mut normal = [[0.0; UNKNOWNS]; UNKNOWNS];
        let mut g = [0.0; UNKNOWNS];
        for i in 0..n {
            for k in 0..n {
                normal[i][k] = (0..ROWS).map(|m| j[m][i] * j[m][k]).sum();
            }
            g[i] = -(0..ROWS).map(|m| j[m][i] * r[m]).sum::<f64>();
        }
        let top = (0..n).map(|i| normal[i][i]).fold(0.0, f64::max);
        if top.is_nan() || top <= 0.0 {
            break;
        }
        let mut advanced = false;
        while lambda < DAMPING_MAX {
            let mut a = normal;
            for (i, row) in a.iter_mut().enumerate().take(n) {
                row[i] += lambda * top;
            }
            if let Some(step) = solve(n, a, g) {
                let mut next = x;
                for i in 0..n {
                    next[i] += step[i];
                }
                let trial = f(next);
                let (before, after) = (norm2(&r), norm2(&trial));
                if after < before {
                    // Creeping towards a minimum that is not a root.
                    slow = if after > 0.8 * before { slow + 1 } else { 0 };
                    x = next;
                    r = trial;
                    lambda = if lambda < DAMPING_MIN {
                        0.0
                    } else {
                        lambda * 0.1
                    };
                    advanced = true;
                    break;
                }
            }
            lambda = (lambda * 10.0).max(DAMPING_MIN);
        }
        if !advanced || slow >= 8 {
            break;
        }
    }
    Root {
        x,
        error: largest(&r),
    }
}
