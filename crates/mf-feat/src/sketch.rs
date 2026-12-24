//! The sketch node: a `mf-sketch` sketch on a plane or a planar face.

use std::sync::Arc;

use mf_diag::msg;
use mf_diag::msg::{Arg, Msg};
use mf_doc::{Inputs, Value};
use mf_geom::ParamCurve;
use mf_math::{Aabb3, DVec3, Frame, Tol};
use mf_sketch::{Profiles, Sketch, SolveReport, SolverOptions, Status};
use mf_tess::{LodSet, Mesh};
use mf_topo::{EdgeId, SubShapeId};

use crate::error::FeatError;
use crate::hash::Fnv128;
use crate::kinds::{Kind, Params};
use crate::refs;
use crate::registry::FeatureOutput;
use crate::schema::{Produces, sketch_data, support};
use crate::shape::{ShapeKey, ShapeMeshes};

/// Sketch on a plane or planar face.
pub const SKETCH: &str = "sketch.sketch";

/// Marker hashed before a sketch mesh.
const SKETCH_KEY_DOMAIN: &[u8] = b"manifold sketch mesh";
/// Most segments of one drawn curve.
const MAX_SEGMENTS: usize = 2048;
/// Largest turn of a drawn segment (radians).
const TURN: f64 = 0.1;
/// Most dashes of one construction curve.
const MAX_DASHES: usize = 4096;
/// Chord deviation of a drawn curve when no level of detail is given (mm).
const FALLBACK_CHORD: f64 = 0.05;
/// Most conflicting constraints a message lists.
const LISTED_CONSTRAINTS: usize = 8;

/// Result of evaluating a sketch.
#[derive(Debug, Clone)]
pub struct SketchOutput {
    /// The sketch plane in part coordinates.
    pub frame: Frame,
    /// The solved sketch.
    pub sketch: Sketch,
    /// Its closed profiles and what could not be used.
    pub profiles: Profiles,
    /// The solve.
    pub report: SolveReport,
}

/// The parameter value holding a sketch.
///
/// # Errors
/// The sketch cannot be written.
pub fn sketch_value(sketch: &Sketch) -> Result<Value, Msg> {
    serde_json::to_value(sketch)
        .map(Value::Data)
        .map_err(Msg::verbatim)
}

/// The sketch of a parameter value.
///
/// # Errors
/// The value is not a sound sketch.
pub fn read_sketch(value: &Value) -> Result<Sketch, Msg> {
    let Value::Data(json) = value else {
        return Err(msg!("feat.expected.sketch_data"));
    };
    serde_json::from_value(json.clone())
        .map_err(|e| msg!("feat.sketch.bad", reason = e.to_string()))
}

fn list(ids: &[mf_sketch::ConstraintId]) -> Arg {
    let ids = ids.iter().take(LISTED_CONSTRAINTS);
    Arg::List(ids.map(|id| Arg::Text(id.to_string())).collect())
}

