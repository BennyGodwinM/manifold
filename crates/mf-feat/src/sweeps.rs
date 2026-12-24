//! Sketch-based features: Pad and Pocket (extrusion), Shaft and Groove
//! (revolution).

use mf_diag::msg;
use mf_diag::msg::{Arg, Msg};
use mf_doc::{Inputs, NodeId, Value};
use mf_geom::Curve3;
use mf_math::{DVec2, DVec3, Tol};
use mf_ops::sweep::{Profile, ProfileCurve, extrude, revolve};
use mf_sketch::{EntityId, Geometry};
use mf_topo::{Body, SubShapeId};
use std::collections::BTreeSet;
use std::f64::consts::{FRAC_PI_2, TAU};

use crate::combine::CombineMode;
use crate::kernel;
use crate::kinds::{Kind, Params, combined};
use crate::limits;
use crate::refs;
use crate::registry::FeatureOutput;
use crate::schema::{Produces, angle, axis, elements, flag, length, sketch_ref};
use crate::schema::{choice, offset, optional, support};
use crate::sketch::SketchOutput;

/// Extrusion adding material.
pub const PAD: &str = "part.pad";
/// Extrusion removing material.
pub const POCKET: &str = "part.pocket";
/// Revolution adding material.
pub const SHAFT: &str = "part.shaft";
/// Revolution removing material.
pub const GROOVE: &str = "part.groove";

/// Largest draft angle offered (radians): a property of the geometry, since at
/// a right angle the side would lie flat in the sketch plane.
const MAX_DRAFT: f64 = FRAC_PI_2 - 0.01;

fn profile_sketch<'a>(p: &Params<'_>, inputs: &'a Inputs) -> Result<&'a SketchOutput, Msg> {
    let Value::Ref(id) = p.value("profile")? else {
        return Err(msg!(
            "feat.at_param",
            param = "profile",
            cause = msg!("feat.expected.sketch")
        ));
    };
    match inputs.get_as::<FeatureOutput>(*id) {
        Some(FeatureOutput::Sketch(sketch)) => Ok(sketch),
        _ => Err(msg!("feat.sweep.profile_not_sketch", id = id.to_string())),
    }
}

/// The regions the feature sweeps: all of them, or those with one of the
/// chosen curves on their boundary.
fn regions(p: &Params<'_>, sketch: &SketchOutput) -> Result<Vec<Profile>, Msg> {
    let Value::Data(list) = p.value("loops")? else {
        return Err(msg!(
            "feat.at_param",
            param = "loops",
            cause = msg!("feat.expected.entities")
        ));
    };
    let chosen: BTreeSet<u64> = list
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_u64)
        .collect();
    let mut unused = chosen.clone();
    let curve = |e: &mf_sketch::ProfileEdge| ProfileCurve {
        curve: e.curve.clone(),
        range: e.range,
        reversed: e.reversed,
        element: e.source.0,
    };
    let mut out = Vec::new();
    for region in &sketch.profiles.profiles {
        let mut wanted = chosen.is_empty();
        for e in std::iter::once(&region.outer)
            .chain(&region.holes)
            .flat_map(|l| &l.edges)
        {
            wanted |= chosen.contains(&e.source.0);
            unused.remove(&e.source.0);
        }
        if wanted {
            out.push(Profile {
                outer: region.outer.edges.iter().map(curve).collect(),
                holes: region
                    .holes
                    .iter()
                    .map(|l| l.edges.iter().map(curve).collect())
                    .collect(),
            });
        }
    }
    if let Some(e) = unused.first() {
        return Err(msg!("feat.sweep.not_on_profile", id = *e));
    }
    if out.is_empty() {
        let problems = sketch.profiles.diagnostics.len();
        let key = match problems {
            1 => "feat.error.no_profile_one",
            _ => "feat.error.no_profile_many",
        };
        return Err(msg!(key, count = problems));
    }
    Ok(out)
}

