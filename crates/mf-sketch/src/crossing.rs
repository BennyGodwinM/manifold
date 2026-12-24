//! Places where curves cross, touch or overlap other than at shared ends.

use mf_geom::{Curve2, HitKind, ParamCurve, SolveOptions, curve_curve_2d};
use mf_math::{DVec2, Interval, Tol};

use crate::entity::{EntityId, Geometry};
use crate::error::SketchError;
use crate::shape::{self, Built, Shape};
use crate::sketch::Sketch;

/// Tangent turning after which a spline is cut before looking for
/// self-intersections: a piece turning less than half a turn has none.
const PIECE_TURN: f64 = 1.2;
/// Turning between two samples of a spline.
const SAMPLE_TURN: f64 = 0.2;
/// Most samples of one spline.
const MAX_SAMPLES: usize = 1024;
/// Contacts this many tolerances from a joint belong to the joint.
const JOINT_SLACK: f64 = 4.0;

/// How two curves meet where they should not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrossingKind {
    /// They cross at an angle.
    Crossing,
    /// They touch tangentially.
    Tangent,
    /// They run along each other.
    Overlap,
}

/// One contact between curves. `a == b` for a spline meeting itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crossing {
    /// Where (the middle of an overlap).
    pub point: DVec2,
    /// The curve with the smaller id.
    pub a: EntityId,
    /// The other curve.
    pub b: EntityId,
    /// What happens there.
    pub kind: CrossingKind,
}

/// A curve to be tested.
pub(crate) struct Subject {
    pub id: EntityId,
    pub shape: Shape,
    pub spline: bool,
}

/// Every non-construction curve that can be built.
pub(crate) fn subjects(s: &Sketch, tol: &Tol) -> Result<Vec<Subject>, SketchError> {
    let mut out = Vec::new();
    for (id, e) in s.entities() {
        if e.construction || matches!(e.geometry, Geometry::Point { .. }) {
            continue;
        }
        if let Built::Curve(shape) = shape::build(s, &e.geometry, tol)? {
            let spline = matches!(
                e.geometry,
                Geometry::Spline { .. } | Geometry::ControlSpline { .. }
            );
            out.push(Subject { id, shape, spline });
        }
    }
    Ok(out)
}

type Bounds = Option<(DVec2, DVec2)>;

fn bounds(c: &Curve2, range: Interval) -> Bounds {
    c.bounding_box(range).ok().map(|b| (b.min, b.max))
}

fn apart(a: Bounds, b: Bounds, slack: f64) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => {
            a.0.cmpgt(b.1 + DVec2::splat(slack)).any() || b.0.cmpgt(a.1 + DVec2::splat(slack)).any()
        }
        _ => false,
    }
}

/// Whether a contact is just the two curves being joined end to end.
fn at_joint(a: &Shape, b: &Shape, t_a: f64, p: DVec2, tangent: bool, tol: &Tol) -> bool {
    let (Some(ea), Some(eb)) = (a.ends, b.ends) else {
        return false;
    };
    ea.iter().enumerate().any(|(i, &v)| {
        if !eb.iter().any(|&w| v.distance(w) <= tol.linear) {
            return false;
        }
        if v.distance(p) <= JOINT_SLACK * tol.linear {
            return true;
        }
        // Tangent curves stay within tolerance for a while after a joint.
        let end = if i == 0 { a.range.lo } else { a.range.hi };
        let mid = a.curve.eval(0.5 * (t_a + end));
        tangent && b.curve.closest_point(mid, tol).distance <= 2.0 * tol.linear
    })
}

fn pair(a: &Subject, b: &Subject, tol: &Tol, out: &mut Vec<Crossing>) -> Result<(), SketchError> {
    let (x, y) = (&a.shape, &b.shape);
    let hits = curve_curve_2d(
        &x.curve,
        x.range,
        &y.curve,
        y.range,
        tol,
        &SolveOptions::default(),
    )
    .map_err(|e| SketchError::Intersection {
        a: a.id,
        b: b.id,
        reason: e.to_string(),
    })?;
    for h in hits.points {
        let tangent = h.kind == HitKind::Tangent;
        if !at_joint(x, y, h.t_a, h.point, tangent, tol) {
            out.push(Crossing {
                point: h.point,
                a: a.id,
                b: b.id,
                kind: if tangent {
                    CrossingKind::Tangent
                } else {
                    CrossingKind::Crossing
                },
            });
        }
    }
    for o in hits.overlaps {
        out.push(Crossing {
            point: x.curve.eval(0.5 * (o.a.lo + o.a.hi)),
            a: a.id,
            b: b.id,
            kind: CrossingKind::Overlap,
        });
    }
    Ok(())
}

