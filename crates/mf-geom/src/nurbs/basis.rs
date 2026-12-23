//! B-spline span search and basis functions with derivatives.

use crate::limits::MAX_DEGREE;

/// Array holding the `degree + 1` non-zero basis values of one derivative order.
pub type BasisRow = [f64; MAX_DEGREE + 1];

/// Index `k` of the knot span with `knots[k] <= u < knots[k + 1]`, restricted to
/// `degree ..= count - 1` (so the domain end belongs to the last span).
pub fn find_span(knots: &[f64], degree: usize, count: usize, u: f64) -> usize {
    if u >= knots[count] {
        let mut k = count - 1;
        while k > degree && knots[k] >= knots[k + 1] {
            k -= 1;
        }
        return k;
    }
    // First knot strictly greater than u, minus one.
    let above = knots[degree..count].partition_point(|&x| x <= u);
    degree + above.saturating_sub(1)
}

/// Non-zero basis functions `N_{span-degree..=span}` and their derivatives up to
/// order 3: element `[d][j]` is the `d`-th derivative of `N_{span-degree+j}`.
/// `degree` must not exceed [`MAX_DEGREE`].
#[allow(clippy::needless_range_loop)] // indices follow the recurrence
pub fn basis_derivs(knots: &[f64], degree: usize, span: usize, u: f64) -> [BasisRow; 4] {
    let p = degree;
    let mut ndu = [[0.0; MAX_DEGREE + 1]; MAX_DEGREE + 1];
    let mut left = [0.0; MAX_DEGREE + 1];
    let mut right = [0.0; MAX_DEGREE + 1];
    ndu[0][0] = 1.0;
    for j in 1..=p {
        left[j] = u - knots[span + 1 - j];
        right[j] = knots[span + j] - u;
        let mut saved = 0.0;
        for r in 0..j {
            // Lower triangle: knot differences. Upper: basis values.
            ndu[j][r] = right[r + 1] + left[j - r];
            let temp = ndu[r][j - 1] / ndu[j][r];
            ndu[r][j] = saved + right[r + 1] * temp;
            saved = left[j - r] * temp;
        }
        ndu[j][j] = saved;
    }
    let mut ders = [[0.0; MAX_DEGREE + 1]; 4];
    for j in 0..=p {
        ders[0][j] = ndu[j][p];
    }
    let top = p.min(3);
    let mut a = [[0.0; MAX_DEGREE + 1]; 2];
    for r in 0..=p {
        let (mut s1, mut s2) = (0, 1);
        a[0][0] = 1.0;
        for k in 1..=top {
            let mut d = 0.0;
            let rk = r as isize - k as isize;
            let pk = p - k;
            if r >= k {
                a[s2][0] = a[s1][0] / ndu[pk + 1][r - k];
                d = a[s2][0] * ndu[r - k][pk];
            }
            let j1 = if rk >= -1 { 1 } else { (-rk) as usize };
            let j2 = if r <= pk + 1 { k - 1 } else { p - r };
            for j in j1..=j2 {
                let i = (rk + j as isize) as usize;
                a[s2][j] = (a[s1][j] - a[s1][j - 1]) / ndu[pk + 1][i];
                d += a[s2][j] * ndu[i][pk];
            }
            if r <= pk {
                a[s2][k] = -a[s1][k - 1] / ndu[pk + 1][r];
                d += a[s2][k] * ndu[r][pk];
            }
            ders[k][r] = d;
            std::mem::swap(&mut s1, &mut s2);
        }
    }
    let mut factor = p as f64;
    for k in 1..=top {
        for v in ders[k].iter_mut().take(p + 1) {
            *v *= factor;
        }
        factor *= (p - k) as f64;
    }
    ders
}

#[cfg(test)]
mod tests {
    use super::*;

    const KNOTS: [f64; 10] = [0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 3.0, 3.0, 3.0];

    #[test]
    fn spans_cover_the_domain() {
        assert_eq!(find_span(&KNOTS, 3, 6, 0.0), 3);
        assert_eq!(find_span(&KNOTS, 3, 6, 1.0), 4);
        assert_eq!(find_span(&KNOTS, 3, 6, 2.5), 5);
        assert_eq!(find_span(&KNOTS, 3, 6, 3.0), 5);
        assert_eq!(find_span(&KNOTS, 3, 6, -1.0), 3);
    }

    #[test]
    fn partition_of_unity_and_zero_sum_derivatives() {
        for i in 0..=60 {
            let u = f64::from(i) / 20.0;
            let d = basis_derivs(&KNOTS, 3, find_span(&KNOTS, 3, 6, u), u);
            let sum = |k: usize| d[k].iter().sum::<f64>();
            assert!((sum(0) - 1.0).abs() < 1e-14);
            for k in 1..4 {
                assert!(sum(k).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn bernstein_values_at_the_middle() {
        let knots = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        let d = basis_derivs(&knots, 2, 2, 0.5);
        assert_eq!(&d[0][..3], &[0.25, 0.5, 0.25]);
        assert_eq!(&d[1][..3], &[-1.0, 0.0, 1.0]);
        assert_eq!(&d[2][..3], &[2.0, -4.0, 2.0]);
        assert_eq!(&d[3][..3], &[0.0, 0.0, 0.0]);
    }
}
