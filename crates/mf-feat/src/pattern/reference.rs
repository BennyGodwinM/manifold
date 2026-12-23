//! The directions, axes and planes that place the copies.

use mf_doc::{Inputs, SubRef, Value};
use mf_geom::{Curve3, ParamCurve, Surface};
use mf_math::{DVec3, Tol};
use mf_topo::{Body, SubShapeId};

use crate::refs;
use crate::registry::FeatureOutput;

/// What a reference parameter stands for.
pub(super) enum Target {
    /// A plane or planar face, or an explicit vector: a direction only.
    Direction(DVec3),
    /// A straight edge or the axis of a surface of revolution: a line.
    Line(DVec3, DVec3),
}

/// A plane node or planar face: a point on it and its normal.
pub(super) struct Plane {
    pub(super) point: DVec3,
    pub(super) normal: DVec3,
}

fn unit(v: DVec3, tol: &Tol) -> Result<DVec3, String> {
    if v.length() > tol.linear {
        Ok(v.normalize())
    } else {
        Err("the direction has no length".to_owned())
    }
}

fn solid<'a>(inputs: &'a Inputs, r: &SubRef) -> Result<&'a Body, String> {
    match inputs.get_as::<FeatureOutput>(r.node) {
        Some(FeatureOutput::Solid(body)) => Ok(body),
        _ => Err(format!("the referenced feature {} has no solid", r.node)),
    }
}

/// The outward normal of a planar face and a point of its plane.
fn planar(body: &Body, id: mf_topo::FaceId) -> Option<Plane> {
    let face = body.face(id)?;
    let Surface::Plane(plane) = &face.surface else {
        return None;
    };
    let frame = plane.frame();
    Some(Plane {
        point: frame.origin,
        normal: if face.reversed { -frame.z } else { frame.z },
    })
}

/// A direction or line out of a `Direction` parameter.
pub(super) fn target(
    value: &Value,
    inputs: &Inputs,
    margin: f64,
    tol: &Tol,
) -> Result<Target, String> {
    match value {
        Value::Vector(v) => unit(DVec3::from_array(*v), tol).map(Target::Direction),
        Value::Ref(id) => match inputs.get_as::<FeatureOutput>(*id) {
            Some(FeatureOutput::Frame(f)) => Ok(Target::Direction(f.z)),
            _ => Err(format!("{id} is not a plane or axis system")),
        },
        Value::SubShape(r) => {
            let body = solid(inputs, r)?;
            match refs::resolve(body, r, margin, tol)?.id {
                SubShapeId::Face(id) => {
                    if let Some(plane) = planar(body, id) {
                        return Ok(Target::Direction(plane.normal));
                    }
                    let frame = match body.face(id).map(|f| &f.surface) {
                        Some(Surface::Cylinder(s)) => s.frame(),
                        Some(Surface::Cone(s)) => s.frame(),
                        Some(Surface::Torus(s)) => s.frame(),
                        _ => return Err("the face has neither a normal nor an axis".to_owned()),
                    };
                    Ok(Target::Line(frame.origin, frame.z))
                }
                SubShapeId::Edge(id) => {
                    let Some(curve @ Curve3::Line(_)) = body.edge(id).map(|e| &e.curve) else {
                        return Err("the edge is not straight".to_owned());
                    };
                    let (a, b) = (curve.eval(0.0), curve.eval(1.0));
                    Ok(Target::Line(a, unit(b - a, tol)?))
                }
                SubShapeId::Vertex(_) => Err("a vertex gives no direction".to_owned()),
            }
        }
        _ => Err("give a plane, a face, a straight edge or a vector".to_owned()),
    }
}

/// A plane out of a `Support` parameter.
pub(super) fn plane(
    value: &Value,
    inputs: &Inputs,
    margin: f64,
    tol: &Tol,
) -> Result<Plane, String> {
    let wrong = "a plane or a planar face is required";
    match value {
        Value::Ref(id) => match inputs.get_as::<FeatureOutput>(*id) {
            Some(FeatureOutput::Frame(f)) => Ok(Plane {
                point: f.origin,
                normal: f.z,
            }),
            _ => Err(wrong.to_owned()),
        },
        Value::SubShape(r) => {
            let body = solid(inputs, r)?;
            let SubShapeId::Face(id) = refs::resolve(body, r, margin, tol)?.id else {
                return Err(wrong.to_owned());
            };
            planar(body, id).ok_or_else(|| wrong.to_owned())
        }
        _ => Err(wrong.to_owned()),
    }
}
