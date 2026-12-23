//! The built-in kinds of this stage and their evaluators.

use std::sync::Arc;

use mf_doc::{IN_WORK, Inputs, Node, NodeId, Value};
use mf_math::{DMat4, DVec2, DVec3, Frame, Tol};
use mf_ops::{BooleanOptions, primitives};
use mf_topo::Body;

use crate::combine::{ASSEMBLE, CombineMode, combine};
use crate::context::Context;
use crate::plane::plane;
use crate::registry::{FeatureEval, FeatureOutput};
use crate::schema::{FeatureSchema, ParamSpec, Produces, profile_points};
use crate::schema::{flag, offset, optional, support};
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

/// Reads parameters, falling back to the schema defaults.
pub(crate) struct Params<'a> {
    pub(crate) node: &'a Node,
    /// Settings and records shared by the evaluators.
    pub(crate) context: &'a Context,
    schema: &'a FeatureSchema,
    /// The re-attach ratio of sub-shape references.
    pub(crate) margin: f64,
    /// Limits and switches of boolean operations.
    pub(crate) boolean: BooleanOptions,
}

impl Params<'_> {
    pub(crate) fn value(&self, name: &str) -> Result<&Value, String> {
        let spec = self
            .schema
            .param(name)
            .ok_or_else(|| format!("no parameter '{name}'"))?;
        let value = self.node.params.value(name).unwrap_or(&spec.default);
        spec.check(value).map_err(|e| format!("{name}: {e}"))?;
        Ok(value)
    }

    pub(crate) fn number(&self, name: &str) -> Result<f64, String> {
        self.value(name)?
            .as_number()
            .ok_or_else(|| format!("{name}: expected a number"))
    }

    /// How material added by this node joins the solid before it.
    fn added(&self) -> CombineMode {
        match self.node.params.value(ASSEMBLE) {
            Some(Value::Bool(false)) => CombineMode::Add,
            _ => CombineMode::Assemble,
        }
    }

    pub(crate) fn text(&self, name: &str) -> Result<&str, String> {
        match self.value(name)? {
            Value::Text(v) => Ok(v),
            _ => Err(format!("{name}: expected text")),
        }
    }

    pub(crate) fn flag(&self, name: &str) -> Result<bool, String> {
        match self.value(name)? {
            Value::Bool(v) => Ok(*v),
            _ => Err(format!("{name}: expected true or false")),
        }
    }

    pub(crate) fn vec3(&self, name: &str) -> Result<DVec3, String> {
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

pub(crate) type Function = fn(&Params<'_>, &Inputs, &Tol) -> Result<FeatureOutput, String>;

pub(crate) struct Builtin {
    pub(crate) schema: FeatureSchema,
    pub(crate) function: Function,
    pub(crate) context: Arc<Context>,
}

impl FeatureEval for Builtin {
    fn evaluate(&self, node: &Node, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
        let params = Params {
            node,
            context: &self.context,
            schema: &self.schema,
            margin: self.context.reference_margin(),
            boolean: self.context.boolean(),
        };
        (self.function)(&params, inputs, tol)
    }
}

/// The solid an input feature produced; `None` if it has no material (an
/// empty nested body).
pub(crate) fn solid_of(inputs: &Inputs, id: Option<NodeId>) -> Result<Option<Arc<Body>>, String> {
    let Some(id) = id else {
        return Ok(None);
    };
    inputs
        .get_as::<FeatureOutput>(id)
        .map(|output| output.solids().first().cloned())
        .ok_or_else(|| format!("feature {id} produced no result"))
}

/// The result of a feature: its tool solid, named after the node, combined
/// with the result of the feature before it.
fn feature(
    p: &Params<'_>,
    inputs: &Inputs,
    tol: &Tol,
    tool: Result<Body, mf_ops::OpsError>,
) -> Result<FeatureOutput, String> {
    let tool = tool.map_err(|e| e.to_string())?.with_feature(p.node.id.0);
    combined(p, inputs, tol, tool, CombineMode::Add)
}

/// A named tool body combined with the result of the feature before it.
pub(crate) fn combined(
    p: &Params<'_>,
    inputs: &Inputs,
    tol: &Tol,
    tool: Body,
    mode: CombineMode,
) -> Result<FeatureOutput, String> {
    let previous = solid_of(inputs, inputs.previous())?;
    let mode = match mode {
        CombineMode::Add => p.added(),
        other => other,
    };
    let tool = Arc::new(tool);
    let result = combine(previous.as_ref(), tool.clone(), mode, tol, &p.boolean)?;
    p.context.tools.record(&result, p.node.id, &tool, mode);
    Ok(FeatureOutput::Solid(result))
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

fn block(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    let frame = p.placement(tol)?;
    let (dx, dy, dz) = (p.number("dx")?, p.number("dy")?, p.number("dz")?);
    feature(p, inputs, tol, primitives::block(frame, dx, dy, dz, tol))
}

fn cylinder(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    let frame = p.placement(tol)?;
    let tool = primitives::cylinder(frame, p.number("radius")?, p.number("height")?, tol);
    feature(p, inputs, tol, tool)
}

fn cone(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    let frame = p.placement(tol)?;
    let (bottom, top) = (p.number("bottom_radius")?, p.number("top_radius")?);
    let tool = primitives::cone(frame, bottom, top, p.number("height")?, tol);
    feature(p, inputs, tol, tool)
}

fn sphere(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    let frame = p.placement(tol)?;
    let tool = primitives::sphere(frame, p.number("radius")?, tol);
    feature(p, inputs, tol, tool)
}

fn torus(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    let frame = p.placement(tol)?;
    let (major, minor) = (p.number("major_radius")?, p.number("minor_radius")?);
    let tool = primitives::torus(frame, major, minor, tol);
    feature(p, inputs, tol, tool)
}

fn prism(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    let frame = p.placement(tol)?;
    let polygon: Vec<DVec2> = profile_points(p.value("profile")?)?
        .into_iter()
        .map(DVec2::from_array)
        .collect();
    let tool = primitives::prism(frame, &polygon, p.number("height")?, tol);
    feature(p, inputs, tol, tool)
}

/// The solid of the body's result feature. A body inside another body is a
/// feature of it and adds its solid to what came before.
fn part_body(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    match p.node.params.value(IN_WORK) {
        None => {}
        Some(Value::Ref(id)) if p.node.children.contains(id) => {}
        Some(_) => return Err("the in-work object is not a feature of this body".into()),
    }
    let own = solid_of(inputs, inputs.result())?;
    let previous = solid_of(inputs, inputs.previous())?;
    let body = match own {
        Some(own) => Some(combine(previous.as_ref(), own, p.added(), tol, &p.boolean)?),
        None => previous,
    };
    Ok(body.map_or(FeatureOutput::None, FeatureOutput::Solid))
}

/// Label, English text, icon and parameters of a kind.
pub(crate) struct Kind {
    pub(crate) kind: &'static str,
    pub(crate) english: &'static str,
    pub(crate) icon: &'static str,
    pub(crate) category: &'static str,
    pub(crate) produces: Produces,
    pub(crate) params: Vec<ParamSpec>,
    pub(crate) function: Option<Function>,
}

pub(crate) fn builtins() -> Vec<Kind> {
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
    let body = Produces::Body;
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
                optional(support(PLANE, "reference")),
                offset(PLANE, "offset"),
                flag(PLANE, "reverse"),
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
            body,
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
