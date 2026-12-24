//! Arc length, its inverse, and surface area.

use mf_math::{Interval, Tol, quad, roots};

use crate::curve::{ParamCurve, check_range};
use crate::error::GeomError;
use crate::limits::{MAX_AREA_CELLS, MAX_AREA_DEPTH, MAX_PANELS, SolveOptions};
use crate::point::Point;

/// Rounding units by which quadrature ends are moved inside a span, so that the
/// integrand is read on the right side of a break.
const INSET_ROUNDING: f64 = 8.0 * f64::EPSILON;
/// Rounding units of a sum below which splitting a panel cannot improve it.
const SUM_ROUNDING: f64 = 16.0 * f64::EPSILON;

/// Splits `[a, b]` at the minima of the speed. Near a cusp `|C'|` has an
/// almost sharp corner there, which fools a quadrature error estimate unless it
/// is a panel end.
fn split_at_slow_points<C: ParamCurve + ?Sized>(curve: &C, a: f64, b: f64) -> Vec<f64> {
    const PROBES: usize = 16;
    let slope = |t: f64| {
        let d = curve.derivs(t);
        d[1].dot(d[2])
    };
    let mut out = vec![a];
    // Probe just inside the ends, so a kink at a knot is seen from this side.
    let inset = (b - a) * INSET_ROUNDING;
    let (first, last) = (a + inset, b - inset);
    let mut lo = first;
    let mut falling = slope(lo) < 0.0;
    for i in 1..=PROBES {
        let hi = first + (last - first) * i as f64 / PROBES as f64;
        let rising = slope(hi) >= 0.0;
        if falling && rising {
            let (mut x, mut y) = (lo, hi);
            let mut mid = 0.5 * x + 0.5 * y;
            while mid > x && mid < y {
                if slope(mid) < 0.0 {
                    x = mid;
                } else {
                    y = mid;
                }
                mid = 0.5 * x + 0.5 * y;
            }
            if mid > a && mid < b {
                out.push(mid);
            }
        }
        falling = !rising;
        lo = hi;
    }
    out.push(b);
    out
}

fn piece_length<C: ParamCurve + ?Sized>(
    curve: &C,
    a: f64,
    b: f64,
    tol: f64,
) -> Result<f64, GeomError> {
    let cuts = split_at_slow_points(curve, a, b);
    let share = tol / (cuts.len() - 1) as f64;
    let mut total = 0.0;
    for w in cuts.windows(2) {
        total += quad::adaptive(
            |t| curve.derivs(t)[1].length(),
            w[0],
            w[1],
            share,
            MAX_PANELS,
        )?;
    }
    Ok(total)
}

/// Adaptive quadrature of `|C'|` between the curve's break points, to within
/// about `tol.linear`. Bounded curves are measured over the part of `range`
/// inside their domain.
pub fn arc_length<C: ParamCurve + ?Sized>(
    curve: &C,
    range: Interval,
    tol: &Tol,
) -> Result<f64, GeomError> {
    check_range(range)?;
    let r = if curve.is_periodic() {
        range
    } else {
        range.intersect(&curve.domain())
    };
    if r.is_empty() {
        return Ok(0.0);
    }
    let breaks = curve.breaks(r);
    let share = tol.linear.max(f64::MIN_POSITIVE) / (breaks.len() - 1).max(1) as f64;
    let mut total = 0.0;
    for w in breaks.windows(2) {
        total += piece_length(curve, w[0], w[1], share)?;
    }
    Ok(total)
}

