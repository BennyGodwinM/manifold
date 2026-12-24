//! Points where the normals are parallel: branch points, tangent curves,
//! isolated contacts and the near misses that hide small loops.

use std::f64::consts::{PI, TAU};

use super::side::perpendicular;
use mf_math::{DVec2, DVec3};

use super::newton::{ROWS, Vector, root};
use super::pair::{Mode, Pair, Point};
use crate::error::GeomError;
use crate::reasons::Reason;
use crate::surface::Surface;

/// Newton steps for a height over an analytic surface (quadratic convergence
/// needs far fewer).
const HEIGHT_STEPS: usize = 30;
/// A normal line meeting the surface with a smaller cosine than this is
/// treated as grazing it.
const GRAZING: f64 = 1e-3;
/// Newton step, as a share of the model scale, that no longer changes a height.
const HEIGHT_STEP_GOAL: f64 = 1e-15;
/// Residual asked of the height solve over a NURBS, as a share of the scale.
const HEIGHT_GOAL: f64 = 1e-14;
/// Iterations of the height solve over a NURBS.
const HEIGHT_ITERATIONS: usize = 50;
/// Share of the linear tolerance to which a height must be solved.
const HEIGHT_ACCEPT: f64 = 1e-2;
/// Residual asked of the contact point solve, as a share of the scale.
const CONTACT_GOAL: f64 = 1e-12;
/// Residual above this share of the scale means no contact point was found.
const CONTACT_ACCEPT: f64 = 1e-6;
/// Radius of the probing circle as a share of the local surface size.
const PROBE_RADIUS: f64 = 4e-3;
/// Offset of the sample angles, to miss symmetric directions.
const SAMPLE_PHASE: f64 = 0.0137;
/// Height differences below this share of the scale are rounding noise.
const HEIGHT_NOISE: f64 = 1e-11;
/// Share of the largest height difference that counts as clearly signed.
const CLEAR_SIGN: f64 = 1e-4;
/// Bisection steps for the direction of a ray: down to `f64` resolution of an
/// angle between two samples.
const RAY_BISECTIONS: usize = 50;
/// Smallest height, as a share of the largest, above which the contact is an
/// isolated point.
const ISOLATED: f64 = 2e-2;
/// Golden section steps for the flattest direction.
const SECTION_STEPS: usize = 40;
/// Sine of the angle between the normals below which a followed point is still
/// tangent.
const STILL_TANGENT: f64 = 1e-5;
/// Probes around a near miss; a fixed fan that seeds Newton.
const NEAR_MISS_PROBES: usize = 8;
/// Smallest reach of a cone ruling across the tangent plane (rounding noise).
const NO_REACH: f64 = 1e-12;
/// Rounding allowance on a cosine at one.
const COSINE_SLACK: f64 = 1e-9;

/// Samples of the height difference on a circle around a contact.
const SAMPLES: usize = 72;

/// What the surfaces do around a contact point.
pub(crate) enum Contact {
    Isolated,
    /// Curves through the point, leaving in these directions.
    Branch(Vec<DVec3>),
    /// The surfaces are tangent along a curve through the point.
    Along(DVec3),
}

pub(crate) struct Touch {
    pub at: Point,
    pub contact: Contact,
    /// Distance within which the surfaces stay within tolerance.
    pub zone: f64,
}

/// Height difference of the surfaces over the tangent plane at a point.
struct Heights<'a> {
    pair: &'a Pair,
    at: Point,
    e1: DVec3,
    e2: DVec3,
    radius: f64,
}

impl Heights<'_> {
    /// Height of side `i` above the tangent plane point `x`.
    fn height(&self, i: usize, x: DVec3) -> Option<f64> {
        let n = self.at.n[0];
        let side = &self.pair.sides[i];
        if !side.is_nurbs() {
            let mut h = 0.0;
            for _ in 0..HEIGHT_STEPS {
                let f = side.field(x + n * h)?;
                let slope = f.grad.dot(n);
                if slope.abs() < GRAZING {
                    return None;
                }
                let step = f.g / slope;
                h -= step;
                if step.abs() <= HEIGHT_STEP_GOAL * self.pair.scale.max(1.0) {
                    break;
                }
            }
            return Some(h);
        }
        let uv = self.at.uv[i];
        let f = |y: Vector| {
            let d = side.extended(DVec2::new(y[0], y[1])).0 - x - n * y[2];
            let mut r = [0.0; ROWS];
            r[..3].copy_from_slice(&d.to_array());
            r
        };
        let scale = [side.u.length(), side.v.length(), self.radius, 0.0];
        let goal = HEIGHT_GOAL * self.pair.scale.max(1.0);
        let found = root(3, f, [uv.x, uv.y, 0.0, 0.0], scale, goal, HEIGHT_ITERATIONS);
        (found.error <= HEIGHT_ACCEPT * self.pair.tol.linear).then_some(found.x[2])
    }

    fn difference(&self, x: DVec3) -> Option<f64> {
        Some(self.height(1, x)? - self.height(0, x)?)
    }

    fn around(&self, angle: f64) -> Option<f64> {
        let d = self.e1 * angle.cos() + self.e2 * angle.sin();
        self.difference(self.at.p + d * self.radius)
    }

    fn direction(&self, angle: f64) -> DVec3 {
        self.e1 * angle.cos() + self.e2 * angle.sin()
    }
}

