//! Gauss-Legendre quadrature.

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::sync::LazyLock;

use thiserror::Error;

use crate::quad_tables::TABLES;

/// Highest tabulated Gauss-Legendre order.
pub const MAX_ORDER: usize = TABLES.len();

/// Order used on each panel by [`adaptive`].
const PANEL_ORDER: usize = 10;

/// Equal panels [`adaptive`] always starts from, so that narrow features are
/// sampled before any panel can be accepted.
const INITIAL_PANELS: usize = 16;

/// Factor applied to the difference between the whole and halved rules.
const SAFETY: f64 = 4.0;

/// Number of highest Legendre coefficients watched for slow decay.
const TAIL_TERMS: usize = 3;

/// Relative rounding error expected in a panel sum.
const NOISE_FACTOR: f64 = 32.0 * f64::EPSILON;

/// Errors from quadrature.
#[derive(Debug, Clone, Copy, PartialEq, Error)]
pub enum QuadError {
    /// The order is zero or above [`MAX_ORDER`].
    #[error("unsupported quadrature order {0}")]
    Order(usize),
    /// A bound was not finite or the tolerance was not positive.
    #[error("invalid argument")]
    InvalidArgument,
    /// The integrand returned a non-finite value.
    #[error("integrand is not finite")]
    NonFinite,
    /// The panel limit was reached before the tolerance was met.
    #[error("quadrature did not converge (estimate {estimate})")]
    NoConvergence {
        /// Best value available.
        estimate: f64,
    },
}

fn panel(f: &mut impl FnMut(f64) -> f64, a: f64, b: f64, order: usize) -> f64 {
    let c = 0.5 * a + 0.5 * b;
    let h = 0.5 * (b - a);
    let sum: f64 = TABLES[order - 1]
        .iter()
        .map(|&(x, w)| {
            if x == 0.0 {
                w * f(c)
            } else {
                w * (f(c - h * x) + f(c + h * x))
            }
        })
        .sum();
    sum * h
}

/// Full rules, mirrored from the half tables, nodes ascending.
static RULES: LazyLock<Vec<(Vec<f64>, Vec<f64>)>> = LazyLock::new(|| {
    TABLES
        .iter()
        .map(|half| {
            let negative = half
                .iter()
                .rev()
                .filter(|&&(x, _)| x != 0.0)
                .map(|&(x, w)| (-x, w));
            negative.chain(half.iter().copied()).unzip()
        })
        .collect()
});

/// Nodes (ascending) and matching weights of the `order`-point Gauss-Legendre
/// rule on `[-1, 1]`, for callers that run a fixed-order rule themselves. On
/// `[a, b]` use `(a + b) / 2 + (b - a) / 2 * x` and scale the weights by
/// `(b - a) / 2`.
pub fn gauss_legendre_rule(order: usize) -> Result<(&'static [f64], &'static [f64]), QuadError> {
    let (nodes, weights) = order
        .checked_sub(1)
        .and_then(|i| RULES.get(i))
        .ok_or(QuadError::Order(order))?;
    Ok((nodes, weights))
}

/// `order`-point Gauss-Legendre estimate of the integral of `f` over `[a, b]`,
/// exact for polynomials up to degree `2 * order - 1`. `a > b` gives the
/// negated integral.
pub fn gauss_legendre(
    mut f: impl FnMut(f64) -> f64,
    a: f64,
    b: f64,
    order: usize,
) -> Result<f64, QuadError> {
    if !(1..=MAX_ORDER).contains(&order) {
        return Err(QuadError::Order(order));
    }
    Ok(panel(&mut f, a, b, order))
}

