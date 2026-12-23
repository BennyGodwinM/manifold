//! Dress-up features that move faces: Shell, Thickness and Draft Angle (as
//! CATIA's). Like the blends of [`crate::dress`] they take the solid before
//! them and return a changed one.
//!
//! # Names
//!
//! Faces that are moved or tilted keep their names. The walls a shell makes are
//! named after the shell (role "shell", element of the face they are offset
//! from), so later features can refer to them.
//!
//! # Shell thicknesses
//!
//! `thickness` grows the wall inwards from the faces of the solid,
//! `outside_thickness` outwards. With both, the closed faces are first moved
//! out by the outside thickness and the result is shelled inwards by the sum.
//! A face listed in `other_thickness` takes that value in place of
//! `thickness`, or of `outside_thickness` when `thickness` is zero.

use std::sync::Arc;

use mf_doc::{Inputs, SubRef, Value};
use mf_math::{Frame, Tol};
use mf_ops::{
    NeutralPlane, OffsetOptions, ShellDirection, draft_faces, offset_faces, shell as hollow,
};
use mf_topo::{Body, FaceId, SubShapeId};

use crate::kinds::{Kind, Params, solid_of};
use crate::refs::{self, Resolver};
use crate::registry::FeatureOutput;
use crate::schema::{
    ParamSpec, Produces, angle, direction, faces, flag, length, offset, optional, other_thickness,
    support,
};

/// Hollows the solid.
pub const SHELL: &str = "part.shell";
/// Adds or removes material on faces.
pub const THICKNESS: &str = "part.thickness";
/// Tilts faces about a neutral plane.
pub const DRAFT: &str = "part.draft";

/// Largest draft angle either way, in degrees.
const MAX_DRAFT_DEGREES: f64 = 89.0;

/// The faces of the references of a list, on the solid before the feature.
fn resolve_all(
    resolver: &mut Resolver<'_>,
    list: &[SubRef],
    what: &str,
) -> Result<Vec<FaceId>, String> {
    let count = list.len();
    list.iter()
        .enumerate()
        .map(|(i, r)| {
            let at = |e: String| format!("{what} {} of {count}: {e}", i + 1);
            match resolver.find(r)?.id {
                SubShapeId::Face(face) => Ok(face),
                _ => Err(at("not a face".into())),
            }
        })
        .collect()
}

/// The faces of a face list parameter; none if it is left unset.
fn listed(p: &Params<'_>, name: &str, resolver: &mut Resolver<'_>) -> Result<Vec<FaceId>, String> {
    match p.value(name)? {
        Value::SubShapes(list) => resolve_all(resolver, list.items(), "face"),
        _ => Ok(Vec::new()),
    }
}

/// The faces of `other_thickness` with their values.
fn others(p: &Params<'_>, resolver: &mut Resolver<'_>) -> Result<Vec<(FaceId, f64)>, String> {
    let Value::ValuedSubShapes { list, values } = p.value("other_thickness")? else {
        return Ok(Vec::new());
    };
    let ids = resolve_all(resolver, list.items(), "other thickness face")?;
    let mut seen = std::collections::BTreeSet::new();
    if let Some(id) = ids.iter().find(|&&id| !seen.insert(id)) {
        return Err(format!("face {id} has two other thicknesses"));
    }
    Ok(ids.into_iter().zip(values.iter().copied()).collect())
}

fn result(body: Result<Body, mf_ops::OpsError>) -> Result<FeatureOutput, String> {
    body.map(|b| FeatureOutput::Solid(Arc::new(b)))
        .map_err(|e| e.to_string())
}

fn shell(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    let previous = solid_of(inputs, inputs.previous())?.ok_or("there is no solid to shell")?;
    let mut resolver = Resolver::new(&previous, p.margin, tol);
    let open = listed(p, "faces_to_remove", &mut resolver)?;
    let mut overrides = others(p, &mut resolver)?;
    if overrides.iter().any(|&(_, t)| t <= tol.linear) {
        return Err("an other thickness of a shell must be positive".into());
    }
    let inside = p.number("thickness")?;
    let outside = p.number("outside_thickness")?;
    let (has_inside, has_outside) = (inside > tol.linear, outside > tol.linear);
    let mut options = OffsetOptions {
        feature: p.node.id.0,
        ..OffsetOptions::default()
    };
    let mut body = None;
    let thickness = match (has_inside, has_outside) {
        (false, false) => return Err("the shell needs a thickness".into()),
        (true, false) => inside,
        (false, true) => {
            options.direction = ShellDirection::Outward;
            outside
        }
        (true, true) => {
            let grow: Vec<(FaceId, f64)> = previous
                .face_ids()
                .filter(|id| !open.contains(id))
                .map(|id| (id, outside))
                .collect();
            if !grow.is_empty() {
                let grown = offset_faces(&previous, &grow, tol, &options);
                body = Some(grown.map_err(|e| format!("outside thickness: {e}"))?);
            }
            for o in &mut overrides {
                o.1 += outside;
            }
            inside + outside
        }
    };
    options.overrides = overrides;
    // Growing keeps the faces and their ids.
    let body = body.as_ref().unwrap_or(&previous);
    result(hollow(body, &open, thickness, tol, &options))
}

