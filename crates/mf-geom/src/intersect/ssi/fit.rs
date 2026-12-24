//! Adaptive cubic Hermite fitting of several coordinates at once: the space
//! curve and both pcurves share one knot vector.

use crate::error::GeomError;
use crate::reasons::Reason;

pub(crate) const CHANNELS: usize = 7;
pub(crate) type Values = [f64; CHANNELS];

/// Value and derivative at parameter `s`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Knot {
    pub s: f64,
    pub y: Values,
    pub dy: Values,
}

/// Bezier control values of the piece between two knots.
fn control(a: &Knot, b: &Knot) -> [Values; 4] {
    let h = (b.s - a.s) / 3.0;
    let mut c = [a.y, a.y, b.y, b.y];
    for i in 0..CHANNELS {
        c[1][i] = a.y[i] + a.dy[i] * h;
        c[2][i] = b.y[i] - b.dy[i] * h;
    }
    c
}

fn value(c: &[Values; 4], t: f64) -> Values {
    let m = 1.0 - t;
    let w = [m * m * m, 3.0 * m * m * t, 3.0 * m * t * t, t * t * t];
    let mut out = [0.0; CHANNELS];
    for (w, p) in w.iter().zip(c) {
        for i in 0..CHANNELS {
            out[i] += w * p[i];
        }
    }
    out
}

/// Deepest halving of one input piece.
const DEPTH: usize = 40;

/// Knots such that the spline passes `good` at five points of every piece.
/// `middle` returns the true knot half way between two.
pub(crate) fn refine(
    seeds: Vec<Knot>,
    middle: impl Fn(&Knot, &Knot) -> Result<Knot, GeomError>,
    good: impl Fn(f64, &Values) -> bool,
    limit: usize,
) -> Result<Vec<Knot>, GeomError> {
    let mut iter = seeds.into_iter();
    let Some(first) = iter.next() else {
        return Ok(Vec::new());
    };
    let mut out = vec![first];
    for end in iter {
        let mut stack = vec![(end, 0_usize)];
        while let Some((b, depth)) = stack.pop() {
            let a = out[out.len() - 1];
            let c = control(&a, &b);
            let fits = [0.5, 0.25, 0.75, 0.125, 0.875]
                .into_iter()
                .all(|t| good(a.s + (b.s - a.s) * t, &value(&c, t)));
            if fits {
                out.push(b);
                continue;
            }
            if depth >= DEPTH || out.len() + stack.len() > limit {
                return Err(GeomError::Undecided(Reason::FitNotConverged));
            }
            let m = middle(&a, &b)?;
            if !(m.s > a.s && m.s < b.s) {
                return Err(GeomError::Undecided(Reason::FitNotConverged));
            }
            stack.push((b, depth + 1));
            stack.push((m, depth + 1));
        }
    }
    Ok(out)
}

/// Clamped cubic knot vector and control values of the spline through `knots`.
pub(crate) fn spline(knots: &[Knot]) -> (Vec<f64>, Vec<Values>) {
    let mut k = Vec::new();
    let mut points = Vec::new();
    let Some(first) = knots.first() else {
        return (k, points);
    };
    k.extend([first.s; 4]);
    points.push(first.y);
    for (i, w) in knots.windows(2).enumerate() {
        let c = control(&w[0], &w[1]);
        points.extend([c[1], c[2], c[3]]);
        let last = i + 2 == knots.len();
        k.extend(std::iter::repeat_n(w[1].s, if last { 4 } else { 3 }));
    }
    (k, points)
}
