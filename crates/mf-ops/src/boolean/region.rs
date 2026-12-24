//! Points against regions of a parameter plane.

use mf_geom::{Curve2, ParamCurve, ParamSurface, Surface};
use mf_math::{DVec2, DVec3, Interval, Sign, orient2d};

use super::input::{FaceIn, Model};

use crate::limits::{BESIDE, MEET, ROUNDING};

/// Units of the parameter step by which a window is widened against rounding.
const WINDOW_STEPS: f64 = 64.0;

/// Deepest bisection of a pcurve while counting crossings.
const DEPTH: u32 = 30;

fn chord_parity(a: DVec2, b: DVec2, q: DVec2) -> bool {
    (a.y > q.y) != (b.y > q.y)
        && orient2d(a, b, q)
            == if b.y > a.y {
                Sign::Positive
            } else {
                Sign::Negative
            }
}

/// Whether a ray from `q` towards `+u` crosses the curve an odd number of
/// times.
fn curve_parity(c: &Curve2, r: Interval, shift: DVec2, q: DVec2, depth: u32) -> bool {
    let p0 = c.eval(r.lo) + shift;
    let p1 = c.eval(r.hi) + shift;
    if depth < DEPTH
        && !matches!(c, Curve2::Line(_))
        && let Ok(b) = c.bounding_box(r)
        && b.translated_contains(shift, q)
    {
        let half = |lo, hi| curve_parity(c, Interval { lo, hi }, shift, q, depth + 1);
        return half(r.lo, r.mid()) != half(r.mid(), r.hi);
    }
    chord_parity(p0, p1, q)
}

trait Holds {
    fn translated_contains(&self, shift: DVec2, q: DVec2) -> bool;
}

impl Holds for mf_math::Aabb2 {
    fn translated_contains(&self, shift: DVec2, q: DVec2) -> bool {
        let p = q - shift;
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y
    }
}

/// A pcurve piece of a loop, at its position in the plane.
pub(crate) type Arc2<'a> = (&'a Curve2, Interval, DVec2);

/// Box of the pcurves of one loop in the parameter plane, widened by many
/// times `eps`: the even-odd rule finds nothing outside it. `None` if a box
/// cannot be found.
pub(crate) fn loop_box<'a>(
    arcs: impl IntoIterator<Item = Arc2<'a>>,
    eps: DVec2,
) -> Option<mf_math::Aabb2> {
    let mut lo = DVec2::INFINITY;
    let mut hi = DVec2::NEG_INFINITY;
    for (c, r, shift) in arcs {
        let b = c.bounding_box(r).ok()?;
        lo = lo.min(b.min + shift);
        hi = hi.max(b.max + shift);
    }
    let margin =
        eps * WINDOW_STEPS + DVec2::splat(ROUNDING) * (1.0 + lo.abs().max(hi.abs()).max_element());
    Some(mf_math::Aabb2 {
        min: lo - margin,
        max: hi + margin,
    })
}

pub(crate) fn holds(b: &mf_math::Aabb2, q: DVec2) -> bool {
    q.x >= b.min.x && q.x <= b.max.x && q.y >= b.min.y && q.y <= b.max.y
}

/// Whether `q` is inside the region bounded by the loops (even-odd rule). The
/// cracks between consecutive pcurves are closed by chords.
pub(crate) fn inside<'a, L, I>(loops: L, q: DVec2) -> bool
where
    L: IntoIterator<Item = I>,
    I: IntoIterator<Item = Arc2<'a>>,
{
    let mut odd = false;
    for l in loops {
        let mut first = None;
        let mut end: Option<DVec2> = None;
        for (c, r, shift) in l {
            let start = c.eval(r.lo) + shift;
            if let Some(e) = end {
                odd ^= chord_parity(e, start, q);
            }
            first.get_or_insert(start);
            odd ^= curve_parity(c, r, shift, q, 0);
            end = Some(c.eval(r.hi) + shift);
        }
        if let (Some(e), Some(f)) = (end, first) {
            odd ^= chord_parity(e, f, q);
        }
    }
    odd
}

/// Distance from `p` to the part `range` of a curve.
pub(crate) fn curve_distance(
    curve: &mf_geom::Curve3,
    range: Interval,
    p: DVec3,
    tol: &mf_math::Tol,
) -> (f64, f64) {
    let near = curve.closest_point(p, tol);
    let mut t = near.t;
    if let Some(period) = curve.period() {
        t = range.lo + (t - range.lo).rem_euclid(period);
        if t > range.hi && range.lo + period - t < t - range.hi {
            t -= period;
        }
    }
    if range.contains_exact(t) {
        return (near.distance, t);
    }
    let lo = curve.eval(range.lo).distance(p);
    let hi = curve.eval(range.hi).distance(p);
    if lo <= hi {
        (lo, range.lo)
    } else {
        (hi, range.hi)
    }
}

