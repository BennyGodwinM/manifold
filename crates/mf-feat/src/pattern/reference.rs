//! The directions, axes and planes that place the copies.

use mf_diag::{msg, msg::Msg};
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

fn unit(v: DVec3, tol: &Tol) -> Result<DVec3, Msg> {
    if v.length() > tol.linear {
        Ok(v.normalize())
    } else {
        Err(msg!("feat.direction.no_length"))
    }
}

fn solid<'a>(inputs: &'a Inputs, r: &SubRef) -> Result<&'a Body, Msg> {
    match inputs.get_as::<FeatureOutput>(r.node) {
        Some(FeatureOutput::Solid(body)) => Ok(body),
        _ => Err(msg!("feat.direction.no_solid", id = r.node.to_string())),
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
) -> Result<Target, Msg> {
    match value {
        Value::Vector(v) => unit(DVec3::from_array(*v), tol).map(Target::Direction),
        Value::Ref(id) => match inputs.get_as::<FeatureOutput>(*id) {
            Some(FeatureOutput::Frame(f)) => Ok(Target::Direction(f.z)),
            _ => Err(msg!("feat.direction.not_plane", id = id.to_string())),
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
                        _ => return Err(msg!("feat.direction.neither")),
                    };
                    Ok(Target::Line(frame.origin, frame.z))
                }
                SubShapeId::Edge(id) => {
                    let Some(curve @ Curve3::Line(_)) = body.edge(id).map(|e| &e.curve) else {
                        return Err(msg!("feat.direction.edge_curved"));
                    };
                    let (a, b) = (curve.eval(0.0), curve.eval(1.0));
                    Ok(Target::Line(a, unit(b - a, tol)?))
                }
                SubShapeId::Vertex(_) => Err(msg!("feat.direction.vertex")),
            }
        }
        _ => Err(msg!("feat.direction.missing")),
    }
}

/// A plane out of a `Support` parameter.
pub(super) fn plane(value: &Value, inputs: &Inputs, margin: f64, tol: &Tol) -> Result<Plane, Msg> {
    let wrong = || msg!("feat.required.support_plane");
    match value {
        Value::Ref(id) => match inputs.get_as::<FeatureOutput>(*id) {
            Some(FeatureOutput::Frame(f)) => Ok(Plane {
                point: f.origin,
                normal: f.z,
            }),
            _ => Err(wrong()),
        },
        Value::SubShape(r) => {
            let body = solid(inputs, r)?;
            let SubShapeId::Face(id) = refs::resolve(body, r, margin, tol)?.id else {
                return Err(wrong());
            };
            planar(body, id).ok_or_else(wrong)
        }
        _ => Err(wrong()),
    }
}
