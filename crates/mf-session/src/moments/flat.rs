//! The integrals of a plane face bounded by straight and circular pcurves. On
//! a plane the integrands are polynomials of degree three at most in the
//! parameters, so two points across and a few along each arc are exact to
//! rounding, at a small part of the cost of the general quadrature. A plate
//! with hundreds of holes is where that matters.

use mf_geom::{Curve2, ParamCurve, ParamSurface, Surface, SurfaceDerivs};
use mf_math::DVec2;
use mf_math::quad::gauss_legendre_rule;
use mf_topo::{Body, FaceId};

/// Points of the rule across the face: exact to degree three.
const ACROSS: usize = 2;
/// Points of the rule along a piece of a pcurve.
const ALONG: usize = 12;
/// Widest arc taken in one piece, in radians.
const PIECE: f64 = std::f64::consts::FRAC_PI_2;

fn rule(order: usize) -> Option<Vec<(f64, f64)>> {
    let (x, w) = gauss_legendre_rule(order).ok()?;
    Some(x.iter().copied().zip(w.iter().copied()).collect())
}

/// As [`mf_topo::integrate::integrate_face`] for such a face; `None` for any
/// other.
pub(super) fn integrate<const N: usize>(
    body: &Body,
    face: FaceId,
    f: &dyn Fn(&SurfaceDerivs) -> [f64; N],
) -> Option<[f64; N]> {
    let data = body.face(face)?;
    let Surface::Plane(_) = data.surface else {
        return None;
    };
    let (across, along) = (rule(ACROSS)?, rule(ALONG)?);
    let mut total = [0.0; N];
    let mut from = None;
    for &l in &data.loops {
        for (c, shift) in body.loop_uv(l).0 {
            let co = body.coedge(c)?;
            let range = co.pcurve_range;
            let pieces = match co.pcurve {
                Curve2::Line(_) => 1,
                // Bounded, whatever range a file claims.
                Curve2::Circle(_) => (range.length() / PIECE).ceil().clamp(1.0, 64.0) as usize,
                _ => return None,
            };
            let step = range.length() / pieces as f64;
            for piece in 0..pieces {
                let mid = range.lo + step * (piece as f64 + 0.5);
                for &(x, weight) in &along {
                    let d = co.pcurve.derivs(mid + 0.5 * step * x);
                    let p: DVec2 = d[0] + shift;
                    let u0 = *from.get_or_insert(p.x);
                    let (centre, half) = (0.5 * (u0 + p.x), 0.5 * (p.x - u0));
                    let scale = weight * 0.5 * step * d[1].y * half;
                    for &(t, w) in &across {
                        let value = f(&data.surface.derivs(centre + half * t, p.y));
                        for i in 0..N {
                            total[i] += scale * w * value[i];
                        }
                    }
                }
            }
        }
    }
    // Loops of a reversed face run clockwise in parameter space.
    let sense = if data.reversed { -1.0 } else { 1.0 };
    total
        .iter()
        .all(|x| x.is_finite())
        .then(|| total.map(|x| x * sense))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use mf_math::{Frame, Tol};

    #[test]
    fn agrees_with_the_general_quadrature() {
        let tol = Tol::default();
        let plate = mf_ops::primitives::block(Frame::world(), 20.0, 10.0, 2.0, &tol).unwrap();
        let hole = mf_ops::primitives::cylinder(Frame::world(), 3.0, 2.0, &tol).unwrap();
        let body = mf_ops::subtract(&plate, &hole, &tol, &Default::default()).unwrap();
        let f = |d: &SurfaceDerivs| {
            let (p, n) = (d.p, d.du.cross(d.dv));
            [
                n.z,
                p.x * n.z,
                p.y * p.y * n.z,
                p.x * p.x * p.y * n.z,
                n.length(),
            ]
        };
        let mut planes = 0;
        for face in body.face_ids() {
            let Some(flat) = integrate(&body, face, &f) else {
                continue;
            };
            planes += 1;
            let full =
                mf_topo::integrate::integrate_face(&body, face, 1e-12, [1e3; 5], &f).unwrap();
            for (a, b) in flat.iter().zip(full) {
                assert!((a - b).abs() < 1e-7 * (1.0 + b.abs()), "{a} {b}");
            }
        }
        assert!(planes >= 6);
    }
}
