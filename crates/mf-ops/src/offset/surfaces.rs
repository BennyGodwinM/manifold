//! The new surfaces of offset and drafted faces.

use mf_geom::{Cone, Cylinder, ParamCurve, ParamSurface, Plane, Sphere, Surface, Torus};
use mf_math::{DVec3, Frame};
use mf_topo::{Body, Face, FaceId};

use super::Cx;
use super::solve::{signed, tangent_edge};
use crate::error::OpsError;

/// `+1` if the face normal is the surface normal.
fn sense(face: &Face) -> f64 {
    if face.reversed { -1.0 } else { 1.0 }
}

fn radius(cx: &Cx, id: FaceId, r: f64) -> Result<f64, OpsError> {
    if r > cx.tol.linear {
        Ok(r)
    } else {
        Err(cx.invalid(format!(
            "the offset is larger than the radius of face {id}: the radius would be {r}"
        )))
    }
}

fn offset_one(cx: &Cx, id: FaceId, face: &Face, d: f64) -> Result<Surface, OpsError> {
    let by = sense(face) * d;
    let g = |e| cx.geometry(e);
    Ok(match &face.surface {
        Surface::Plane(p) => {
            let mut f = p.frame();
            f.origin += f.z * by;
            Surface::Plane(Plane::new(f))
        }
        Surface::Cylinder(c) => Surface::Cylinder(
            Cylinder::new(c.frame(), radius(cx, id, c.radius() + by)?).map_err(g)?,
        ),
        Surface::Sphere(s) => {
            Surface::Sphere(Sphere::new(s.frame(), radius(cx, id, s.radius() + by)?).map_err(g)?)
        }
        Surface::Torus(t) => {
            let minor = radius(cx, id, t.minor() + by)?;
            if minor >= t.major() - cx.tol.linear {
                return Err(cx.unsupported(format!(
                    "face {id}: the offset torus would cross its own axis"
                )));
            }
            Surface::Torus(Torus::new(t.frame(), t.major(), minor).map_err(g)?)
        }
        Surface::Cone(c) => {
            // The offset cone has the same axis and angle; its radius at any
            // height grows by d / cos(angle).
            let mut f = c.frame();
            let mut r = c.radius() + by / c.half_angle().cos();
            if r < 0.0 {
                // Move the origin to where the radius is zero.
                f.origin += f.z * (-r / c.half_angle().tan());
                r = 0.0;
            }
            Surface::Cone(Cone::new(f, r, c.half_angle()).map_err(g)?)
        }
        Surface::Nurbs(_) => {
            return Err(cx.unsupported(format!("face {id} is a freeform surface")));
        }
    })
}

/// The surfaces of all faces with each offset by its distance (0 keeps it).
pub(super) fn offset(cx: &Cx, body: &Body, distance: &[f64]) -> Result<Vec<Surface>, OpsError> {
    body.face_ids()
        .zip(distance)
        .map(|(id, &d)| {
            let face = body.face(id).ok_or_else(|| cx.invalid("missing face"))?;
            if d == 0.0 {
                Ok(face.surface.clone())
            } else {
                offset_one(cx, id, face, d)
            }
        })
        .collect()
}