fn thickness(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    let previous = solid_of(inputs, inputs.previous())?.ok_or("there is no solid to thicken")?;
    let mut resolver = Resolver::new(&previous, p.margin, tol);
    let chosen = listed(p, "faces", &mut resolver)?;
    let common = p.number("thickness")?;
    let mut moves: Vec<(FaceId, f64)> = chosen.into_iter().map(|id| (id, common)).collect();
    for (id, value) in others(p, &mut resolver)? {
        match moves.iter_mut().find(|m| m.0 == id) {
            Some(m) => m.1 = value,
            None => moves.push((id, value)),
        }
    }
    let options = OffsetOptions {
        feature: p.node.id.0,
        ..OffsetOptions::default()
    };
    result(offset_faces(&previous, &moves, tol, &options))
}

/// The plane of a plane node or a planar face, its normal the face's outward
/// one.
fn plane_of(
    p: &Params<'_>,
    value: &Value,
    inputs: &Inputs,
    tol: &Tol,
    what: &str,
) -> Result<Frame, String> {
    let wrong = || format!("the {what} must be a plane or a planar face");
    match value {
        Value::Ref(id) => match inputs.get_as::<FeatureOutput>(*id) {
            Some(FeatureOutput::Frame(frame)) => Ok(*frame),
            _ => Err(wrong()),
        },
        Value::SubShape(r) => {
            let Some(FeatureOutput::Solid(body)) = inputs.get_as::<FeatureOutput>(r.node) else {
                return Err(format!("the {what}: feature {} has no solid", r.node));
            };
            let found =
                refs::resolve(body, r, p.margin, tol).map_err(|e| format!("{what}: {e}"))?;
            let SubShapeId::Face(face) = found.id else {
                return Err(wrong());
            };
            refs::face_frame(body, face, tol).map_err(|_| wrong())
        }
        _ => Err(wrong()),
    }
}

fn draft(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    let previous = solid_of(inputs, inputs.previous())?.ok_or("there is no solid to draft")?;
    let mut resolver = Resolver::new(&previous, p.margin, tol);
    let chosen = listed(p, "faces", &mut resolver)?;
    let neutral = plane_of(p, p.value("neutral")?, inputs, tol, "neutral element")?;
    let pull = match p.value("pull")? {
        Value::Bool(_) => neutral.z,
        Value::Vector(v) => mf_math::DVec3::from_array(*v),
        other => plane_of(p, other, inputs, tol, "pulling direction")?.z,
    };
    let pull = if p.flag("reverse")? { -pull } else { pull };
    let options = OffsetOptions {
        feature: p.node.id.0,
        ..OffsetOptions::default()
    };
    result(draft_faces(
        &previous,
        &chosen,
        pull,
        NeutralPlane::new(neutral),
        p.number("angle")?,
        tol,
        &options,
    ))
}

fn shell_params() -> Vec<ParamSpec> {
    vec![
        optional(faces(SHELL, "faces_to_remove")),
        length(SHELL, "thickness", 1.0),
        length(SHELL, "outside_thickness", 0.0),
        other_thickness(SHELL, "other_thickness"),
    ]
}

fn thickness_params() -> Vec<ParamSpec> {
    let default = ParamSpec {
        default: Value::Length(1.0),
        ..offset(THICKNESS, "thickness")
    };
    vec![
        faces(THICKNESS, "faces"),
        default,
        other_thickness(THICKNESS, "other_thickness"),
    ]
}

fn draft_params() -> Vec<ParamSpec> {
    let limit = MAX_DRAFT_DEGREES.to_radians();
    vec![
        faces(DRAFT, "faces"),
        angle(DRAFT, "angle", 5_f64.to_radians(), -limit, limit),
        support(DRAFT, "neutral"),
        direction(DRAFT, "pull"),
        flag(DRAFT, "reverse"),
    ]
}

pub(crate) fn kinds() -> Vec<Kind> {
    let kind = |kind, english, icon, params, function| Kind {
        kind,
        english,
        icon,
        category: "dress-up",
        produces: Produces::Solid,
        params,
        function: Some(function),
    };
    vec![
        kind(
            SHELL,
            "Shell",
            "shell",
            shell_params(),
            shell as crate::kinds::Function,
        ),
        kind(
            THICKNESS,
            "Thickness",
            "thickness",
            thickness_params(),
            thickness,
        ),
        kind(DRAFT, "Draft Angle", "draft", draft_params(), draft),
    ]
}
