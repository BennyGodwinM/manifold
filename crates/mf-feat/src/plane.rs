//! The reference plane: placed explicitly, or offset from a plane or face.

use mf_doc::{Inputs, Value};
use mf_math::{Frame, Tol};
use mf_topo::SubShapeId;

use crate::kinds::Params;
use crate::refs;
use crate::registry::FeatureOutput;

/// The frame of the plane or planar face an offset plane is measured from;
/// `None` for a plane placed explicitly.
fn reference_frame(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<Option<Frame>, String> {
    let wrong = || "the reference must be a plane or a planar face".to_owned();
    match p.value("reference")? {
        Value::Ref(id) => match inputs.get_as::<FeatureOutput>(*id) {
            Some(FeatureOutput::Frame(frame)) => Ok(Some(*frame)),
            _ => Err(wrong()),
        },
        Value::SubShape(r) => {
            let Some(FeatureOutput::Solid(body)) = inputs.get_as::<FeatureOutput>(r.node) else {
                return Err(format!("the reference feature {} has no solid", r.node));
            };
            let SubShapeId::Face(face) = refs::resolve(body, r, p.margin, tol)?.id else {
                return Err(wrong());
            };
            refs::face_frame(body, face, tol).map(Some)
        }
        _ => Ok(None),
    }
}

/// A plane: placed by `origin` and `normal`, or offset from a `reference`
/// along its normal (against it when reversed).
pub(crate) fn plane(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    let (origin, normal, x) = match reference_frame(p, inputs, tol)? {
        Some(base) => {
            let way = if p.flag("reverse")? { -1.0 } else { 1.0 };
            let origin = base.origin + base.z * (way * p.number("offset")?);
            (origin, base.z, base.x)
        }
        None => (p.vec3("origin")?, p.vec3("normal")?, p.vec3("x_direction")?),
    };
    Frame::from_origin_zx(origin, normal, x, tol)
        .map(FeatureOutput::Frame)
        .map_err(|e| e.to_string())
}