/// A length over which the surfaces can be taken as quadratic.
fn local_size(pair: &Pair, p: DVec3) -> f64 {
    let mut size = pair.scale;
    for side in &pair.sides {
        let r = match &side.surface {
            Surface::Cylinder(c) => c.radius(),
            Surface::Sphere(s) => s.radius(),
            Surface::Torus(t) => t.minor(),
            Surface::Cone(c) => {
                let f = c.frame();
                let q = p - (f.origin + f.z * c.apex_v());
                q.length()
            }
            _ => f64::INFINITY,
        };
        size = size.min(r);
    }
    size
}

/// Solves for parallel normals near `x0`. Returns the point of the first
/// surface and the gap to the second.
pub(crate) fn collinear(pair: &Pair, x0: Vector) -> Option<(Point, f64)> {
    let [a, b] = [&pair.sides[0], &pair.sides[1]];
    let n = match (a.is_nurbs(), b.is_nurbs()) {
        (false, _) => 3,
        (true, false) => 2,
        (true, true) => 4,
    };
    let f = |x: Vector| {
        let mut r = [0.0; ROWS];
        let normals = pair.normals(x);
        let cross = normals[0].cross(normals[1]) * pair.scale;
        r[..3].copy_from_slice(&cross.to_array());
        if !a.is_nurbs() {
            r[3] = a.field(pair.space(x)).map_or(0.0, |f| f.g);
        } else if b.is_nurbs() {
            let d = pair.space(x) - b.extended(DVec2::new(x[2], x[3])).0;
            r[3..6].copy_from_slice(&d.cross(normals[0]).to_array());
        }
        r
    };
    let mut scale = [pair.scale; 4];
    if a.is_nurbs() {
        (scale[0], scale[1]) = (a.u.length(), a.v.length());
    }
    if b.is_nurbs() {
        (scale[2], scale[3]) = (b.u.length(), b.v.length());
    }
    let goal = CONTACT_GOAL * pair.scale.max(1.0);
    let found = root(n, f, x0, scale, goal, pair.max_iterations);
    if found.error.is_nan() || found.error > CONTACT_ACCEPT * pair.scale {
        return None;
    }
    let point = pair.point(found.x, None);
    Some((point, pair.gap(found.x)))
}