/// Chord deviation of the samples that find where a spline turns, as a share of
/// its size: finer than any turn worth a cut.
const PIECE_CHORD: f64 = 1e-3;

/// Cuts a spline where its tangent has turned by [`PIECE_TURN`].
fn pieces(s: &Shape) -> Vec<Interval> {
    let size = bounds(&s.curve, s.range).map_or(1.0, |b| b.0.distance(b.1));
    let t = s
        .curve
        .sample(s.range, size * PIECE_CHORD, SAMPLE_TURN, MAX_SAMPLES);
    let mut out = Vec::new();
    let (mut from, mut turned) = (s.range.lo, 0.0);
    for w in t.windows(2) {
        turned += s.curve.tangent(w[0]).angle_to(s.curve.tangent(w[1])).abs();
        if turned > PIECE_TURN && w[1] < s.range.hi {
            out.push(Interval { lo: from, hi: w[1] });
            (from, turned) = (w[1], 0.0);
        }
    }
    out.push(Interval {
        lo: from,
        hi: s.range.hi,
    });
    out
}

fn own(a: &Subject, tol: &Tol, out: &mut Vec<Crossing>) -> Result<(), SketchError> {
    let c = &a.shape.curve;
    let parts = pieces(&a.shape);
    let boxes: Vec<Bounds> = parts.iter().map(|&r| bounds(c, r)).collect();
    let closed = a.shape.ends.is_none();
    let found = out.len();
    for i in 0..parts.len() {
        for j in i + 1..parts.len() {
            if apart(boxes[i], boxes[j], tol.linear) {
                continue;
            }
            let hits = curve_curve_2d(c, parts[i], c, parts[j], tol, &SolveOptions::default())
                .map_err(|e| SketchError::Intersection {
                    a: a.id,
                    b: a.id,
                    reason: e.to_string(),
                })?;
            let mut joints = Vec::new();
            if j == i + 1 {
                joints.push(c.eval(parts[i].hi));
            }
            if closed && i == 0 && j == parts.len() - 1 {
                joints.push(c.eval(a.shape.range.lo));
            }
            let contacts = hits
                .points
                .iter()
                .map(|h| (h.point, h.kind == HitKind::Tangent, false))
                .chain(
                    hits.overlaps
                        .iter()
                        .map(|o| (c.eval(0.5 * (o.a.lo + o.a.hi)), true, true)),
                );
            for (p, tangent, overlap) in contacts {
                let joined = !overlap
                    && joints
                        .iter()
                        .any(|v| v.distance(p) <= JOINT_SLACK * tol.linear);
                let seen = out[found..]
                    .iter()
                    .any(|x| x.point.distance(p) <= JOINT_SLACK * tol.linear);
                if !joined && !seen {
                    out.push(Crossing {
                        point: p,
                        a: a.id,
                        b: a.id,
                        kind: if overlap {
                            CrossingKind::Overlap
                        } else if tangent {
                            CrossingKind::Tangent
                        } else {
                            CrossingKind::Crossing
                        },
                    });
                }
            }
        }
    }
    Ok(())
}

/// Contacts of all subjects, ordered by entity ids, and the errors of the
/// pairs that could not be decided.
pub(crate) fn find(list: &[Subject], tol: &Tol) -> (Vec<Crossing>, Vec<SketchError>) {
    let boxes: Vec<Bounds> = list
        .iter()
        .map(|s| bounds(&s.shape.curve, s.shape.range))
        .collect();
    let (mut out, mut failed) = (Vec::new(), Vec::new());
    for (i, a) in list.iter().enumerate() {
        if a.spline
            && let Err(e) = own(a, tol, &mut out)
        {
            failed.push(e);
        }
        for (j, b) in list.iter().enumerate().skip(i + 1) {
            if !apart(boxes[i], boxes[j], tol.linear)
                && let Err(e) = pair(a, b, tol, &mut out)
            {
                failed.push(e);
            }
        }
    }
    (out, failed)
}

impl Sketch {
    /// Every place where non-construction curves cross, touch or overlap away
    /// from shared end points, and where a spline meets itself.
    pub fn crossings(&self, tol: &Tol) -> Result<Vec<Crossing>, SketchError> {
        let (found, failed) = find(&subjects(self, tol)?, tol);
        match failed.into_iter().next() {
            Some(e) => Err(e),
            None => Ok(found),
        }
    }
}
