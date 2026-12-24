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

use mf_diag::msg;
use mf_diag::msg::{Arg, Msg};
use mf_doc::{Inputs, SubRef, Value};
use mf_math::{Frame, Tol};
use mf_ops::{
    NeutralPlane, OffsetOptions, ShellDirection, draft_faces, offset_faces, shell as hollow,
};
use mf_topo::{Body, FaceId, SubShapeId};

use crate::kernel;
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

/// Largest draft angle either way, in degrees: as for a pad, short of the right
/// angle at which a face would fold into the neutral plane.
const MAX_DRAFT_DEGREES: f64 = 89.0;

/// The faces of the references of a list, on the solid before the feature.
fn resolve_all(
    resolver: &mut Resolver<'_>,
    list: &[SubRef],
    place: &'static str,
) -> Result<Vec<FaceId>, Msg> {
    let count = list.len();
    list.iter()
        .enumerate()
        .map(|(i, r)| match resolver.find(r)?.id {
            SubShapeId::Face(face) => Ok(face),
            _ => Err(msg!(
                place,
                index = i + 1,
                count = count,
                cause = msg!("feat.dress.not_face")
            )),
        })
        .collect()
}

/// The faces of a face list parameter; none if it is left unset.
fn listed(p: &Params<'_>, name: &str, resolver: &mut Resolver<'_>) -> Result<Vec<FaceId>, Msg> {
    match p.value(name)? {
        Value::SubShapes(list) => resolve_all(resolver, list.items(), "feat.at_face"),
        _ => Ok(Vec::new()),
    }
}

/// The faces of `other_thickness` with their values.
fn others(p: &Params<'_>, resolver: &mut Resolver<'_>) -> Result<Vec<(FaceId, f64)>, Msg> {
    let Value::ValuedSubShapes { list, values } = p.value("other_thickness")? else {
        return Ok(Vec::new());
    };
    let ids = resolve_all(resolver, list.items(), "feat.at_other_face")?;
    let mut seen = std::collections::BTreeSet::new();
    if let Some(id) = ids.iter().find(|&&id| !seen.insert(id)) {
        return Err(msg!("feat.thickness.two", id = id.to_string()));
    }
    Ok(ids.into_iter().zip(values.iter().copied()).collect())
}

/// The changed solid, or `failed` with the kernel's reason as its cause.
fn result(body: Result<Body, mf_ops::OpsError>, failed: Msg) -> Result<FeatureOutput, Msg> {
    body.map(|b| FeatureOutput::Solid(Arc::new(b)))
        .map_err(|e| failed.arg("cause", kernel::ops(&e)))
}

fn shell(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, Msg> {
    let previous =
        solid_of(inputs, inputs.previous())?.ok_or_else(|| msg!("feat.shell.nothing"))?;
    let mut resolver = Resolver::new(&previous, p.margin, tol);
    let open = listed(p, "faces_to_remove", &mut resolver)?;
    let mut overrides = others(p, &mut resolver)?;
    if overrides.iter().any(|&(_, t)| t <= tol.linear) {
        return Err(msg!("feat.shell.other_positive"));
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
        (false, false) => return Err(msg!("feat.shell.needs_thickness")),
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
                body = Some(grown.map_err(|e| msg!("feat.at_outside", cause = kernel::ops(&e)))?);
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
    let failed = msg!("feat.shell.failed", thickness = Arg::Length(thickness));
    result(hollow(body, &open, thickness, tol, &options), failed)
}

fn thickness(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, Msg> {
    let previous =
        solid_of(inputs, inputs.previous())?.ok_or_else(|| msg!("feat.thickness.nothing"))?;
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
    let failed = msg!("feat.thickness.failed");
    result(offset_faces(&previous, &moves, tol, &options), failed)
}

/// The plane of a plane node or a planar face, its normal the face's outward
/// one.
/// The messages about one plane of a draft.
#[derive(Clone, Copy)]
struct PlaneKeys {
    wrong: &'static str,
    no_solid: &'static str,
    at: &'static str,
}

const NEUTRAL: PlaneKeys = PlaneKeys {
    wrong: "feat.draft.neutral",
    no_solid: "feat.draft.neutral_no_solid",
    at: "feat.at_neutral",
};

const PULL: PlaneKeys = PlaneKeys {
    wrong: "feat.draft.pull",
    no_solid: "feat.draft.pull_no_solid",
    at: "feat.at_pull",
};

fn plane_of(
    p: &Params<'_>,
    value: &Value,
    inputs: &Inputs,
    tol: &Tol,
    keys: PlaneKeys,
) -> Result<Frame, Msg> {
    let wrong = || Msg::new(keys.wrong);
    match value {
        Value::Ref(id) => match inputs.get_as::<FeatureOutput>(*id) {
            Some(FeatureOutput::Frame(frame)) => Ok(*frame),
            _ => Err(wrong()),
        },
        Value::SubShape(r) => {
            let Some(FeatureOutput::Solid(body)) = inputs.get_as::<FeatureOutput>(r.node) else {
                return Err(msg!(keys.no_solid, id = r.node.to_string()));
            };
            let found =
                refs::resolve(body, r, p.margin, tol).map_err(|e| msg!(keys.at, cause = e))?;
            let SubShapeId::Face(face) = found.id else {
                return Err(wrong());
            };
            refs::face_frame(body, face, tol).map_err(|_| wrong())
        }
        _ => Err(wrong()),
    }
}

fn draft(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, Msg> {
    let previous =
        solid_of(inputs, inputs.previous())?.ok_or_else(|| msg!("feat.draft.nothing"))?;
    let mut resolver = Resolver::new(&previous, p.margin, tol);
    let chosen = listed(p, "faces", &mut resolver)?;
    let neutral = plane_of(p, p.value("neutral")?, inputs, tol, NEUTRAL)?;
    let pull = match p.value("pull")? {
        Value::Bool(_) => neutral.z,
        Value::Vector(v) => mf_math::DVec3::from_array(*v),
        other => plane_of(p, other, inputs, tol, PULL)?.z,
    };
    let pull = if p.flag("reverse")? { -pull } else { pull };
    let options = OffsetOptions {
        feature: p.node.id.0,
        ..OffsetOptions::default()
    };
    let angle = p.number("angle")?;
    let failed = msg!("feat.draft.failed", angle = Arg::Angle(angle));
    let neutral = NeutralPlane::new(neutral);
    result(
        draft_faces(&previous, &chosen, pull, neutral, angle, tol, &options),
        failed,
    )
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