/// Classifies the contact at a point of both surfaces with parallel normals.
/// Also returns the heights needed to seed loops around a near miss.
pub(crate) fn classify(pair: &Pair, at: Point) -> Result<Touch, GeomError> {
    let flat = GeomError::Undecided(Reason::TouchTooFlat);
    let n = at.n[0];
    let e1 = perpendicular(n);
    let e2 = n.cross(e1);
    let radius = PROBE_RADIUS * local_size(pair, at.p);
    let h = Heights {
        pair,
        at,
        e1,
        e2,
        radius,
    };
    let base = h.difference(at.p).ok_or(flat.clone())?;
    let angle = |i: usize| TAU * i as f64 / SAMPLES as f64 + SAMPLE_PHASE;
    let mut d = Vec::with_capacity(SAMPLES);
    for i in 0..SAMPLES {
        d.push(h.around(angle(i)).ok_or(flat.clone())? - base);
    }
    let top = d.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
    if top.is_nan() || top <= HEIGHT_NOISE * pair.scale.max(1.0) {
        return Err(flat);
    }
    let zone = radius * (pair.tol.linear / top).sqrt();
    let touch = |contact| Touch { at, contact, zone };
    let clear: Vec<usize> = (0..SAMPLES)
        .filter(|&i| d[i].abs() > CLEAR_SIGN * top)
        .collect();
    let mut rays = Vec::new();
    for (k, &i) in clear.iter().enumerate() {
        let j = clear[(k + 1) % clear.len()];
        if (d[i] > 0.0) == (d[j] > 0.0) {
            continue;
        }
        let (mut lo, mut hi) = (angle(i), angle(j));
        if hi < lo {
            hi += TAU;
        }
        for _ in 0..RAY_BISECTIONS {
            let mid = 0.5 * (lo + hi);
            let v = h.around(mid).ok_or(flat.clone())? - base;
            if (v > 0.0) == (d[i] > 0.0) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        rays.push(h.direction(0.5 * (lo + hi)));
    }
    if !rays.is_empty() {
        return Ok(touch(Contact::Branch(rays)));
    }
    let lowest = (0..SAMPLES)
        .min_by(|&i, &j| d[i].abs().total_cmp(&d[j].abs()))
        .unwrap_or(0);
    if d[lowest].abs() > ISOLATED * top {
        return Ok(touch(Contact::Isolated));
    }
    // Golden section for the flattest direction, then try to follow it.
    let step = PI * 2.0 / SAMPLES as f64;
    let (mut lo, mut hi) = (angle(lowest) - step, angle(lowest) + step);
    for _ in 0..SECTION_STEPS {
        let (a, b) = (lo + (hi - lo) * 0.382, lo + (hi - lo) * 0.618);
        let va = h.around(a).ok_or(flat.clone())? - base;
        let vb = h.around(b).ok_or(flat.clone())? - base;
        if va.abs() < vb.abs() {
            hi = b;
        } else {
            lo = a;
        }
    }
    let dir = h.direction(0.5 * (lo + hi));
    let follows = [1.0, -1.0].into_iter().any(|sign| {
        let step = dir * (sign * 4.0 * radius.max(zone));
        pair.correct(
            pair.predict(&at, step),
            Mode::Touching,
            Some((at.p + step, dir)),
            Some(at.uv),
        )
        .is_some_and(|q| q.n[0].cross(q.n[1]).length() <= STILL_TANGENT)
    });
    Ok(touch(if follows {
        Contact::Along(dir)
    } else {
        Contact::Isolated
    }))
}

/// Points to start Newton from to catch the small loops or close branches of a
/// near miss at `at` with the given gap.
pub(crate) fn around_near_miss(pair: &Pair, at: Point, gap: f64) -> Vec<Vector> {
    let n = at.n[0];
    let e1 = perpendicular(n);
    let e2 = n.cross(e1);
    let radius = PROBE_RADIUS * local_size(pair, at.p);
    let h = Heights {
        pair,
        at,
        e1,
        e2,
        radius,
    };
    let Some(base) = h.difference(at.p) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for i in 0..NEAR_MISS_PROBES {
        let angle = PI * i as f64 / 4.0 + SAMPLE_PHASE;
        let Some(v) = h.around(angle) else { continue };
        let change = v - base;
        // Only towards where the difference heads to zero.
        if change * base >= 0.0 {
            continue;
        }
        let reach = radius * (gap / change.abs()).sqrt();
        out.push(pair.predict(&at, h.direction(angle) * reach));
    }
    out
}

/// Directions of the curves leaving a cone apex that lies on the other
/// surface: the rulings in that surface's tangent plane.
pub(crate) fn apex_rays(pair: &Pair, i: usize, at: &Point) -> Vec<DVec3> {
    let Surface::Cone(c) = &pair.sides[i].surface else {
        return Vec::new();
    };
    let m = at.n[1 - i];
    let a = c.frame().z * c.half_angle().signum();
    let (sin, cos) = c.half_angle().abs().sin_cos();
    let across = m - a * m.dot(a);
    let reach = sin * across.length();
    let need = -a.dot(m) * cos;
    if reach <= NO_REACH {
        return Vec::new();
    }
    let ratio = need / reach;
    if ratio.abs() > 1.0 + COSINE_SLACK {
        return Vec::new();
    }
    let e1 = across.normalize();
    let e2 = a.cross(e1);
    let ray = |psi: f64| a * cos + (e1 * psi.cos() + e2 * psi.sin()) * sin;
    if ratio.abs() >= 1.0 - COSINE_SLACK {
        return vec![ray(if ratio > 0.0 { 0.0 } else { PI })];
    }
    let psi = ratio.acos();
    vec![ray(psi), ray(-psi)]
}
