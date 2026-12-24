//! The predicates for points on a fine grid, in integers. Tessellation snaps
//! its points to multiples of `2^-30`, and there the determinants are exact in
//! `i128`. That matters for the cost: points round a circle are cocircular,
//! which floating point arithmetic can only settle by its slowest route.

use mf_math::{DVec2, Sign};

/// Grid steps in one unit.
pub(crate) const STEPS: f64 = (1u64 << 30) as f64;
/// Largest difference between two coordinates, in grid steps, for which no
/// determinant overflows.
const SPAN: i64 = 1 << 30;

/// The points in grid steps, if all are on the grid and no two coordinates are
/// further apart than the determinants allow.
pub(crate) fn steps(points: &[DVec2]) -> Option<Vec<[i64; 2]>> {
    // Exactly whole numbers below 2^52 convert without loss.
    const WHOLE: f64 = (1u64 << 52) as f64;
    let step = |x: f64| {
        let x = x * STEPS;
        (x.abs() < WHOLE && x.trunc().to_bits() == x.to_bits()).then_some(x as i64)
    };
    let mut out = Vec::with_capacity(points.len());
    let (mut lo, mut hi) = ([i64::MAX; 2], [i64::MIN; 2]);
    for p in points {
        let at = [step(p.x)?, step(p.y)?];
        for k in 0..2 {
            lo[k] = lo[k].min(at[k]);
            hi[k] = hi[k].max(at[k]);
        }
        out.push(at);
    }
    let near = (0..2).all(|k| hi[k].saturating_sub(lo[k]) <= SPAN);
    near.then_some(out)
}

fn sign(x: i128) -> Sign {
    match x.signum() {
        1 => Sign::Positive,
        -1 => Sign::Negative,
        _ => Sign::Zero,
    }
}

/// [`mf_math::orient2d`] of points from [`steps`].
pub(crate) fn orient(a: [i64; 2], b: [i64; 2], c: [i64; 2]) -> Sign {
    let (ax, ay) = (a[0] - c[0], a[1] - c[1]);
    let (bx, by) = (b[0] - c[0], b[1] - c[1]);
    sign(i128::from(ax) * i128::from(by) - i128::from(ay) * i128::from(bx))
}

/// [`mf_math::incircle`] of points from [`steps`].
pub(crate) fn in_circle(a: [i64; 2], b: [i64; 2], c: [i64; 2], d: [i64; 2]) -> Sign {
    let at = |p: [i64; 2]| {
        let (x, y) = (i128::from(p[0] - d[0]), i128::from(p[1] - d[1]));
        (x, y, x * x + y * y)
    };
    let (a, b, c) = (at(a), at(b), at(c));
    sign(
        a.2 * (b.0 * c.1 - c.0 * b.1)
            + b.2 * (c.0 * a.1 - a.0 * c.1)
            + c.2 * (a.0 * b.1 - b.0 * a.1),
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use mf_math::{incircle, orient2d};

    #[test]
    fn integers_agree_with_the_floating_point_predicates() {
        let mut state = 0x2545_F491_4F6C_DD1D_u64;
        let mut next = |span: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % span) as f64 / STEPS
        };
        // Coarse spans make collinear and cocircular points common.
        for span in [4, 1 << 8, 1 << 30] {
            for _ in 0..20_000 {
                let mut p = || DVec2::new(next(span), next(span));
                let points = [p(), p(), p(), p()];
                let g = steps(&points).unwrap();
                let [a, b, c, d] = points;
                assert_eq!(orient(g[0], g[1], g[2]), orient2d(a, b, c));
                assert_eq!(in_circle(g[0], g[1], g[2], g[3]), incircle(a, b, c, d));
            }
        }
    }
}
