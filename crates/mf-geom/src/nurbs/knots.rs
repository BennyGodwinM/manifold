//! Clamped knot vectors.

use crate::error::GeomError;
use crate::limits::MAX_DEGREE;

/// Checks a clamped knot vector for `count` control points of degree `degree`:
/// finite, non-decreasing, length `count + degree + 1`, end multiplicity
/// exactly `degree + 1`, interior multiplicity at most `degree`.
pub fn validate(degree: usize, count: usize, knots: &[f64]) -> Result<(), GeomError> {
    let bad = |m| Err(GeomError::InvalidNurbs(m));
    if degree == 0 || degree > MAX_DEGREE {
        return bad("degree must be between 1 and 25");
    }
    if count <= degree {
        return bad("need at least degree + 1 control points");
    }
    if knots.len() != count + degree + 1 {
        return bad("knot count must be control point count + degree + 1");
    }
    if knots.iter().any(|k| !k.is_finite()) || knots.windows(2).any(|w| w[0] > w[1]) {
        return bad("knots must be finite and non-decreasing");
    }
    let (a, b) = (knots[0], knots[count]);
    if a >= knots[count + degree] || !(knots[count + degree] - a).is_finite() {
        return bad("knot domain is empty");
    }
    if knots[degree] != a || knots[count + degree] != b || knots[degree + 1] == a {
        return bad("knot vector must be clamped with end multiplicity degree + 1");
    }
    if knots[count - 1] == b {
        return bad("knot vector must be clamped with end multiplicity degree + 1");
    }
    if interior(degree, knots).iter().any(|&(_, m)| m > degree) {
        return bad("interior knot multiplicity exceeds the degree");
    }
    Ok(())
}

/// Distinct interior knots with their multiplicities.
pub fn interior(degree: usize, knots: &[f64]) -> Vec<(f64, usize)> {
    let mut out: Vec<(f64, usize)> = Vec::new();
    for &k in &knots[degree + 1..knots.len() - degree - 1] {
        match out.last_mut() {
            Some((last, m)) if *last == k => *m += 1,
            _ => out.push((k, 1)),
        }
    }
    out
}

/// Distinct knot values of the domain, ends included.
pub fn breaks(degree: usize, knots: &[f64]) -> Vec<f64> {
    let mut v = knots[degree..knots.len() - degree].to_vec();
    v.dedup();
    v
}

/// Multiplicity of `u` in the knot vector.
pub fn multiplicity(knots: &[f64], u: f64) -> usize {
    knots.iter().filter(|&&k| k == u).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interior_multiplicities_and_breaks() {
        let k = [0.0, 0.0, 0.0, 1.0, 2.0, 2.0, 3.0, 3.0, 3.0];
        assert_eq!(interior(2, &k), vec![(1.0, 1), (2.0, 2)]);
        assert_eq!(breaks(2, &k), vec![0.0, 1.0, 2.0, 3.0]);
        assert_eq!(multiplicity(&k, 2.0), 2);
    }

    #[test]
    fn errors_name_the_rule() {
        let e = validate(2, 3, &[0.0, 0.0, 1.0, 1.0, 1.0, 1.0]);
        assert!(e.is_err_and(|e| e.to_string().contains("clamped")));
    }
}
