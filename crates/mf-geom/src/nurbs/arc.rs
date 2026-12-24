//! Exact rational quadratic circular arcs.
//!
//! An arc over `[lo, hi]` is split into equal segments of at most a quarter
//! turn. The knots equal the angles at the segment ends, so the NURBS domain is
//! `[lo, hi]`, but inside a segment the parameter is not the angle. The two
//! functions here convert between them. Ellipse arcs, cylinders, cones,
//! spheres and tori use the same mapping in their angular directions.

use std::f64::consts::{FRAC_PI_2, TAU};

use mf_math::angle::normalize_positive;

use crate::error::GeomError;
use crate::reasons::Reason;

/// Rounding units taken off the span count, so that an exact quarter turn is
/// one span.
const SPAN_ROUNDING: f64 = 8.0 * f64::EPSILON;

/// Longest accepted arc, in full turns (bounds the number of segments).
const MAX_TURNS: f64 = 2.0;

/// Number of segments used for the sweep `theta`.
fn segments(theta: f64) -> usize {
    // The factor keeps exact multiples of a quarter turn from rounding up.
    ((theta / FRAC_PI_2) * (1.0 - SPAN_ROUNDING))
        .ceil()
        .max(1.0) as usize
}

/// Knots and `(cos coefficient, sin coefficient, weight)` control points of the
/// unit arc from angle `lo` to `hi`.
pub(crate) type ArcData = (Vec<f64>, Vec<(f64, f64, f64)>);

pub(crate) fn unit_arc(lo: f64, hi: f64) -> Result<ArcData, GeomError> {
    if !(lo.is_finite() && hi.is_finite()) {
        return Err(GeomError::UnboundedRange);
    }
    let theta = hi - lo;
    if theta <= 0.0 {
        return Err(GeomError::EmptyRange);
    }
    if theta > MAX_TURNS * TAU {
        return Err(GeomError::NotRepresentable(Reason::ArcTooLong));
    }
    let n = segments(theta);
    let step = theta / n as f64;
    let w = (0.5 * step).cos();
    let mut knots = vec![lo; 3];
    for i in 1..n {
        let a = lo + step * i as f64;
        knots.extend([a, a]);
    }
    knots.extend([hi; 3]);
    let points = (0..=2 * n)
        .map(|k| {
            let a = if k == 2 * n {
                hi
            } else {
                lo + 0.5 * step * k as f64
            };
            let (s, c) = a.sin_cos();
            if k % 2 == 0 {
                (c, s, 1.0)
            } else {
                (c / w, s / w, w)
            }
        })
        .collect();
    Ok((knots, points))
}

/// Segment index, segment length and offset within the segment of `x`.
fn locate(lo: f64, hi: f64, x: f64) -> (f64, f64) {
    let n = segments(hi - lo);
    let step = (hi - lo) / n as f64;
    let k = ((x - lo) / step).floor().clamp(0.0, (n - 1) as f64);
    (lo + k * step, step)
}

/// NURBS parameter of the point at `angle` on an arc converted over `[lo, hi]`.
/// Angles outside the range are first wrapped by whole turns.
pub fn arc_angle_to_param(lo: f64, hi: f64, angle: f64) -> f64 {
    let angle = if angle < lo || angle > hi {
        lo + normalize_positive(angle - lo)
    } else {
        angle
    };
    let (start, step) = locate(lo, hi, angle);
    let psi = angle - start - 0.5 * step;
    let t = 0.5 * (1.0 + (0.5 * psi).tan() / (0.25 * step).tan());
    start + t * step
}

/// Angle of the point at NURBS parameter `s` on an arc converted over
/// `[lo, hi]`; inverse of [`arc_angle_to_param`].
pub fn arc_param_to_angle(lo: f64, hi: f64, s: f64) -> f64 {
    let (start, step) = locate(lo, hi, s);
    let t = (s - start) / step;
    start + 0.5 * step + 2.0 * ((2.0 * t - 1.0) * (0.25 * step).tan()).atan()
}
