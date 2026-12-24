//! Extrusion.

use std::f64::consts::FRAC_PI_2;

use mf_geom::{
    Circle3, Cone, Curve2, Curve3, Cylinder, Line3, NurbsCurve3, NurbsSurface, ParamCurve, Surface,
};
use mf_math::{DVec2, DVec3, Frame, Interval, Tol};
use mf_topo::{Body, BodyBuilder, BodyKind, Role, VertexId};

use super::profile::Profile;
use super::seg::{Ring, Seg};
use super::{Placed, check, draft, name, oriented, planar_face};
use crate::error::OpsError;
use crate::primitives::{bad, check_frame, finish, geom, line2, span};

use crate::reason::{Cause, Reason};
use mf_geom::{Mm, Rad};

const OP: &str = "extrude";

/// Where the profile is swept to.
struct Sweep {
    frame: Frame,
    /// Heights of the two caps above the sketch plane.
    heights: [f64; 2],
    /// Displacement in the plane per unit height (zero along the normal).
    shear: DVec3,
    draft: f64,
}

impl Sweep {
    fn world(&self, p: DVec2, h: f64) -> DVec3 {
        self.frame.origin
            + self.frame.x * p.x
            + self.frame.y * p.y
            + (self.frame.z + self.shear) * h
    }

    fn vector(&self, v: DVec2) -> DVec3 {
        self.frame.x * v.x + self.frame.y * v.y
    }
}

/// One profile ring at both ends of the sweep, with its edges.
struct Built {
    rings: [Ring; 2],
    caps: [Vec<Placed>; 2],
    /// Straight edges from the start to the end junction.
    rails: Vec<Placed>,
}

/// Sweeps a profile drawn in the `xy` plane of `frame` into a solid.
///
/// `start < end` are signed distances of the two caps from the sketch plane,
/// measured along its normal (`frame.z`). The sweep follows the normal, or
/// `direction` if given (either sense means the same; it must not lie in the
/// plane). `draft` is a taper angle in radians with the sketch plane as neutral
/// plane: a positive angle removes material going along the normal (and adds it
/// going against it). Draft needs lines and arcs, a sweep along the normal, and
/// tangent junctions wherever an arc is involved.
pub fn extrude(
    profile: &Profile,
    frame: Frame,
    start: f64,
    end: f64,
    direction: Option<DVec3>,
    draft: f64,
    tol: &Tol,
) -> Result<Body, OpsError> {
    let frame = check_frame(OP, &frame, tol)?;
    if !(start.is_finite() && end.is_finite() && end - start > tol.linear) {
        return Err(bad(
            OP,
            Reason::NoDepth {
                start: Mm(start),
                end: Mm(end),
            },
        ));
    }
    if !(draft.is_finite() && draft.abs() < FRAC_PI_2) {
        return Err(bad(OP, Reason::DraftNotBelowRight { angle: Rad(draft) }));
    }
    let mut shear = DVec3::ZERO;
    if let Some(d) = direction {
        let d = d
            .try_normalize()
            .ok_or_else(|| bad(OP, Reason::BadDirection))?;
        let along = d.dot(frame.z);
        if along.abs() <= tol.angular {
            return Err(bad(OP, Reason::DirectionInPlane));
        }
        let s = d / along - frame.z;
        if s.length() > tol.angular {
            shear = s;
        }
    }
    let oblique = shear != DVec3::ZERO;
    let draft = if draft.abs() <= tol.angular {
        0.0
    } else {
        draft
    };
    if draft != 0.0 && oblique {
        return Err(OpsError::Unsupported {
            operation: OP,
            reason: Reason::DraftOblique,
        });
    }
    let sweep = Sweep {
        frame,
        heights: [start, end],
        shear,
        draft,
    };

    let mut rings = check::region(OP, check::rings(OP, profile, tol)?, tol)?;
    if oblique {
        for s in rings.iter_mut().flat_map(|r| &mut r.segs) {
            if !s.is_line() && !matches!(s.curve, Curve2::Nurbs(_)) {
                s.make_nurbs(OP)?;
            }
        }
    }
    let ends = if draft == 0.0 {
        [rings.clone(), rings]
    } else {
        let slope = draft.tan();
        let miters = rings
            .iter()
            .map(|r| draft::miters(r, tol))
            .collect::<Result<Vec<_>, _>>()?;
        let at = |h: f64| -> Result<Vec<Ring>, OpsError> {
            let moved = rings
                .iter()
                .zip(&miters)
                .map(|(r, m)| draft::offset(r, m, h * slope, tol))
                .collect::<Result<Vec<_>, _>>()?;
            check::region(OP, moved, tol).map_err(|e| {
                let cause = Cause::ops(&e);
                bad(OP, Reason::DraftCollapsesProfile { cause })
            })
        };
        [at(start)?, at(end)?]
    };

    let mut b = BodyBuilder::new(BodyKind::Solid);
    let [low, high] = ends;
    let built = low
        .into_iter()
        .zip(high)
        .map(|(l, h)| edges(&mut b, &sweep, [l, h]))
        .collect::<Result<Vec<_>, _>>()?;
    caps(&mut b, &sweep, &built)?;
    for ring in &built {
        sides(&mut b, &sweep, ring)?;
    }
    finish(OP, b, tol)
}

