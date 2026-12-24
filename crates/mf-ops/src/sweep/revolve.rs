//! Revolution.
//!
//! The profile is mapped to the meridian half plane `(r, z)`: `r` the distance
//! from the axis, `z` the position along it. There a loop runs with the
//! material on its left, and each curve gives one face whose surface has the
//! longitude as `u`.

use std::f64::consts::{FRAC_PI_2, TAU};

use mf_geom::{Curve2, Line2, ParamCurve, SolveOptions, curve_curve_2d};
use mf_math::{DAffine2, DVec2, DVec3, Frame, Interval, Tol};
use mf_topo::{Body, BodyBuilder, BodyKind, Role};

use super::faces::ring_faces;
use super::profile::Profile;
use super::seg::{Ring, Seg};
use super::{Placed, check, name, planar_face};
use crate::error::OpsError;
use crate::primitives::{bad, check_frame, finish, geom, span};

use crate::reason::Reason;
use mf_geom::Rad;

/// Samples per span at which the side of the axis is checked.
const SPAN_SAMPLES: i32 = 4;
/// Samples along a curve at which crossing the axis is checked.
const CURVE_SAMPLES: i32 = 16;

/// Times the square root of tolerance times length: how far a curve touching
/// the axis may dip within tolerance of it.
const TOUCH_REACH: f64 = 4.0;

pub(super) const OP: &str = "revolve";

/// The axis frame (`x` radial at longitude zero, `z` along the axis) and the
/// longitudes swept.
pub(super) struct Turn {
    pub axis: Frame,
    pub angles: Interval,
    pub full: bool,
}

impl Turn {
    pub fn radial(&self, a: f64) -> DVec3 {
        let (s, c) = a.sin_cos();
        self.axis.x * c + self.axis.y * s
    }

    pub fn tangent(&self, a: f64) -> DVec3 {
        self.radial(a + FRAC_PI_2)
    }

    pub fn point(&self, p: DVec2, a: f64) -> DVec3 {
        self.axis.origin + self.radial(a) * p.x + self.axis.z * p.y
    }

    pub fn vector(&self, v: DVec2, a: f64) -> DVec3 {
        self.radial(a) * v.x + self.axis.z * v.y
    }

    /// The longitudes with their own meridian edges: both ends of a partial
    /// turn, the seam of a full one.
    pub fn meridians(&self) -> [f64; 2] {
        if self.full {
            [self.angles.lo; 2]
        } else {
            [self.angles.lo, self.angles.hi]
        }
    }
}

/// Revolves a profile drawn in the `xy` plane of `frame` about an axis in that
/// plane, through `axis_point` along `axis_dir` (both in plane coordinates).
///
/// `start_angle < end_angle` are measured from the sketch plane, right-handed
/// about the axis direction; a sweep of a full turn has no caps. The profile
/// must lie on one side of the axis. It may touch it along straight pieces and
/// at their ends, but not at an isolated point.
pub fn revolve(
    profile: &Profile,
    frame: Frame,
    axis_point: DVec2,
    axis_dir: DVec2,
    start_angle: f64,
    end_angle: f64,
    tol: &Tol,
) -> Result<Body, OpsError> {
    let frame = check_frame(OP, &frame, tol)?;
    let d = axis_dir
        .try_normalize()
        .filter(|_| axis_point.is_finite())
        .ok_or_else(|| bad(OP, Reason::BadAxis))?;
    let sweep = end_angle - start_angle;
    if !(start_angle.is_finite()
        && end_angle.is_finite()
        && sweep > tol.angular
        && sweep <= TAU + tol.angular)
    {
        return Err(bad(
            OP,
            Reason::BadTurnAngles {
                start: Rad(start_angle),
                end: Rad(end_angle),
            },
        ));
    }
    let full = sweep >= TAU - tol.angular;
    // Whole turns of the start change nothing.
    let start = start_angle % TAU;
    let hi = start + if full { TAU } else { sweep };

    let raw = check::rings(OP, profile, tol)?;
    // `r` grows to the chosen side of the axis.
    let meridian = |side: DVec2| {
        DAffine2::from_cols(
            DVec2::new(side.x, d.x),
            DVec2::new(side.y, d.y),
            DVec2::new(-side.dot(axis_point), -d.dot(axis_point)),
        )
    };
    let mut side = d.perp();
    let mut rings = map(&raw, &meridian(side), tol)?;
    if farthest(&rings) < 0.0 {
        side = -side;
        rings = map(&raw, &meridian(side), tol)?;
    }
    for ring in &rings {
        on_one_side(ring, tol)?;
    }
    let mut rings = check::region(OP, rings, tol)?;
    snap(&mut rings, tol);

    let x = frame.x * side.x + frame.y * side.y;
    let z = frame.x * d.x + frame.y * d.y;
    let turn = Turn {
        axis: Frame {
            origin: frame.point_to_world(DVec3::new(axis_point.x, axis_point.y, 0.0)),
            x,
            y: z.cross(x),
            z,
        },
        angles: span(start, hi),
        full,
    };

    let mut b = BodyBuilder::new(BodyKind::Solid);
    let mut caps: [Vec<Vec<(Placed, bool)>>; 2] = [Vec::new(), Vec::new()];
    for ring in &mut rings {
        let [start, end] = ring_faces(&mut b, &turn, ring, tol)?;
        caps[0].push(start);
        caps[1].push(end);
    }
    if !full {
        for (k, role) in [(0, Role::StartCap), (1, Role::EndCap)] {
            let a = turn.meridians()[k];
            let (x, y) = if k == 0 {
                (turn.radial(a), turn.axis.z)
            } else {
                (turn.axis.z, turn.radial(a))
            };
            let plane = Frame {
                origin: turn.axis.origin,
                x,
                y,
                z: x.cross(y),
            };
            let loops: Vec<Vec<(&Placed, bool)>> = caps[k]
                .iter()
                .map(|c| {
                    let mut chain: Vec<_> = c.iter().map(|(e, r)| (e, *r)).collect();
                    // The end cap faces the other way.
                    if k == 1 {
                        chain.reverse();
                        for c in &mut chain {
                            c.1 = !c.1;
                        }
                    }
                    chain
                })
                .collect();
            planar_face(OP, &mut b, plane, name(role, 0), &loops)?;
        }
    }
    finish(OP, b, tol)
}