/// One solid per region, named after the feature, as one tool body.
fn tool(
    p: &Params<'_>,
    tol: &Tol,
    regions: &[Profile],
    sweep: impl Fn(&Profile) -> Result<Body, mf_ops::OpsError>,
) -> Result<Body, Msg> {
    let mut bodies = regions
        .iter()
        .map(|r| {
            sweep(r)
                .map(|b| b.with_feature(p.node.id.0))
                .map_err(|e| kernel::ops(&e))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if bodies.len() == 1 {
        return bodies.pop().ok_or_else(|| msg!("feat.sweep.no_solid"));
    }
    Body::merge(&bodies, tol).map_err(|e| kernel::topo(&e))
}

fn linear(
    p: &Params<'_>,
    inputs: &Inputs,
    tol: &Tol,
    mode: CombineMode,
) -> Result<FeatureOutput, Msg> {
    let sketch = profile_sketch(p, inputs)?;
    let regions = regions(p, sketch)?;
    let length = p.number("length")?;
    let second = if p.flag("mirrored")? {
        length
    } else {
        p.number("second_length")?
    };
    // A pad goes along the sketch normal, a pocket into the material.
    let along = (mode != CombineMode::Remove) != p.flag("reverse")?;
    let draft = p.number("draft")?;
    let limit = p.text("limit")?;
    if limit != limits::DIMENSION {
        if draft != 0.0 || second != 0.0 || p.flag("mirrored")? {
            return Err(msg!("feat.sweep.limit_with", limit = limit));
        }
        let limit = limits::Limit::of(p, inputs, tol, limit)?;
        let mut bodies = Vec::with_capacity(regions.len());
        for region in &regions {
            let prism = |from: f64, to: f64| {
                let (from, to) = if along { (from, to) } else { (-to, -from) };
                extrude(region, sketch.frame, from, to, None, 0.0, tol)
                    .map(|b| b.with_feature(p.node.id.0))
                    .map_err(|e| kernel::ops(&e))
            };
            let sweep = limits::Sweep {
                origin: sketch.frame.origin,
                direction: if along {
                    sketch.frame.z
                } else {
                    -sketch.frame.z
                },
                prism: &prism,
            };
            bodies.extend(limits::up_to(p, inputs, tol, &limit, &sweep, mode)?);
        }
        let body = limits::together(bodies, tol)?;
        return combined(p, inputs, tol, body, mode);
    }
    if p.number("offset")? != 0.0 {
        return Err(msg!("feat.sweep.offset_only"));
    }
    let (start, end, draft) = if along {
        (-second, length, draft)
    } else {
        (-length, second, -draft)
    };
    if end - start <= tol.linear {
        return Err(msg!(
            "feat.sweep.no_depth",
            length = Arg::Length(length),
            second = Arg::Length(second)
        ));
    }
    let body = tool(p, tol, &regions, |r| {
        extrude(r, sketch.frame, start, end, None, draft, tol)
    })?;
    combined(p, inputs, tol, body, mode)
}

/// A point and direction of the axis in sketch coordinates.
fn axis_of(
    p: &Params<'_>,
    inputs: &Inputs,
    tol: &Tol,
    sketch: &SketchOutput,
) -> Result<(DVec2, DVec2), Msg> {
    let in_plane = |a: DVec3, d: DVec3| {
        let (a, d) = (
            sketch.frame.point_to_local(a),
            sketch.frame.vector_to_local(d),
        );
        if a.z.abs() > tol.linear || d.z.abs() > tol.linear {
            return Err(msg!("feat.axis.not_in_plane"));
        }
        Ok((a.truncate(), d.truncate()))
    };
    match p.value("axis")? {
        Value::Int(id) => {
            let id = u64::try_from(*id).map_err(|_| msg!("feat.axis.missing"))?;
            let geometry = |e: u64| sketch.sketch.entity(EntityId(e)).map_err(|e| e.msg());
            let Geometry::Line { start, end } = geometry(id)?.geometry else {
                return Err(msg!("feat.axis.not_a_line", id = id));
            };
            let point = |e| sketch.sketch.point(e).map_err(|e| e.msg());
            let a = point(start)?;
            Ok((a, point(end)? - a))
        }
        Value::Ref(id) => match inputs.get_as::<FeatureOutput>(*id) {
            Some(FeatureOutput::Frame(f)) => in_plane(f.origin, f.z),
            _ => Err(msg!("feat.axis.not_reference", id = id.to_string())),
        },
        Value::SubShape(r) => {
            let Some(FeatureOutput::Solid(body)) = inputs.get_as::<FeatureOutput>(r.node) else {
                return Err(msg!("feat.axis.no_solid", id = r.node.to_string()));
            };
            let found = refs::resolve(body, r, p.margin, tol)?;
            let line = match found.id {
                SubShapeId::Edge(e) => body.edge(e).map(|e| &e.curve),
                _ => None,
            };
            let Some(Curve3::Line(line)) = line else {
                return Err(msg!("feat.axis.not_straight"));
            };
            let line = Curve3::Line(*line);
            let [a, b] = [0.0, 1.0].map(|t| mf_geom::ParamCurve::eval(&line, t));
            in_plane(a, b - a)
        }
        _ => Err(msg!("feat.axis.missing")),
    }
}

fn turned(
    p: &Params<'_>,
    inputs: &Inputs,
    tol: &Tol,
    mode: CombineMode,
) -> Result<FeatureOutput, Msg> {
    let sketch = profile_sketch(p, inputs)?;
    let regions = regions(p, sketch)?;
    let (point, direction) = axis_of(p, inputs, tol, sketch)?;
    let (first, second) = (p.number("first_angle")?, p.number("second_angle")?);
    if first + second <= tol.angular {
        return Err(msg!(
            "feat.sweep.no_angle",
            first = Arg::Angle(first),
            second = Arg::Angle(second)
        ));
    }
    let body = tool(p, tol, &regions, |r| {
        revolve(r, sketch.frame, point, direction, -second, first, tol)
    })?;
    combined(p, inputs, tol, body, mode)
}

fn pad(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, Msg> {
    linear(p, inputs, tol, CombineMode::Add)
}

fn pocket(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, Msg> {
    linear(p, inputs, tol, CombineMode::Remove)
}

fn shaft(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, Msg> {
    turned(p, inputs, tol, CombineMode::Add)
}

fn groove(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, Msg> {
    turned(p, inputs, tol, CombineMode::Remove)
}

fn linear_params(kind: &str) -> Vec<crate::schema::ParamSpec> {
    vec![
        sketch_ref(kind, "profile"),
        elements(kind, "loops"),
        length(kind, "length", 10.0),
        length(kind, "second_length", 0.0),
        flag(kind, "mirrored"),
        angle(kind, "draft", 0.0, -MAX_DRAFT, MAX_DRAFT),
        flag(kind, "reverse"),
        choice(kind, "limit", &limits::NAMES),
        optional(support(kind, "limit_plane")),
        offset(kind, "offset"),
    ]
}

fn turned_params(kind: &str) -> Vec<crate::schema::ParamSpec> {
    vec![
        sketch_ref(kind, "profile"),
        elements(kind, "loops"),
        axis(kind, "axis"),
        angle(kind, "first_angle", TAU, 0.0, TAU),
        angle(kind, "second_angle", 0.0, 0.0, TAU),
    ]
}

pub(crate) fn kinds() -> Vec<Kind> {
    let kind = |kind: &'static str, english, icon, params, function| Kind {
        kind,
        english,
        icon,
        category: "sketch based",
        produces: Produces::Solid,
        params,
        function: Some(function),
    };
    vec![
        kind(
            PAD,
            "Pad",
            "pad",
            linear_params(PAD),
            pad as crate::kinds::Function,
        ),
        kind(POCKET, "Pocket", "pocket", linear_params(POCKET), pocket),
        kind(SHAFT, "Shaft", "shaft", turned_params(SHAFT), shaft),
        kind(GROOVE, "Groove", "groove", turned_params(GROOVE), groove),
    ]
}

/// The sketch a feature's parameters take its profile from.
pub fn profile_of(params: &mf_doc::ParamMap) -> Option<NodeId> {
    match params.value("profile") {
        Some(Value::Ref(id)) => Some(*id),
        _ => None,
    }
}
