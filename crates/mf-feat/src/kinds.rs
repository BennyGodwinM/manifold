//! The built-in kinds of this stage and their evaluators.

use std::sync::Arc;

use mf_doc::{Inputs, Node, Value};
use mf_math::{DMat4, DVec2, DVec3, Frame, Tol};
use mf_ops::primitives;

use crate::registry::{FeatureEval, FeatureOutput, FeatureRegistry};
use crate::schema::{FeatureSchema, ParamSpec, Produces, profile_points};
use crate::schema::{length, placement, point, profile, vector};

/// Reference plane.
pub const PLANE: &str = "ref.plane";
/// Reference axis system.
pub const AXIS_SYSTEM: &str = "ref.axis_system";
/// Container of solid features.
pub const PART_BODY: &str = "part.body";
/// Block primitive.
pub const BLOCK: &str = "prim.block";
/// Cylinder primitive.
pub const CYLINDER: &str = "prim.cylinder";
/// Cone primitive.
pub const CONE: &str = "prim.cone";
/// Sphere primitive.
pub const SPHERE: &str = "prim.sphere";
/// Torus primitive.
pub const TORUS: &str = "prim.torus";
/// Prism primitive.
pub const PRISM: &str = "prim.prism";
/// Sub-assembly definition holding instances.
pub const GROUP: &str = "asm.group";
/// Hidden parameter of [`PART_BODY`] listing the features it collects. The
/// session keeps it equal to the unsuppressed solid children.
pub const MEMBERS: &str = "members";

/// Reads parameters, falling back to the schema defaults.
struct Params<'a> {
    node: &'a Node,
    schema: &'a FeatureSchema,
}

impl Params<'_> {
    fn value(&self, name: &str) -> Result<&Value, String> {
        let spec = self
            .schema
            .param(name)
            .ok_or_else(|| format!("no parameter '{name}'"))?;
        let value = self.node.params.value(name).unwrap_or(&spec.default);
        spec.check(value).map_err(|e| format!("{name}: {e}"))?;
        Ok(value)
    }

    fn number(&self, name: &str) -> Result<f64, String> {
        self.value(name)?
            .as_number()
            .ok_or_else(|| format!("{name}: expected a number"))
    }

    fn vec3(&self, name: &str) -> Result<DVec3, String> {
        match self.value(name)? {
            Value::Point(p) | Value::Vector(p) => Ok(DVec3::from_array(*p)),
            _ => Err(format!("{name}: expected three numbers")),
        }
    }

    fn placement(&self, tol: &Tol) -> Result<Frame, String> {
        let Value::Transform(m) = self.value("placement")? else {
            return Err("placement: expected a transform".into());
        };
        Frame::from_mat4(DMat4::from_cols_array(m), tol)
            .map_err(|e| format!("placement must be a rigid motion: {e}"))
    }
}

type Function = fn(&Params<'_>, &Inputs, &Tol) -> Result<FeatureOutput, String>;

struct Builtin {
    schema: FeatureSchema,
    function: Function,
}

impl FeatureEval for Builtin {
    fn evaluate(&self, node: &Node, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
        let params = Params {
            node,
            schema: &self.schema,
        };
        (self.function)(&params, inputs, tol)
    }
}

fn solid(body: Result<mf_topo::Body, mf_ops::OpsError>) -> Result<FeatureOutput, String> {
    body.map(|b| FeatureOutput::Solid(Arc::new(b)))
        .map_err(|e| e.to_string())
}

fn plane(p: &Params<'_>, _: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    Frame::from_origin_zx(
        p.vec3("origin")?,
        p.vec3("normal")?,
        p.vec3("x_direction")?,
        tol,
    )
    .map(FeatureOutput::Frame)
    .map_err(|e| e.to_string())
}

fn axis_system(p: &Params<'_>, _: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    Frame::from_origin_zx(
        p.vec3("origin")?,
        p.vec3("z_direction")?,
        p.vec3("x_direction")?,
        tol,
    )
    .map(FeatureOutput::Frame)
    .map_err(|e| e.to_string())
}

fn block(p: &Params<'_>, _: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    let frame = p.placement(tol)?;
    let (dx, dy, dz) = (p.number("dx")?, p.number("dy")?, p.number("dz")?);
    solid(primitives::block(frame, dx, dy, dz, tol))
}

fn cylinder(p: &Params<'_>, _: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    let frame = p.placement(tol)?;
    solid(primitives::cylinder(
        frame,
        p.number("radius")?,
        p.number("height")?,
        tol,
    ))
}

fn cone(p: &Params<'_>, _: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    let frame = p.placement(tol)?;
    let (bottom, top) = (p.number("bottom_radius")?, p.number("top_radius")?);
    solid(primitives::cone(
        frame,
        bottom,
        top,
        p.number("height")?,
        tol,
    ))
}

fn sphere(p: &Params<'_>, _: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    let frame = p.placement(tol)?;
    solid(primitives::sphere(frame, p.number("radius")?, tol))
}

fn torus(p: &Params<'_>, _: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    let frame = p.placement(tol)?;
    let (major, minor) = (p.number("major_radius")?, p.number("minor_radius")?);
    solid(primitives::torus(frame, major, minor, tol))
}

fn prism(p: &Params<'_>, _: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    let frame = p.placement(tol)?;
    let polygon: Vec<DVec2> = profile_points(p.value("profile")?)?
        .into_iter()
        .map(DVec2::from_array)
        .collect();
    solid(primitives::prism(frame, &polygon, p.number("height")?, tol))
}