fn line(
    b: &mut BodyBuilder,
    (va, a): (VertexId, DVec3),
    (vz, z): (VertexId, DVec3),
) -> Result<Placed, OpsError> {
    let l = geom(OP, Line3::through(a, z))?;
    Ok(Placed::add(
        b,
        Curve3::Line(l),
        span(0.0, a.distance(z)),
        (va, vz),
    ))
}

/// The curve of `seg` at height `h`.
fn lift(sweep: &Sweep, seg: &Seg, h: f64) -> Result<(Curve3, Interval), OpsError> {
    match &seg.curve {
        Curve2::Circle(c) => {
            let x = sweep.vector(c.x_dir());
            let y = sweep.vector(c.x_dir().perp()) * seg.turn();
            let frame = Frame {
                origin: sweep.world(c.center(), h),
                x,
                y,
                z: x.cross(y),
            };
            let circle = geom(OP, Circle3::new(frame, c.radius()))?;
            Ok((Curve3::Circle(circle), seg.range))
        }
        Curve2::Nurbs(n) => {
            let points = n.points().iter().map(|&p| sweep.world(p, h)).collect();
            let curve = geom(
                OP,
                NurbsCurve3::new(
                    n.degree(),
                    n.knots().to_vec(),
                    points,
                    n.weights().map(<[f64]>::to_vec),
                ),
            )?;
            Ok((Curve3::Nurbs(curve), seg.range))
        }
        _ => Err(bad(OP, Reason::InternalProfileCurve)),
    }
}

fn edges(b: &mut BodyBuilder, sweep: &Sweep, rings: [Ring; 2]) -> Result<Built, OpsError> {
    let n = rings[0].segs.len();
    let points: [Vec<DVec3>; 2] = std::array::from_fn(|k| {
        rings[k]
            .points
            .iter()
            .map(|&p| sweep.world(p, sweep.heights[k]))
            .collect()
    });
    let vertices: [Vec<VertexId>; 2] =
        std::array::from_fn(|k| points[k].iter().map(|&p| b.vertex(p)).collect());
    let mut caps: [Vec<Placed>; 2] = [Vec::with_capacity(n), Vec::with_capacity(n)];
    let mut rails = Vec::with_capacity(n);
    for i in 0..n {
        let j = (i + 1) % n;
        for k in 0..2 {
            let seg = &rings[k].segs[i];
            let edge = if seg.is_line() {
                line(
                    b,
                    (vertices[k][i], points[k][i]),
                    (vertices[k][j], points[k][j]),
                )?
            } else {
                let (curve, range) = lift(sweep, seg, sweep.heights[k])?;
                Placed::add(b, curve, range, (vertices[k][i], vertices[k][j]))
            };
            caps[k].push(edge);
        }
        rails.push(line(
            b,
            (vertices[0][i], points[0][i]),
            (vertices[1][i], points[1][i]),
        )?);
    }
    Ok(Built { rings, caps, rails })
}

