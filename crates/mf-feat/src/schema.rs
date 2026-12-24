//! Parameter schemas: what each feature kind takes, as data.

pub use values::profile_points;
mod values;

use mf_diag::msg;
use mf_diag::msg::{Arg, Msg};
use mf_doc::{NodeId, Value};
use serde::Serialize;
use serde_json::{Value as Json, json};

mod reference;
mod shown;
mod specs;

pub use reference::MAX_EDGES;
use reference::{
    axis_value, edge_list, face_list, reference_json, sub_shape, thickness_groups, thickness_json,
};
pub use shown::ShownWhen;
pub(crate) use shown::declare;
pub(crate) use specs::*;

/// Largest magnitude of a length or coordinate the built-in schemas accept
/// (mm). Plug-ins and hosts may register schemas with other limits.
pub const MAX_COORDINATE: f64 = 1e9;
/// Most points a sketch profile may have.
pub const MAX_PROFILE_POINTS: usize = 1000;
/// Longest point list stored as text by older files; a guard, not a limit of
/// the model.
const MAX_PROFILE_TEXT: usize = 128 * 1024;
/// Longest text value of a parameter; a guard against hostile input.
const MAX_TEXT: usize = 4096;

/// Type of a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ValueType {
    /// Millimetres.
    Length,
    /// Radians.
    Angle,
    /// Number.
    Real,
    /// Whole number.
    Int,
    /// Switch.
    Bool,
    /// Text.
    Text,
    /// Position `[x, y, z]`.
    Point,
    /// Direction `[x, y, z]`.
    Vector,
    /// Column-major 4x4 matrix, 16 numbers.
    Transform,
    /// Planar polygon `[[x, y], ...]`, stored as [`Value::Points2`]. Older
    /// files hold it as JSON text, which is still read.
    Profile,
    /// A plane node ([`Value::Ref`]) or a planar face ([`Value::SubShape`]).
    Support,
    /// A sketch node ([`Value::Ref`]).
    SketchRef,
    /// The contents of a sketch ([`Value::Data`]).
    SketchData,
    /// A list of sketch entity ids ([`Value::Data`]).
    Elements,
    /// A sketch line ([`Value::Int`]), a reference axis ([`Value::Ref`]) or
    /// a straight edge ([`Value::SubShape`]).
    Axis,
    /// A list of edges of the solid before the feature
    /// ([`Value::SubShapes`]).
    Edges,
    /// A list of faces of the solid before the feature
    /// ([`Value::SubShapes`]).
    Faces,
    /// Groups of faces with a thickness of their own
    /// ([`Value::ValuedSubShapes`]), written
    /// `[{"faces": [...], "thickness": 5}]`.
    OtherThickness,
    /// A pulling direction: a plane node ([`Value::Ref`]), a planar face
    /// ([`Value::SubShape`]) or three numbers ([`Value::Vector`]).
    Direction,
    /// Features whose solids are copied: a list of nodes
    /// ([`Value::RefList`]), empty for the whole solid.
    Features,
    /// Places of a pattern, `[[i, j], ...]` ([`Value::Data`]).
    Places,
}

/// Which display unit a UI applies to a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum UnitKind {
    /// Dimensionless.
    None,
    /// Length unit of the document.
    Length,
    /// Angle unit of the document.
    Angle,
}

/// What evaluating a kind yields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Produces {
    /// No result.
    Nothing,
    /// A reference frame.
    Frame,
    /// One solid, which is displayed.
    Solid,
    /// A sketch: curves on a plane.
    Sketch,
    /// A body: the solid after the last of its features. It is displayed
    /// split by the feature that made each face.
    Body,
}

/// One parameter of a feature kind.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ParamSpec {
    /// Name in the node's parameter map.
    pub name: String,
    /// String-table key of the label.
    pub label_key: String,
    /// Type.
    pub ty: ValueType,
    /// Value used when none is given.
    pub default: Value,
    /// Lower limit (of each component for points, vectors and transforms).
    pub min: Option<f64>,
    /// Upper limit, likewise.
    pub max: Option<f64>,
    /// Display unit.
    pub unit: UnitKind,
    /// Whether a reference parameter may be left unset.
    pub optional: bool,
    /// The words a text parameter accepts; empty for free text.
    pub choices: Vec<String>,
    /// Conditions under which the parameter applies; empty for always.
    #[serde(skip_serializing_if = "<[ShownWhen]>::is_empty")]
    pub shown_when: &'static [ShownWhen],
}

/// Description of a feature kind.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FeatureSchema {
    /// Kind key, e.g. `prim.block`.
    pub kind: String,
    /// String-table key of the label.
    pub label_key: String,
    /// Icon name, interpreted by the UI.
    pub icon: String,
    /// Grouping in menus.
    pub category: String,
    /// Parameters in panel order.
    pub params: Vec<ParamSpec>,
    /// Whether it is a feature of a body, building on the one before it.
    pub order_dependent: bool,
    /// Result type.
    pub produces: Produces,
}

impl FeatureSchema {
    /// The parameter of this name.
    pub fn param(&self, name: &str) -> Option<&ParamSpec> {
        self.params.iter().find(|p| p.name == name)
    }
}

/// Most entity ids in a [`ValueType::Elements`] list.
const MAX_ELEMENTS: usize = 10_000;
