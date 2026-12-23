//! Zeros of `k0 + k1 cos s + k2 sin s + k3 cos 2s + k4 sin 2s` by a quartic.

use std::f64::consts::{PI, TAU};

use mf_math::poly::{cubic_roots, quartic_roots};

use crate::point::Point;

/// Coefficients of `|w + u cos s + v sin s|² - rr`.
pub(crate) fn squared_distance<P: Point>(w: P, u: P, v: P, rr: f64) -> [f64; 5] {
    [
        w.dot(w) + 0.5 * (u.dot(u) + v.dot(v)) - rr,
        2.0 * w.dot(u),
        2.0 * w.dot(v),
        0.5 * (u.dot(u) - v.dot(v)),
        u.dot(v),
    ]
}

/// Candidate angles: every zero, and every stationary value so that a double
/// zero lost to rounding is still offered. The caller checks each one.
pub(crate) fn candidates(k: [f64; 5]) -> Vec<f64> {
    let [k0, k1, k2, k3, k4] = k;
    let f = |s: f64| k0 + k1 * s.cos() + k2 * s.sin() + k3 * (2.0 * s).cos() + k4 * (2.0 * s).sin();
    // Put the point lost by the half-angle substitution where |f| is large.
    let mut far = 0.0;
    for i in 1..16 {
        let s = TAU * f64::from(i) / 16.0;
        if f(s).abs() > f(far).abs() {
            far = s;
        }
    }
    let base = far - PI;
    let (s1, c1) = base.sin_cos();
    let (s2, c2) = (2.0 * base).sin_cos();
    let (a1, b1) = (k1 * c1 + k2 * s1, k2 * c1 - k1 * s1);
    let (a2, b2) = (k3 * c2 + k4 * s2, k4 * c2 - k3 * s2);
    let q = [
        k0 - a1 + a2,
        2.0 * b1 - 4.0 * b2,
        2.0 * k0 - 6.0 * a2,
        2.0 * b1 + 4.0 * b2,
        k0 + a1 + a2,
    ];
    let roots = quartic_roots(q[0], q[1], q[2], q[3], q[4], 0.0);
    let stationary = cubic_roots(4.0 * q[0], 3.0 * q[1], 2.0 * q[2], q[3], 0.0);
    roots
        .iter()
        .chain(&stationary)
        .map(|r| base + 2.0 * r.x.atan())
        .collect()
}