fn frame_of(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<Frame, Msg> {
    match p.value("support")? {
        Value::Ref(id) => match inputs.get_as::<FeatureOutput>(*id) {
            Some(FeatureOutput::Frame(frame)) => Ok(*frame),
            _ => Err(msg!("feat.sketch.support_not_plane", id = id.to_string())),
        },
        Value::SubShape(r) => {
            let Some(FeatureOutput::Solid(body)) = inputs.get_as::<FeatureOutput>(r.node) else {
                return Err(msg!("feat.sketch.no_solid", id = r.node.to_string()));
            };
            let found = refs::resolve(body, r, p.margin, tol)?;
            let SubShapeId::Face(face) = found.id else {
                return Err(msg!("feat.sketch.support"));
            };
            refs::face_frame(body, face, tol)
        }
        _ => Err(msg!("feat.sketch.support")),
    }
}

fn evaluate(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, Msg> {
    let frame = frame_of(p, inputs, tol)?;
    let mut sketch = read_sketch(p.value("sketch")?)?;
    let report = sketch
        .solve(tol, &SolverOptions::default())
        .map_err(|e| e.msg())?;
    match report.status {
        Status::Solved => {}
        Status::Conflicting => {
            return Err(msg!(
                "feat.sketch.conflict",
                constraints = list(&report.conflicting)
            ));
        }
        Status::NotConverged => return Err(msg!("feat.sketch.unsolved")),
    }
    let profiles = sketch.profiles(tol).map_err(|e| e.msg())?;
    Ok(FeatureOutput::Sketch(Arc::new(SketchOutput {
        frame,
        sketch,
        profiles,
        report,
    })))
}

pub(crate) fn kind() -> Kind {
    Kind {
        kind: SKETCH,
        english: "Sketch",
        icon: "sketch",
        category: "sketch",
        produces: Produces::Sketch,
        params: vec![support(SKETCH, "support"), sketch_data(SKETCH, "sketch")],
        function: Some(evaluate),
    }
}

impl SketchOutput {
    /// The curves as a mesh of lines only, in part coordinates. Construction
    /// curves are dashed with dashes of `dash` millimetres. `None` if there is
    /// nothing to draw.
    ///
    /// # Errors
    /// A curve cannot be built.
    pub fn display_mesh(
        &self,
        lods: &LodSet,
        dash: f64,
        tol: &Tol,
    ) -> Result<Option<(ShapeKey, ShapeMeshes)>, FeatError> {
        let bad = |e: String| FeatError::Shape(e);
        let levels = lods.levels();
        let chord = levels.first().map_or(FALLBACK_CHORD, |l| l.chord_tol);
        let mut mesh = Mesh::default();
        let mut bounds = Aabb3::EMPTY;
        let curves = self.sketch.curves(tol).map_err(|e| bad(e.to_string()))?;
        for (index, c) in curves.iter().enumerate() {
            let at = |t: f64| {
                let p = c.curve.eval(t);
                self.frame.point_to_world(DVec3::new(p.x, p.y, 0.0))
            };
            let samples = c.curve.sample(c.range, chord, TURN, MAX_SEGMENTS);
            let points: Vec<DVec3> = samples.iter().map(|&t| at(t)).collect();
            let segments: Vec<[DVec3; 2]> = points.windows(2).map(|w| [w[0], w[1]]).collect();
            let segments = if c.construction && dash > 0.0 {
                dashed(&segments, dash)
            } else {
                segments
            };
            let start = u32::try_from(mesh.edge_lines.len()).unwrap_or(u32::MAX);
            for p in segments.iter().flatten() {
                bounds = bounds.union(&Aabb3::from_points([*p]));
                mesh.edge_lines.push(p.as_vec3().to_array());
            }
            let end = u32::try_from(mesh.edge_lines.len()).unwrap_or(u32::MAX);
            let id = EdgeId::from_index(index);
            mesh.edge_ranges.push((id, start..end));
        }
        if mesh.edge_lines.is_empty() {
            return Ok(None);
        }
        mesh.bounds = bounds;
        // As a display cache read from a file has it.
        let mesh = Mesh::from_bytes(&mesh.to_bytes()).map_err(|e| bad(e.to_string()))?;
        let mut hash = Fnv128::default();
        hash.update(SKETCH_KEY_DOMAIN);
        hash.update(&mesh.to_bytes());
        Ok(Some((
            ShapeKey(hash.finish()),
            ShapeMeshes::new(vec![mesh]),
        )))
    }
}

/// Every other `dash` millimetres of a polyline.
fn dashed(segments: &[[DVec3; 2]], dash: f64) -> Vec<[DVec3; 2]> {
    let total: f64 = segments.iter().map(|[a, b]| a.distance(*b)).sum();
    let dash = dash.max(total / (2.0 * MAX_DASHES as f64));
    let mut out = Vec::new();
    let mut from = 0.0;
    for &[a, b] in segments {
        let length = a.distance(b);
        let to = from + length;
        let mut k = (from / (2.0 * dash)).floor();
        while 2.0 * dash * k < to {
            let lo = (2.0 * dash * k).max(from);
            let hi = (2.0 * dash * k + dash).min(to);
            if hi > lo {
                let at = |s: f64| a.lerp(b, (s - from) / length);
                out.push([at(lo), at(hi)]);
            }
            k += 1.0;
        }
        from = to;
    }
    out
}
