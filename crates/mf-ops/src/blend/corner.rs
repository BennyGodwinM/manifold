//! The patch closing a corner of three blends.

use mf_geom::{Plane, Sphere, Surface};
use mf_math::{DVec3, Frame};

use super::Cx;
use super::section::Cut;
use super::strip::Strip;

use crate::limits::MEET;

use crate::reason::{Cause, Reason};

/// A sphere for fillets, the plane through the three points for chamfers.
/// `p` are the corners of the patch, `centres` the arc centres of the three
/// sections and `vertex` the corner being replaced.
pub(crate) fn surface(
    cx: &Cx,
    strip: &Strip,
    p: [DVec3; 3],
    centres: [DVec3; 3],
    vertex: DVec3,
) -> Result<(Surface, bool), Reason> {
    match strip.section.cut {
        Cut::Arc { radius, .. } => {
            let c = centres[0];
            let spread = centres.iter().any(|o| o.distance(c) > MEET * cx.tol.linear);
            let off = p
                .iter()
                .any(|q| (q.distance(c) - radius).abs() > MEET * cx.tol.linear);
            if spread || off {
                return Err(Reason::NoCornerSphere);
            }
            // With the pole at one corner, two sides of the patch are meridians.
            let z = (p[2] - c).normalize_or_zero();
            let x = (p[0] - c).reject_from_normalized(z).normalize_or_zero();
            let frame = Frame::from_origin_zx(c, z, x, cx.tol).map_err(|_| Reason::BadFrame)?;
            let sphere = Sphere::new(frame, radius).map_err(|e| Reason::Geometry {
                cause: Cause::geom(&e),
            })?;
            Ok((Surface::Sphere(sphere), !strip.convex))
        }
        Cut::Segment { .. } => {
            let mut z = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
            if ((vertex - p[0]).dot(z) > 0.0) != strip.convex {
                z = -z;
            }
            let x = (p[1] - p[0]).normalize_or_zero();
            let frame = Frame::from_origin_zx(p[0], z, x, cx.tol).map_err(|_| Reason::BadFrame)?;
            Ok((Surface::Plane(Plane::new(frame)), false))
        }
    }
}
