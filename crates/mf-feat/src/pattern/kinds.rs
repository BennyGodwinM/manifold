//! The three kinds: parameters and evaluators.

use std::collections::BTreeSet;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;

use mf_doc::{Inputs, NodeId, Value};
use mf_math::{DVec3, Tol};
use mf_ops::BooleanOptions;
use mf_topo::{Body, reflection};
use serde_json::json;

use super::apply::apply;
use super::layout::{self, Instance};
use super::reference::{self, Target};
use crate::combine::CombineMode;
use crate::kinds::{Function, Kind, Params, solid_of};
use crate::registry::FeatureOutput;
use crate::schema::{MAX_COORDINATE, ParamSpec, Produces, UnitKind, ValueType};
use crate::schema::{angle, choice, offset, optional, point, support};

/// Rectangular Pattern.
pub const RECT_PATTERN: &str = "part.rect_pattern";
/// Circular Pattern.
pub const CIRC_PATTERN: &str = "part.circ_pattern";
/// Mirror.
pub const MIRROR: &str = "part.mirror";

const ANGULAR_SPACING: &str = "angular_spacing";
pub(super) const TOTAL_ANGLE: &str = "total_angle";
pub(super) const COMPLETE_CROWN: &str = "complete_crown";

/// English parameter labels that only these kinds have.
pub(crate) fn param_label(name: &str) -> Option<&'static str> {
    Some(match name {
        "object" => "Object to copy",
        "direction_1" => "First direction",
        "instances_1" => "Instances in first direction",
        "spacing_1" => "Spacing in first direction",
        "direction_2" => "Second direction",
        "instances_2" => "Instances in second direction",
        "spacing_2" => "Spacing in second direction",
        "row_1" => "Row of the original in first direction",
        "row_2" => "Row of the original in second direction",
        "skip" => "Instances left out",
        "point" => "Axis point",
        "instances" => "Instances",
        "definition" => "Angles given by",
        "angular_spacing" => "Angular spacing",
        "total_angle" => "Total angle",
        "circles" => "Circles",
        "circle_spacing" => "Circle spacing",
        "plane" => "Mirroring element",
        _ => return None,
    })
}

fn count(p: &Params<'_>, name: &str) -> Result<i64, String> {
    match p.value(name)? {
        Value::Int(v) => Ok(*v),
        _ => Err(format!("{name}: expected a whole number")),
    }
}

/// The solid before the feature and, for each object, its tool and sense;
/// without objects the solid is its own tool.
#[allow(clippy::type_complexity)]
fn objects(
    p: &Params<'_>,
    inputs: &Inputs,
) -> Result<(Arc<Body>, Vec<(Arc<Body>, CombineMode)>), String> {
    let solid =
        solid_of(inputs, inputs.previous())?.ok_or("there is no solid before this feature")?;
    let Value::RefList(ids) = p.value("object")? else {
        return Err("object: expected a list of features".to_owned());
    };
    if ids.is_empty() {
        let tools = vec![(solid.clone(), CombineMode::Add)];
        return Ok((solid, tools));
    }
    let mut seen = BTreeSet::new();
    let mut tools = Vec::with_capacity(ids.len());
    for &id in ids.iter().filter(|&&id| seen.insert(id)) {
        tools.push(tool_of(p, inputs, id)?);
    }
    Ok((solid, tools))
}

fn tool_of(
    p: &Params<'_>,
    inputs: &Inputs,
    id: NodeId,
) -> Result<(Arc<Body>, CombineMode), String> {
    let refused = || {
        format!(
            "feature {id} cannot be copied: only features with a solid of their own can (Pad, \
             Pocket, Shaft, Groove, Hole); fillets, chamfers and other dress-up features and \
             patterns cannot. Leave the object empty to copy the whole solid"
        )
    };
    match inputs.get_as::<FeatureOutput>(id) {
        Some(FeatureOutput::Solid(result)) => p.context.tools.find(result, id).ok_or_else(refused),
        _ => Err(refused()),
    }
}

fn join(
    p: &Params<'_>,
    tol: &Tol,
    mut solid: Arc<Body>,
    tools: &[(Arc<Body>, CombineMode)],
    instances: &[Instance],
) -> Result<FeatureOutput, String> {
    // Faces and edges the copies only divide are one again.
    let options = BooleanOptions {
        merge_instances: true,
        ..p.boolean
    };
    for (tool, mode) in tools {
        solid = apply(solid, tool, *mode, instances, p.node.id.0, tol, &options)?;
    }
    Ok(FeatureOutput::Solid(solid))
}

fn rectangular(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    let (solid, tools) = objects(p, inputs)?;
    let counts = (count(p, "instances_1")?, count(p, "instances_2")?);
    let original = (count(p, "row_1")?, count(p, "row_2")?);
    let max = p.context.max_instances();
    let places = layout::places(counts, original, p.value("skip")?, max)?;
    let direction = |name: &str| -> Result<DVec3, String> {
        match reference::target(p.value(name)?, inputs, p.margin, tol)? {
            Target::Direction(d) | Target::Line(_, d) => Ok(d),
        }
    };
    let first = direction("direction_1").map_err(|e| format!("direction_1: {e}"))?;
    let second = if *p.value("direction_2")? != Value::Bool(false) {
        direction("direction_2").map_err(|e| format!("direction_2: {e}"))?
    } else {
        // Across the first direction, in the support.
        let normal = match p.value("support")? {
            Value::Bool(false) => DVec3::Z,
            value => reference::plane(value, inputs, p.margin, tol)?.normal,
        };
        normal.cross(first).normalize_or_zero()
    };
    if counts.1 > 1 && first.cross(second).length() <= tol.angular {
        return Err("give a direction_2 that is not parallel to direction_1".to_owned());
    }
    let spacing = |name: &str, n: i64| {
        let v = p.number(name)?;
        if n > 1 && v.abs() <= tol.linear {
            Err(format!("{name} must not be zero"))
        } else {
            Ok(v)
        }
    };
    let instances = layout::rectangular(
        &places,
        original,
        first * spacing("spacing_1", counts.0)?,
        second * spacing("spacing_2", counts.1)?,
    );
    join(p, tol, solid, &tools, &instances)
}