fn part_body(p: &Params<'_>, inputs: &Inputs, _: &Tol) -> Result<FeatureOutput, String> {
    let mut solids = Vec::new();
    if let Some(Value::RefList(members)) = p.node.params.value(MEMBERS) {
        for &id in members {
            match inputs.get_as::<FeatureOutput>(id) {
                Some(output) => solids.extend(output.solids().iter().cloned()),
                None => return Err(format!("member {id} produced no result")),
            }
        }
    }
    Ok(FeatureOutput::Solids(solids))
}

/// Label, English text, icon and parameters of a kind.
struct Kind {
    kind: &'static str,
    english: &'static str,
    icon: &'static str,
    category: &'static str,
    produces: Produces,
    params: Vec<ParamSpec>,
    function: Option<Function>,
}

/// English parameter labels, by parameter name.
fn param_label(name: &str) -> &'static str {
    match name {
        "origin" => "Origin",
        "normal" => "Normal",
        "x_direction" => "X direction",
        "z_direction" => "Z direction",
        "dx" => "Length X",
        "dy" => "Length Y",
        "dz" => "Length Z",
        "radius" => "Radius",
        "height" => "Height",
        "bottom_radius" => "Bottom radius",
        "top_radius" => "Top radius",
        "major_radius" => "Major radius",
        "minor_radius" => "Minor radius",
        "profile" => "Profile",
        "placement" => "Placement",
        _ => "Value",
    }
}

fn builtins() -> Vec<Kind> {
    let kind = |kind, english, icon, category, produces, params, function| Kind {
        kind,
        english,
        icon,
        category,
        produces,
        params,
        function,
    };
    let none = Produces::Nothing;
    let (frame, one) = (Produces::Frame, Produces::Solid);
    vec![
        kind(
            PLANE,
            "Plane",
            "plane",
            "reference",
            frame,
            vec![
                point(PLANE, "origin", [0.0; 3]),
                vector(PLANE, "normal", [0.0, 0.0, 1.0]),
                vector(PLANE, "x_direction", [1.0, 0.0, 0.0]),
            ],
            Some(plane as Function),
        ),
        kind(
            AXIS_SYSTEM,
            "Axis System",
            "axis-system",
            "reference",
            frame,
            vec![
                point(AXIS_SYSTEM, "origin", [0.0; 3]),
                vector(AXIS_SYSTEM, "x_direction", [1.0, 0.0, 0.0]),
                vector(AXIS_SYSTEM, "z_direction", [0.0, 0.0, 1.0]),
            ],
            Some(axis_system),
        ),
        kind(
            PART_BODY,
            "Body",
            "body",
            "structure",
            Produces::Solids,
            vec![],
            Some(part_body),
        ),
        kind(
            BLOCK,
            "Block",
            "block",
            "primitive",
            one,
            vec![
                length(BLOCK, "dx", 10.0),
                length(BLOCK, "dy", 10.0),
                length(BLOCK, "dz", 10.0),
                placement(BLOCK),
            ],
            Some(block),
        ),
        kind(
            CYLINDER,
            "Cylinder",
            "cylinder",
            "primitive",
            one,
            vec![
                length(CYLINDER, "radius", 5.0),
                length(CYLINDER, "height", 10.0),
                placement(CYLINDER),
            ],
            Some(cylinder),
        ),
        kind(
            CONE,
            "Cone",
            "cone",
            "primitive",
            one,
            vec![
                length(CONE, "bottom_radius", 5.0),
                length(CONE, "top_radius", 2.0),
                length(CONE, "height", 10.0),
                placement(CONE),
            ],
            Some(cone),
        ),
        kind(
            SPHERE,
            "Sphere",
            "sphere",
            "primitive",
            one,
            vec![length(SPHERE, "radius", 5.0), placement(SPHERE)],
            Some(sphere),
        ),
        kind(
            TORUS,
            "Torus",
            "torus",
            "primitive",
            one,
            vec![
                length(TORUS, "major_radius", 10.0),
                length(TORUS, "minor_radius", 2.0),
                placement(TORUS),
            ],
            Some(torus),
        ),
        kind(
            PRISM,
            "Prism",
            "prism",
            "primitive",
            one,
            vec![
                profile(PRISM, "profile", &[[0.0, 0.0], [10.0, 0.0], [5.0, 8.0]]),
                length(PRISM, "height", 10.0),
                placement(PRISM),
            ],
            Some(prism),
        ),
        kind(
            GROUP,
            "Assembly",
            "assembly",
            "structure",
            none,
            vec![],
            None,
        ),
        kind(
            mf_doc::product::DEFINITIONS_KIND,
            "Definitions",
            "definitions",
            "structure",
            none,
            vec![],
            None,
        ),
        kind(
            mf_doc::product::INSTANCE_KIND,
            "Instance",
            "instance",
            "structure",
            none,
            vec![placement(mf_doc::product::INSTANCE_KIND)],
            None,
        ),
    ]
}

pub(crate) fn register_builtins(registry: &mut FeatureRegistry) {
    for k in builtins() {
        let schema = FeatureSchema {
            kind: k.kind.to_owned(),
            label_key: format!("feat.{}.label", k.kind),
            icon: k.icon.to_owned(),
            category: k.category.to_owned(),
            params: k.params,
            order_dependent: false,
            produces: k.produces,
        };
        let mut english = vec![(schema.label_key.clone(), k.english)];
        for p in &schema.params {
            english.push((p.label_key.clone(), param_label(&p.name)));
        }
        let english: Vec<(&str, &str)> = english.iter().map(|(a, b)| (a.as_str(), *b)).collect();
        let eval = k.function.map(|function| {
            Arc::new(Builtin {
                schema: schema.clone(),
                function,
            }) as Arc<dyn FeatureEval>
        });
        // Built-in kinds are distinct, so this cannot fail.
        if let Err(e) = registry.register(schema, eval, &english) {
            log::error!("{e}");
        }
    }
}