/// Parameter at signed arc length `s` from `start`.
pub fn param_at_length<C: ParamCurve + ?Sized>(
    curve: &C,
    start: f64,
    s: f64,
    tol: &Tol,
) -> Result<f64, GeomError> {
    if !(start.is_finite() && s.is_finite()) {
        return Err(GeomError::UnboundedRange);
    }
    let domain = curve.domain();
    let sign = if s < 0.0 { -1.0 } else { 1.0 };
    let mut remaining = s.abs();
    let mut t = start;
    let end = match curve.period() {
        Some(period) => {
            let turn = arc_length(
                curve,
                Interval {
                    lo: 0.0,
                    hi: period,
                },
                tol,
            )?;
            if turn > 0.0 {
                let turns = (remaining / turn).floor();
                t += sign * turns * period;
                remaining -= turns * turn;
            }
            t + sign * period
        }
        None => {
            t = domain.clamp(t);
            if sign > 0.0 { domain.hi } else { domain.lo }
        }
    };
    if remaining <= 0.0 {
        return Ok(t);
    }
    let breaks = curve.breaks(Interval::new(t, end));
    let mut pieces: Vec<(f64, f64)> = breaks.windows(2).map(|w| (w[0], w[1])).collect();
    if sign < 0.0 {
        pieces.reverse();
        for p in &mut pieces {
            *p = (p.1, p.0);
        }
    }
    let share = tol.linear.max(f64::MIN_POSITIVE) / pieces.len().max(1) as f64;
    for (a, b) in pieces {
        let len = piece_length(curve, a.min(b), a.max(b), share)?;
        if len < remaining {
            remaining -= len;
            continue;
        }
        let solve = |x: f64| {
            let done = piece_length(curve, a.min(x), a.max(x), share).unwrap_or(f64::NAN);
            (sign * (done - remaining), curve.derivs(x)[1].length())
        };
        return Ok(roots::newton_safe(
            solve,
            a.min(b),
            a.max(b),
            a + (b - a) * (remaining / len),
            0.0,
            SolveOptions::default().max_iterations,
        )?);
    }
    if remaining <= tol.linear {
        Ok(end)
    } else {
        Err(GeomError::LengthOutOfRange(s))
    }
}

fn cell(f: &impl Fn(f64, f64) -> f64, u: (f64, f64), v: (f64, f64)) -> Result<f64, GeomError> {
    const ORDER: usize = 8;
    Ok(quad::gauss_legendre(
        |x| quad::gauss_legendre(|y| f(x, y), v.0, v.1, ORDER).unwrap_or(f64::NAN),
        u.0,
        u.1,
        ORDER,
    )?)
}

/// Adaptive quadtree integral of `f` over the grid cells given by the break
/// lists, to the absolute tolerance `tol`.
pub(crate) fn integrate_grid(
    f: impl Fn(f64, f64) -> f64,
    u_breaks: &[f64],
    v_breaks: &[f64],
    tol: f64,
) -> Result<f64, GeomError> {
    let cells = ((u_breaks.len() - 1) * (v_breaks.len() - 1)).max(1);
    let mut stack = Vec::new();
    for u in u_breaks.windows(2) {
        for v in v_breaks.windows(2) {
            let (u, v) = ((u[0], u[1]), (v[0], v[1]));
            stack.push((u, v, cell(&f, u, v)?, tol / cells as f64, 0));
        }
    }
    let mut total = 0.0;
    let mut splits = 0;
    while let Some((u, v, whole, share, depth)) = stack.pop() {
        let um = 0.5 * u.0 + 0.5 * u.1;
        let vm = 0.5 * v.0 + 0.5 * v.1;
        let parts = [
            ((u.0, um), (v.0, vm)),
            ((um, u.1), (v.0, vm)),
            ((u.0, um), (vm, v.1)),
            ((um, u.1), (vm, v.1)),
        ];
        let mut values = [0.0; 4];
        for (value, (a, b)) in values.iter_mut().zip(parts) {
            *value = cell(&f, a, b)?;
        }
        let sum: f64 = values.iter().sum();
        // Also accept results that agree to rounding.
        if (sum - whole).abs() <= share.max(SUM_ROUNDING * sum.abs())
            || depth >= MAX_AREA_DEPTH
            || splits >= MAX_AREA_CELLS
        {
            total += sum;
        } else {
            splits += 1;
            for (value, (a, b)) in values.into_iter().zip(parts) {
                stack.push((a, b, value, 0.25 * share, depth + 1));
            }
        }
    }
    Ok(total)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use mf_math::DVec2;

    #[test]
    fn grid_integral_of_a_polynomial() {
        let v = integrate_grid(|x, y| x * x * y, &[0.0, 1.0, 3.0], &[0.0, 2.0], 1e-12).unwrap();
        assert!((v - 18.0).abs() < 1e-11);
    }

    #[test]
    fn length_through_a_cusp_like_turn() {
        // A degree-two curve that doubles back along a line: |C'| has a corner.
        let c = crate::NurbsCurve2::new(
            2,
            vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            vec![DVec2::ZERO, DVec2::new(2.0, 0.0), DVec2::new(0.5, 0.0)],
            None,
        )
        .unwrap();
        // x(t) = 4t - 3.5t², turning at t = 4/7 where x = 8/7.
        let exact = 8.0 / 7.0 + (8.0 / 7.0 - 0.5);
        let len = arc_length(&c, Interval::new(0.0, 1.0), &Tol::default()).unwrap();
        assert!((len - exact).abs() < 1e-9, "{len}");
    }
}