/// Integrates `f` over `[a, b]` to within the absolute tolerance `tol`.
///
/// The interval is first cut into 16 equal panels, and each panel is evaluated
/// both whole and as two halves (at least 500 evaluations of `f` in all).
/// The panel with the largest error estimate is then halved until the sum of
/// the estimates is at most `tol`, so the tolerance is shared by all panels.
/// The estimate of a panel is built from
///
/// * the difference between the whole and the halved rule, times a safety
///   factor;
/// * the highest Legendre coefficients of the samples, which stay large at a
///   kink or jump even where the two rules agree by accident (this and the
///   factor are dropped when the rules agree to rounding);
/// * the mismatch at the panel ends between `f` and the polynomial through the
///   samples, which finds a kink lying between an end and the first sample.
///   An end where `f` is not finite is skipped, so integrable end
///   singularities are accepted.
///
/// At most `max_panels` panels are split beyond the initial ones; if the
/// tolerance is not met by then, or the worst panel is too narrow to halve, the
/// result is [`QuadError::NoConvergence`]. Like any method that only samples
/// `f`, it cannot see a feature much narrower than 1/1000 of the interval: pass
/// known break points as separate intervals.
pub fn adaptive(
    mut f: impl FnMut(f64) -> f64,
    a: f64,
    b: f64,
    tol: f64,
    max_panels: usize,
) -> Result<f64, QuadError> {
    if !(a.is_finite() && b.is_finite() && tol > 0.0) {
        return Err(QuadError::InvalidArgument);
    }
    if a == b {
        return Ok(0.0);
    }
    let mut heap = BinaryHeap::with_capacity(INITIAL_PANELS);
    let (mut lo, mut f_lo) = (a, f(a));
    for i in 1..=INITIAL_PANELS {
        let t = i as f64 / INITIAL_PANELS as f64;
        let hi = if i == INITIAL_PANELS {
            b
        } else {
            a * (1.0 - t) + b * t
        };
        let f_hi = f(hi);
        let whole = panel(&mut f, lo, hi, PANEL_ORDER);
        heap.push(Node::new(&mut f, (lo, f_lo), (hi, f_hi), whole, i)?);
        (lo, f_lo) = (hi, f_hi);
    }

    let total_error = |heap: &BinaryHeap<Node>| heap.iter().map(|n| n.error).sum::<f64>();
    let total_value = |heap: &BinaryHeap<Node>| heap.iter().map(Node::value).sum::<f64>();
    let mut error = total_error(&heap);
    let mut splits = 0;
    loop {
        // The running sum drifts by rounding, so confirm before accepting.
        if error <= tol {
            error = total_error(&heap);
            if error <= tol {
                return Ok(total_value(&heap));
            }
        }
        if splits >= max_panels || !heap.peek().is_some_and(Node::splittable) {
            break;
        }
        let Some(node) = heap.pop() else { break };
        splits += 1;
        let mid = node.mid();
        let id = INITIAL_PANELS + 2 * splits;
        let left = Node::new(
            &mut f,
            (node.lo, node.f_lo),
            (mid, node.f_mid),
            node.left,
            id,
        )?;
        let right = Node::new(
            &mut f,
            (mid, node.f_mid),
            (node.hi, node.f_hi),
            node.right,
            id + 1,
        )?;
        error += left.error + right.error - node.error;
        heap.push(left);
        heap.push(right);
        // Infinite estimates make the running sum meaningless.
        if !error.is_finite() {
            error = total_error(&heap);
        }
    }
    Err(QuadError::NoConvergence {
        estimate: total_value(&heap),
    })
}

/// One half of a panel, sampled with the [`PANEL_ORDER`]-point rule.
struct Half {
    value: f64,
    /// Size of the rounding error to be expected in `value`.
    noise: f64,
    /// Width times the largest of the highest Legendre coefficients.
    tail: f64,
    /// Estimated error hidden between the ends and the outermost samples.
    ends: f64,
}