fn map(rings: &[Ring], m: &DAffine2, tol: &Tol) -> Result<Vec<Ring>, OpsError> {
    rings
        .iter()
        .map(|r| {
            let segs = r
                .segs
                .iter()
                .map(|s| s.transformed(OP, m, tol))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Ring::new(segs))
        })
        .collect()
}

/// The `r` of largest magnitude among samples of the profile, with its sign.
fn farthest(rings: &[Ring]) -> f64 {
    let mut best: f64 = 0.0;
    for s in rings.iter().flat_map(|r| &r.segs) {
        for w in s.curve.breaks(s.range).windows(2) {
            for k in 0..=SPAN_SAMPLES {
                let r = s
                    .curve
                    .eval(w[0] + (w[1] - w[0]) * f64::from(k) / f64::from(SPAN_SAMPLES))
                    .x;
                if r.abs() > best.abs() {
                    best = r;
                }
            }
        }
    }
    best
}

pub(super) fn on_axis(s: &Seg, tol: &Tol) -> Result<bool, OpsError> {
    let b = geom(OP, s.curve.bounding_box(s.range))?;
    Ok(b.min.x >= -tol.linear && b.max.x <= tol.linear)
}

/// No curve may cross the axis or touch it away from its ends, and a loop may
/// reach it only along a straight piece.
fn on_one_side(ring: &Ring, tol: &Tol) -> Result<(), OpsError> {
    let n = ring.segs.len();
    let flat = ring
        .segs
        .iter()
        .map(|s| on_axis(s, tol))
        .collect::<Result<Vec<_>, _>>()?;
    for (i, s) in ring.segs.iter().enumerate() {
        if flat[i] {
            continue;
        }
        let crosses = || bad(OP, Reason::CrossesAxis { curve: s.element });
        let b = geom(OP, s.curve.bounding_box(s.range))?;
        if b.min.x > tol.linear {
            continue;
        }
        let axis = Curve2::Line(geom(OP, Line2::new(DVec2::ZERO, DVec2::Y))?);
        let reach = span(b.min.y - 1.0, b.max.y + 1.0);
        let found = geom(
            OP,
            curve_curve_2d(
                &s.curve,
                s.range,
                &axis,
                reach,
                tol,
                &SolveOptions::default(),
            ),
        )?;
        let length = geom(OP, s.curve.length(s.range, tol))?;
        let slack = TOUCH_REACH * (tol.linear * length).sqrt();
        let at_end = |p: DVec2| p.distance(s.start()) <= slack || p.distance(s.end()) <= slack;
        let negative = (0..=CURVE_SAMPLES).any(|k| {
            s.curve
                .eval(s.range.lerp(f64::from(k) / f64::from(CURVE_SAMPLES)))
                .x
                < -tol.linear
        });
        if negative || !found.overlaps.is_empty() {
            return Err(crosses());
        }
        if found.points.iter().any(|h| !at_end(h.point)) {
            return Err(crosses());
        }
    }
    for i in 0..n {
        let prev = (i + n - 1) % n;
        if ring.points[i].x.abs() <= tol.linear && !flat[i] && !flat[prev] {
            return Err(bad(OP, Reason::TouchesAxisAtPoint));
        }
    }
    // A closed curve touching the axis away from its start was rejected above;
    // at its start it has no straight piece and is caught by the junction rule.
    Ok(())
}

/// Puts junctions near the axis exactly on it.
fn snap(rings: &mut [Ring], tol: &Tol) {
    for ring in rings {
        for p in &mut ring.points {
            if p.x.abs() <= tol.linear {
                p.x = 0.0;
            }
        }
    }
}
