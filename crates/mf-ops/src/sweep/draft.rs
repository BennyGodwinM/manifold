//! Offsetting profile rings for drafted extrusions.
//!
//! Each curve moves by `d` towards the material (to the left of travel). The
//! junctions move linearly with `d`, so the edges between drafted faces are
//! straight. That holds for corners between lines and for tangent junctions; a
//! sharp corner on an arc would need a conic edge and is refused.

use mf_geom::{Circle2, Curve2, ParamCurve};
use mf_math::{DVec2, Tol};

use super::seg::{Ring, Seg};
use crate::error::OpsError;
use crate::primitives::{bad, geom, line2};

const OP: &str = "extrude";

/// Direction and rate, per unit offset, of each junction of a ring.
pub(super) fn miters(ring: &Ring, tol: &Tol) -> Result<Vec<DVec2>, OpsError> {
    if ring
        .segs
        .iter()
        .any(|s| matches!(s.curve, Curve2::Nurbs(_)))
    {
        return Err(OpsError::Unsupported {
            operation: OP,
            reason: "draft needs a profile of lines and circular arcs".into(),
        });
    }
    let n = ring.segs.len();
    (0..n)
        .map(|i| {
            let prev = &ring.segs[(i + n - 1) % n];
            let next = &ring.segs[i];
            let (a, b) = (
                prev.tangent_at(prev.range.hi),
                next.tangent_at(next.range.lo),
            );
            let arc = !(prev.is_line() && next.is_line());
            // Tangent to within what the linear tolerance can tell apart.
            let short = geom(OP, prev.curve.length(prev.range, tol))?
                .min(geom(OP, next.curve.length(next.range, tol))?);
            let angle = tol.angular.max(tol.linear / short);
            if arc && (a.perp_dot(b).abs() > angle || a.dot(b) <= 0.0) {
                return Err(OpsError::Unsupported {
                    operation: OP,
                    reason: format!(
                        "draft of a sharp corner on an arc (curves {} and {})",
                        prev.element, next.element
                    ),
                });
            }
            let (m, k) = (a.perp(), b.perp());
            let sum = 1.0 + m.dot(k);
            if sum <= tol.angular {
                return Err(bad(OP, "draft of a profile with a cusp"));
            }
            Ok((m + k) / sum)
        })
        .collect()
}

/// The ring moved `d` into the material. Errors if a curve vanishes.
pub(super) fn offset(ring: &Ring, miters: &[DVec2], d: f64, tol: &Tol) -> Result<Ring, OpsError> {
    let points: Vec<DVec2> = ring
        .points
        .iter()
        .zip(miters)
        .map(|(&p, &m)| p + m * d)
        .collect();
    let n = points.len();
    let collapse = |element: u64| {
        bad(
            OP,
            format!("draft collapses the profile at curve {element}"),
        )
    };
    let mut segs = Vec::with_capacity(n);
    for (i, s) in ring.segs.iter().enumerate() {
        let seg = match &s.curve {
            Curve2::Circle(c) => {
                let radius = c.radius() - s.turn() * d;
                if radius <= tol.linear {
                    return Err(collapse(s.element));
                }
                let circle = geom(
                    OP,
                    Circle2::new(c.center(), c.x_dir(), radius, c.clockwise()),
                )?;
                Seg {
                    curve: Curve2::Circle(circle),
                    ..s.clone()
                }
            }
            _ => {
                let (a, b) = (points[i], points[(i + 1) % n]);
                if (b - a).dot(s.tangent_at(s.range.lo)) <= tol.linear {
                    return Err(collapse(s.element));
                }
                let (curve, range) = line2(OP, a, b)?;
                Seg {
                    curve,
                    range,
                    element: s.element,
                }
            }
        };
        segs.push(seg);
    }
    Ok(Ring { segs, points })
}
