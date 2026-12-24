//! Curve queries shared by the operations.

use std::f64::consts::TAU;

use mf_geom::{CurveCurve, ParamCurve, curve_curve_2d};
use mf_math::{DVec2, Interval, Tol};

use super::EditOptions;
use crate::entity::{EntityId, Geometry};
use crate::error::SketchError;
use crate::shape::{self, Built, Shape};
use crate::sketch::Sketch;

/// The curve of an entity, which must have a length.
pub(super) fn shape_of(s: &Sketch, id: EntityId, tol: &Tol) -> Result<Shape, SketchError> {
    match shape::build(s, &s.entity(id)?.geometry, tol)? {
        Built::Curve(c) => Ok(c),
        _ => Err(SketchError::Operation("sketch.degenerate_curve")),
    }
}

/// Parameter of the point of the covered part nearest to `p`.
pub(super) fn param_near(c: &Shape, p: DVec2, tol: &Tol) -> f64 {
    let t = c.curve.closest_point(p, tol).t;
    let t = match c.curve.period() {
        Some(period) => c.range.lo + (t - c.range.lo).rem_euclid(period),
        None => t,
    };
    if t >= c.range.lo && t <= c.range.hi {
        t
    } else if c.curve.eval(c.range.lo).distance(p) <= c.curve.eval(c.range.hi).distance(p) {
        c.range.lo
    } else {
        c.range.hi
    }
}

pub(super) fn meet(
    a: (EntityId, &Shape),
    range_a: Interval,
    b: (EntityId, &Shape),
    tol: &Tol,
    o: &EditOptions,
) -> Result<CurveCurve<DVec2>, SketchError> {
    curve_curve_2d(
        &a.1.curve,
        range_a,
        &b.1.curve,
        b.1.range,
        tol,
        &o.intersect,
    )
    .map_err(|e| SketchError::Intersection {
        a: a.0,
        b: b.0,
        reason: e.to_string(),
    })
}

/// Parameters on `id` (over `range`) where other non-construction curves meet
/// it, with the curve met.
pub(super) fn cutters(
    s: &Sketch,
    id: EntityId,
    target: &Shape,
    range: Interval,
    tol: &Tol,
    o: &EditOptions,
) -> Result<Vec<(f64, EntityId)>, SketchError> {
    let mut out = Vec::new();
    for (other, e) in s.entities() {
        if other == id || e.construction || matches!(e.geometry, Geometry::Point { .. }) {
            continue;
        }
        let Built::Curve(shape) = shape::build(s, &e.geometry, tol)? else {
            continue;
        };
        let hits = meet((id, target), range, (other, &shape), tol, o)?;
        out.extend(hits.points.iter().map(|h| (h.t_a, other)));
        for x in hits.overlaps {
            out.extend([(x.a.lo, other), (x.a.hi, other)]);
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    Ok(out)
}

/// Ties a new end point to the curve it was cut or extended to: to its end if
/// they meet there, else onto the curve. Splines take no points.
pub(super) fn tie(
    s: &mut Sketch,
    point: EntityId,
    to: EntityId,
    tol: &Tol,
) -> Result<(), SketchError> {
    let at = s.point(point)?;
    let g = s.entity(to)?.geometry.clone();
    for end in g.end_points().into_iter().flatten() {
        if end == point {
            return Ok(());
        }
        if s.point(end)?.distance(at) <= tol.linear {
            return s.coincide(point, end);
        }
    }
    if matches!(g, Geometry::Spline { .. } | Geometry::ControlSpline { .. }) {
        return Ok(());
    }
    s.coincide(point, to)
}

/// The geometry covering `[lo, hi]` of a curve, between two existing points.
/// Parameters of a closed conic may run past a full turn.
pub(super) fn piece(
    s: &mut Sketch,
    original: &Geometry,
    shape: &Shape,
    lo: f64,
    hi: f64,
    [start, end]: [EntityId; 2],
) -> Result<Geometry, SketchError> {
    Ok(match *original {
        Geometry::Line { .. } => Geometry::Line { start, end },
        Geometry::Arc { center, ccw, .. } => Geometry::Arc {
            center,
            start,
            end,
            ccw,
        },
        Geometry::Circle { center, .. } => Geometry::Arc {
            center,
            start,
            end,
            ccw: true,
        },
        Geometry::Ellipse {
            center,
            radius_x,
            radius_y,
            angle,
        }
        | Geometry::EllipseArc {
            center,
            radius_x,
            radius_y,
            angle,
            ..
        } => Geometry::EllipseArc {
            center,
            radius_x,
            radius_y,
            angle,
            start,
            end,
        },
        Geometry::Spline { .. } | Geometry::ControlSpline { .. } => {
            let mf_geom::Curve2::Nurbs(n) = &shape.curve else {
                return Err(SketchError::Operation("sketch.spline_unsplittable"));
            };
            let part = n
                .sub_curve(Interval { lo, hi })
                .map_err(|_| SketchError::Operation("sketch.spline_unsplittable_there"))?;
            let inner = part.points();
            let mut control = vec![start];
            for &p in &inner[1..inner.len().saturating_sub(1)] {
                control.push(s.new_point(p)?);
            }
            control.push(end);
            Geometry::ControlSpline {
                control,
                knots: part.knots().to_vec(),
                degree: part.degree(),
            }
        }
        Geometry::Point { .. } => return Err(SketchError::Operation("sketch.point_no_parts")),
    })
}

/// Whether a curve closes on itself with no end.
pub(super) fn periodic(g: &Geometry) -> bool {
    matches!(g, Geometry::Circle { .. } | Geometry::Ellipse { .. })
}

/// `b` moved by whole turns to lie above `a`.
pub(super) fn after(a: f64, b: f64) -> f64 {
    if b > a { b } else { b + TAU }
}