/// The plane through the neutral line of `p` whose outward normal makes
/// `angle` with the pulling direction.
fn draft_plane(
    cx: &Cx,
    id: FaceId,
    (p, outward): (&Plane, f64),
    pull: DVec3,
    neutral: &Plane,
    angle: f64,
) -> Result<Plane, OpsError> {
    let f = p.frame();
    let m = neutral.frame().z;
    let n = f.z * outward;
    let along = n.cross(m);
    if along.length() <= cx.angle() {
        return Err(cx.invalid(format!(
            "face {id} is parallel to the neutral plane, so it has no neutral line"
        )));
    }
    let l = along.normalize();
    // A point of both planes: from the face origin, within the face, to the
    // neutral plane.
    let across = l.cross(n);
    let rise = across.dot(m);
    let point = f.origin + across * ((neutral.frame().origin - f.origin).dot(m) / rise);
    // Normals square to the neutral line are n cos t + e sin t.
    let e = l.cross(n);
    let (a, b) = (n.dot(pull), e.dot(pull));
    let reach = a.hypot(b);
    let want = angle.sin();
    if reach <= cx.angle() || want.abs() > reach {
        return Err(cx.invalid(format!(
            "face {id} cannot make that angle with the pulling direction about its neutral line"
        )));
    }
    let (mid, half) = (b.atan2(a), (want / reach).clamp(-1.0, 1.0).acos());
    let wrap = |t: f64| {
        (t + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
    };
    let (s, t) = (wrap(mid + half), wrap(mid - half));
    let turn = if s.abs() <= t.abs() { s } else { t };
    let normal = n * turn.cos() + e * turn.sin();
    let frame = Frame::from_origin_zx(point, normal * outward, l, cx.tol)
        .map_err(|e| cx.invalid(e.to_string()))?;
    Ok(Plane::new(frame))
}

fn draft_cylinder(
    cx: &Cx,
    id: FaceId,
    (c, outward): (&Cylinder, f64),
    pull: DVec3,
    neutral: &Plane,
    angle: f64,
) -> Result<Surface, OpsError> {
    let f = c.frame();
    if f.z.cross(pull).length() > cx.angle() {
        return Err(cx.unsupported(format!(
            "face {id}: only cylinders along the pulling direction can be drafted"
        )));
    }
    let m = neutral.frame().z;
    if m.cross(pull).length() > cx.angle() {
        return Err(cx.unsupported(format!(
            "face {id}: drafting a cylinder needs a neutral plane square to the pulling direction"
        )));
    }
    if angle.abs() <= cx.tol.angular {
        return Ok(Surface::Cylinder(*c));
    }
    let mut frame = f;
    frame.origin += f.z * ((neutral.frame().origin - f.origin).dot(m) / f.z.dot(m));
    // Radius changes by -outward * tan(angle) per unit height along the pull.
    let half = -outward * f.z.dot(pull).signum() * angle;
    Cone::new(frame, c.radius(), half)
        .map(Surface::Cone)
        .map_err(|e| cx.geometry(e))
}

/// The surfaces of all faces with the chosen ones drafted.
pub(super) fn draft(
    cx: &Cx,
    body: &Body,
    chosen: &[bool],
    pull: DVec3,
    neutral: &Plane,
    angle: f64,
) -> Result<Vec<Surface>, OpsError> {
    // Tangent neighbours must be drafted together, and then both stand along
    // the pulling direction.
    for e in body.edge_ids() {
        let Some([a, b]) = tangent_edge(cx, body, e) else {
            continue;
        };
        let (da, db) = (chosen[a.0 as usize], chosen[b.0 as usize]);
        if da != db {
            let (inside, outside) = if da { (a, b) } else { (b, a) };
            return Err(cx.unsupported(format!(
                "face {inside} is tangent to face {outside}, which is not drafted"
            )));
        }
        if da {
            let edge = body.edge(e).ok_or_else(|| cx.invalid("missing edge"))?;
            let p = edge.curve.eval(edge.range.mid());
            for f in [a, b] {
                let face = body.face(f).ok_or_else(|| cx.invalid("missing face"))?;
                if signed(&face.surface, p, cx.tol).1.dot(pull).abs() > cx.angle() {
                    return Err(cx.unsupported(format!(
                        "tangent faces {a} and {b} can only be drafted if they stand along the \
                         pulling direction"
                    )));
                }
            }
        }
    }
    body.face_ids()
        .map(|id| {
            let face = body.face(id).ok_or_else(|| cx.invalid("missing face"))?;
            if !chosen[id.0 as usize] {
                return Ok(face.surface.clone());
            }
            let out = sense(face);
            match &face.surface {
                Surface::Plane(p) => {
                    draft_plane(cx, id, (p, out), pull, neutral, angle).map(Surface::Plane)
                }
                Surface::Cylinder(c) => draft_cylinder(cx, id, (c, out), pull, neutral, angle),
                s => {
                    let p = s.eval(0.0, 0.0);
                    Err(cx.unsupported(format!(
                        "face {id} (near {p}) is neither planar nor cylindrical"
                    )))
                }
            }
        })
        .collect()
}