/// Samples the panel between two `(x, f(x))` ends.
fn half_panel(f: &mut impl FnMut(f64) -> f64, lo: (f64, f64), hi: (f64, f64)) -> Half {
    let c = 0.5 * lo.0 + 0.5 * hi.0;
    let h = 0.5 * (hi.0 - lo.0);
    // Legendre coefficients of the polynomial through the samples.
    let mut coeff = [0.0; PANEL_ORDER];
    let (mut sum, mut abs_sum, mut x_max) = (0.0, 0.0, 0.0_f64);
    // The panel order is even, so every tabulated node is one of a +/- pair.
    for &(x, w) in TABLES[PANEL_ORDER - 1] {
        let (minus, plus) = (f(c - h * x), f(c + h * x));
        sum += w * (minus + plus);
        abs_sum += w * (minus.abs() + plus.abs());
        x_max = x_max.max(x.abs());
        // Legendre recurrence, using P_k(-x) = (-1)^k P_k(x).
        let (mut previous, mut p) = (0.0, 1.0);
        for (k, a_k) in coeff.iter_mut().enumerate() {
            let pair = if k % 2 == 0 {
                plus + minus
            } else {
                plus - minus
            };
            let k = k as f64;
            *a_k += (k + 0.5) * w * p * pair;
            let next = ((2.0 * k + 1.0) * x * p - k * previous) / (k + 1.0);
            (previous, p) = (p, next);
        }
    }
    let tail = coeff[PANEL_ORDER - TAIL_TERMS..]
        .iter()
        .fold(0.0_f64, |m, a| m.max(a.abs()));
    let at_hi: f64 = coeff.iter().sum();
    let at_lo: f64 = coeff
        .iter()
        .enumerate()
        .map(|(k, a)| if k % 2 == 0 { *a } else { -*a })
        .sum();
    let mismatch = |exact: f64, fitted: f64| {
        if exact.is_finite() {
            (exact - fitted).abs()
        } else {
            0.0
        }
    };
    let gap = (1.0 - x_max) * h.abs();
    Half {
        value: sum * h,
        noise: NOISE_FACTOR * abs_sum * h.abs(),
        tail: 2.0 * h.abs() * tail,
        ends: gap * (mismatch(lo.1, at_lo) + mismatch(hi.1, at_hi)),
    }
}

/// A panel awaiting acceptance, ordered by its error estimate.
struct Node {
    lo: f64,
    hi: f64,
    f_lo: f64,
    f_mid: f64,
    f_hi: f64,
    /// Integral over the lower half.
    left: f64,
    /// Integral over the upper half.
    right: f64,
    error: f64,
    /// Creation number, to break ties deterministically.
    id: usize,
}

impl Node {
    fn new(
        f: &mut impl FnMut(f64) -> f64,
        lo: (f64, f64),
        hi: (f64, f64),
        whole: f64,
        id: usize,
    ) -> Result<Self, QuadError> {
        let mid = 0.5 * lo.0 + 0.5 * hi.0;
        let f_mid = f(mid);
        let left = half_panel(f, lo, (mid, f_mid));
        let right = half_panel(f, (mid, f_mid), hi);
        let sum = left.value + right.value;
        if !sum.is_finite() || !whole.is_finite() {
            return Err(QuadError::NonFinite);
        }
        let difference = (sum - whole).abs();
        let rules = if difference <= left.noise + right.noise {
            difference
        } else {
            SAFETY * difference + left.tail + right.tail
        };
        let error = rules + left.ends + right.ends;
        Ok(Self {
            lo: lo.0,
            hi: hi.0,
            f_lo: lo.1,
            f_mid,
            f_hi: hi.1,
            left: left.value,
            right: right.value,
            // An overflowed estimate must never pass for a small one.
            error: if error.is_nan() { f64::INFINITY } else { error },
            id,
        })
    }

    fn mid(&self) -> f64 {
        0.5 * self.lo + 0.5 * self.hi
    }

    fn value(&self) -> f64 {
        self.left + self.right
    }

    fn splittable(&self) -> bool {
        let mid = self.mid();
        mid != self.lo && mid != self.hi
    }
}

impl Ord for Node {
    fn cmp(&self, other: &Self) -> Ordering {
        self.error
            .total_cmp(&other.error)
            .then_with(|| other.id.cmp(&self.id))
    }
}

impl PartialOrd for Node {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Node {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Node {}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests;