fn circular(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    let (solid, tools) = objects(p, inputs)?;
    let counts = (count(p, "instances")?, count(p, "circles")?);
    let max = p.context.max_instances();
    let places = layout::places(counts, (1, 1), p.value("skip")?, max)?;
    let Value::Point(through) = p.value("point")? else {
        return Err("point: expected three numbers".to_owned());
    };
    let (point, axis) = match reference::target(p.value("axis")?, inputs, p.margin, tol)
        .map_err(|e| format!("axis: {e}"))?
    {
        Target::Direction(d) => (DVec3::from_array(*through), d),
        Target::Line(at, d) => (at, d),
    };
    let step = layout::angular_step(
        p.text("definition")?,
        counts.0,
        p.number("angular_spacing")?,
        p.number("total_angle")?,
        tol,
    )?;
    let mut radial = DVec3::ZERO;
    if counts.1 > 1 {
        let spacing = p.number("circle_spacing")?;
        // Outwards from the axis through the middle of what is copied.
        let mut bounds = tools[0].0.bounding_box();
        for (tool, _) in &tools {
            bounds = bounds.union(&tool.bounding_box());
        }
        let off = (bounds.min + bounds.max) / 2.0 - point;
        let off = off - axis * off.dot(axis);
        if off.length() <= tol.linear {
            return Err("circles need an object that is not centred on the axis".to_owned());
        }
        if spacing.abs() <= tol.linear {
            return Err("circle_spacing must not be zero".to_owned());
        }
        radial = off.normalize() * spacing;
    }
    let instances = layout::circular(&places, point, axis, step, radial)?;
    join(p, tol, solid, &tools, &instances)
}

fn mirror(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    let (solid, tools) = objects(p, inputs)?;
    let plane = reference::plane(p.value("plane")?, inputs, p.margin, tol)
        .map_err(|e| format!("plane: {e}"))?;
    let image = Instance {
        at: (0, 1),
        transform: reflection(plane.point, plane.normal, tol).map_err(|e| e.to_string())?,
    };
    join(p, tol, solid, &tools, &[image])
}

fn spec(kind: &str, name: &str, ty: ValueType, default: Value) -> ParamSpec {
    ParamSpec {
        name: name.to_owned(),
        label_key: format!("feat.{kind}.{name}"),
        ty,
        default,
        min: None,
        max: None,
        unit: UnitKind::None,
        optional: false,
        choices: Vec::new(),
        shown_when: &[],
    }
}

fn object(kind: &str) -> ParamSpec {
    optional(spec(
        kind,
        "object",
        ValueType::Features,
        Value::RefList(Vec::new()),
    ))
}

fn direction(kind: &str, name: &str) -> ParamSpec {
    spec(kind, name, ValueType::Direction, Value::Bool(false))
}

/// A whole number of at least 1. The settings bound the instances.
fn whole(kind: &str, name: &str, default: i64) -> ParamSpec {
    ParamSpec {
        min: Some(1.0),
        max: Some(MAX_COORDINATE),
        ..spec(kind, name, ValueType::Int, Value::Int(default))
    }
}

fn skip(kind: &str) -> ParamSpec {
    spec(kind, "skip", ValueType::Places, Value::Data(json!([])))
}

fn rectangular_params() -> Vec<ParamSpec> {
    const K: &str = RECT_PATTERN;
    vec![
        object(K),
        direction(K, "direction_1"),
        whole(K, "instances_1", 2),
        offset(K, "spacing_1"),
        optional(direction(K, "direction_2")),
        whole(K, "instances_2", 1),
        offset(K, "spacing_2"),
        optional(support(K, "support")),
        whole(K, "row_1", 1),
        whole(K, "row_2", 1),
        skip(K),
    ]
}

fn circular_params() -> Vec<ParamSpec> {
    const K: &str = CIRC_PATTERN;
    let definitions = [ANGULAR_SPACING, TOTAL_ANGLE, COMPLETE_CROWN];
    vec![
        object(K),
        direction(K, "axis"),
        point(K, "point", [0.0; 3]),
        whole(K, "instances", 4),
        choice(K, "definition", &definitions),
        angle(K, "angular_spacing", FRAC_PI_2, -TAU, TAU),
        angle(K, "total_angle", PI, -TAU, TAU),
        whole(K, "circles", 1),
        offset(K, "circle_spacing"),
        skip(K),
    ]
}

pub(crate) fn kinds() -> Vec<Kind> {
    let kind = |kind, english, icon, params, function| Kind {
        kind,
        english,
        icon,
        category: "transformation",
        produces: Produces::Solid,
        params,
        function: Some(function),
    };
    vec![
        kind(
            RECT_PATTERN,
            "Rectangular Pattern",
            "rect_pattern",
            rectangular_params(),
            rectangular as Function,
        ),
        kind(
            CIRC_PATTERN,
            "Circular Pattern",
            "circ_pattern",
            circular_params(),
            circular,
        ),
        kind(
            MIRROR,
            "Mirror",
            "mirror",
            vec![object(MIRROR), support(MIRROR, "plane")],
            mirror,
        ),
    ]
}