/// Where a point lies with respect to a face.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    In,
    On,
    Out,
}

/// Parameter steps matching a length of `length` at the middle of a face.
pub(crate) fn param_step(surface: &Surface, window: (Interval, Interval), length: f64) -> DVec2 {
    let mut du: f64 = 0.0;
    let mut dv: f64 = 0.0;
    for f in [0.25, 0.5, 0.75] {
        for g in [0.25, 0.5, 0.75] {
            let d = surface.derivs(window.0.lerp(f), window.1.lerp(g));
            du = du.max(d.du.length());
            dv = dv.max(d.dv.length());
        }
    }
    let step = |s: f64| if s > 0.0 { length / s } else { length };
    DVec2::new(step(du), step(dv))
}

/// Brings `uv` by whole periods to the turn that holds the window.
pub(crate) fn into_window(
    surface: &Surface,
    window: (Interval, Interval),
    uv: DVec2,
    eps: DVec2,
) -> DVec2 {
    let turn = |x: f64, w: Interval, period: Option<f64>, e: f64| {
        period.map_or(x, |p| {
            let start = w.lo - e;
            let y = start + (x - start).rem_euclid(p);
            // Just below the window rather than a turn above it.
            if y > w.hi + e && y - p >= w.lo - 2.0 * e {
                y - p
            } else {
                y
            }
        })
    };
    DVec2::new(
        turn(uv.x, window.0, surface.period_u(), eps.x),
        turn(uv.y, window.1, surface.period_v(), eps.y),
    )
}

impl Model {
    /// Where the point `p`, which lies on the surface of `face`, is with respect
    /// to the face. `On` means within tolerance of an edge that is not a seam.
    pub fn place(&self, face: &FaceIn, p: DVec3, tol: &mf_math::Tol) -> Place {
        let near = BESIDE * tol.linear;
        for &(e, seam) in &face.edges {
            let e = &self.edges[e];
            if !seam && e.bounds.contains(p) && curve_distance(&e.curve, e.range, p, tol).0 <= near
            {
                return Place::On;
            }
        }
        if !face.bounds.inflate(near).contains(p) {
            return Place::Out;
        }
        let foot = face.surface.closest_point(p, tol);
        let eps = param_step(&face.surface, face.window, MEET * tol.linear);
        let mut q = into_window(&face.surface, face.window, DVec2::new(foot.u, foot.v), eps);
        // On a seam or a pole, step off it into the rectangle: `p` is away
        // from every true boundary, so the answer does not change.
        let inward = |x: f64, w: Interval, e: f64| {
            if (x - w.lo).abs() <= e {
                w.lo + e
            } else if (x - w.hi).abs() <= e {
                w.hi - e
            } else {
                x
            }
        };
        q = DVec2::new(
            inward(q.x, face.window.0, eps.x),
            inward(q.y, face.window.1, eps.y),
        );
        let loops = face
            .loops
            .iter()
            .map(|l| l.iter().map(|u| (&u.pcurve, u.range, u.shift)));
        // A loop may sit a whole turn away from the outer one.
        let turns = |period: Option<f64>| match period {
            Some(p) => vec![0.0, -p, p],
            None => vec![0.0],
        };
        if face.loops.len() == 1 {
            return if inside(loops, q) {
                Place::In
            } else {
                Place::Out
            };
        }
        let boxes = face.loop_boxes.get_or_init(|| {
            face.loops
                .iter()
                .map(|l| loop_box(l.iter().map(|u| (&u.pcurve, u.range, u.shift)), eps))
                .collect()
        });
        let mut odd = false;
        for (rank, (l, b)) in loops.zip(boxes).enumerate() {
            let l: Vec<Arc2> = l.collect();
            let mut hit = false;
            for u in turns(face.surface.period_u()) {
                for v in turns(face.surface.period_v()) {
                    let q = q + DVec2::new(u, v);
                    if b.is_none_or(|b| holds(&b, q)) {
                        hit |= inside([l.iter().copied()], q);
                    }
                }
            }
            if rank == 0 {
                odd = hit;
            } else if hit {
                return Place::Out;
            }
        }
        if odd { Place::In } else { Place::Out }
    }
}