fn caps(b: &mut BodyBuilder, sweep: &Sweep, built: &[Built]) -> Result<(), OpsError> {
    let f = sweep.frame;
    for (k, role) in [(0, Role::StartCap), (1, Role::EndCap)] {
        let origin = sweep.world(DVec2::ZERO, sweep.heights[k]);
        // The start cap faces down and runs the profile backwards.
        let down = k == 0;
        let frame = if down {
            Frame {
                origin,
                x: f.x,
                y: -f.y,
                z: -f.z,
            }
        } else {
            Frame { origin, ..f }
        };
        let loops: Vec<Vec<(&Placed, bool)>> = built
            .iter()
            .map(|r| {
                let mut chain: Vec<_> = r.caps[k].iter().map(|e| (e, down)).collect();
                if down {
                    chain.reverse();
                }
                chain
            })
            .collect();
        planar_face(OP, b, frame, name(role, 0), &loops)?;
    }
    Ok(())
}

/// Ruled NURBS surface between the two cap curves: `u` is the curve parameter
/// and `v` the height.
fn ruled(sweep: &Sweep, low: &NurbsCurve3, high: &NurbsCurve3) -> Result<Surface, OpsError> {
    let [h0, h1] = sweep.heights;
    let points = low
        .points()
        .iter()
        .zip(high.points())
        .flat_map(|(&a, &z)| [a, z])
        .collect();
    let weights = low
        .weights()
        .map(|w| w.iter().flat_map(|&w| [w, w]).collect());
    let surface = geom(
        OP,
        NurbsSurface::new(
            (low.degree(), 1),
            low.knots().to_vec(),
            vec![h0, h0, h1, h1],
            points,
            weights,
        ),
    )?;
    Ok(Surface::Nurbs(surface))
}

fn sides(b: &mut BodyBuilder, sweep: &Sweep, ring: &Built) -> Result<(), OpsError> {
    let n = ring.rails.len();
    let [h0, h1] = sweep.heights;
    for i in 0..n {
        let j = (i + 1) % n;
        let (low, high) = (&ring.caps[0][i], &ring.caps[1][i]);
        let (up, down) = (&ring.rails[j], &ring.rails[i]);
        let seg = &ring.rings[0].segs[i];
        let face_name = name(Role::Side, seg.element);
        if seg.is_line() {
            let origin = low.curve.eval(low.range.lo);
            let x = sweep.vector(seg.tangent_at(seg.range.lo));
            // Up the face: towards the start of the far edge, square to `x`.
            let rise = high.curve.eval(high.range.lo) - origin;
            let y = (rise - x * rise.dot(x)).normalize();
            let frame = Frame {
                origin,
                x,
                y,
                z: x.cross(y),
            };
            planar_face(
                OP,
                b,
                frame,
                face_name,
                &[vec![(low, false), (up, false), (high, true), (down, true)]],
            )?;
            continue;
        }
        // Curved sides share their parameters: u along the curve, v = height.
        let (surface, reversed, u) = match (&seg.curve, &low.curve, &high.curve) {
            (Curve2::Circle(c), ..) => {
                let turn = seg.turn();
                let frame = Frame {
                    origin: sweep.world(c.center(), 0.0),
                    x: sweep.vector(c.x_dir()),
                    y: sweep.vector(c.x_dir().perp()),
                    z: sweep.frame.z,
                };
                let surface = if sweep.draft == 0.0 {
                    Surface::Cylinder(geom(OP, Cylinder::new(frame, c.radius()))?)
                } else {
                    // `c` is the arc at the start height.
                    let slope = -turn * sweep.draft.tan();
                    let radius = c.radius() - h0 * slope;
                    Surface::Cone(geom(OP, Cone::new(frame, radius, -turn * sweep.draft))?)
                };
                let u = span(turn * seg.range.lo, turn * seg.range.hi);
                (surface, turn < 0.0, u)
            }
            (_, Curve3::Nurbs(a), Curve3::Nurbs(z)) => (ruled(sweep, a, z)?, false, seg.range),
            _ => return Err(bad(OP, Reason::InternalProfileCurve)),
        };
        let face = b.face(surface, reversed, face_name);
        let at = |u: f64, v: f64| DVec2::new(u, v);
        let loop_ = vec![
            oriented(low.id, false, line2(OP, at(u.lo, h0), at(u.hi, h0))?),
            oriented(up.id, false, line2(OP, at(u.hi, h0), at(u.hi, h1))?),
            // Given in the edge direction.
            oriented(high.id, true, line2(OP, at(u.lo, h1), at(u.hi, h1))?),
            oriented(down.id, true, line2(OP, at(u.lo, h0), at(u.lo, h1))?),
        ];
        b.add_loop(face, loop_);
    }
    Ok(())
}
