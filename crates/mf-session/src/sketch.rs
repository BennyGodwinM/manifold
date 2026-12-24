//! The sketch commands: create, edit and measure.

use mf_diag::msg;
use mf_diag::msg::{Arg, Msg};
use mf_doc::{Node, NodeId};
use mf_feat::{FeatureOutput, SKETCH, read_sketch, sketch_value};
use mf_math::Tol;
use mf_sketch::{EntityStatus, Geometry, Sketch, SolveReport, SolverOptions, Status};
use serde_json::{Map, Value as Json, json};

use crate::error::{SessionError, failed};
use crate::instance::Patch;
use crate::session::{Report, Session};
use crate::sketch_ops::SketchOp;

const EDIT: &str = "sketch.edit";

/// Whether every number of an argument is within the modelling range, so that
/// no result can overflow.
fn bounded(value: &Json, range: f64) -> bool {
    match value {
        Json::Number(n) => n.as_f64().is_some_and(|v| v.abs() <= range),
        Json::Array(a) => a.iter().all(|v| bounded(v, range)),
        Json::Object(o) => o.values().all(|v| bounded(v, range)),
        _ => true,
    }
}

fn solve_json(report: &SolveReport) -> Json {
    let status = match report.status {
        Status::Solved => "solved",
        Status::Conflicting => "conflicting",
        Status::NotConverged => "not_converged",
    };
    let mut out = json!({
        "status": status,
        "degrees_of_freedom": report.degrees_of_freedom,
        "residual": report.residual,
        "iterations": report.iterations,
        "redundant": report.redundant,
        "conflicting": report.conflicting,
    });
    if report.status == Status::Solved && report.degrees_of_freedom > 0 {
        out["information"] = json!(format!(
            "{}",
            msg!("session.sketch.under", count = report.degrees_of_freedom)
        ));
    }
    out
}

fn kind_of(geometry: &Geometry) -> &'static str {
    match geometry {
        Geometry::Point { .. } => "point",
        Geometry::Line { .. } => "line",
        Geometry::Circle { .. } => "circle",
        Geometry::Arc { .. } => "arc",
        Geometry::Ellipse { .. } => "ellipse",
        Geometry::EllipseArc { .. } => "ellipse_arc",
        Geometry::Spline { .. } => "spline",
        Geometry::ControlSpline { .. } => "control_spline",
    }
}

/// Ids in `after` that are not in `before`; both ascending.
fn created<T: Ord + Copy>(before: &[T], after: impl Iterator<Item = T>) -> Vec<T> {
    after
        .filter(|id| before.binary_search(id).is_err())
        .collect()
}

impl Session {
    /// Creates an empty sketch on a plane node or a planar face, in `parent`
    /// (default: the first body).
    ///
    /// # Errors
    /// No support, or one that is not a plane or planar face.
    pub fn create_sketch(
        &mut self,
        support: &Json,
        parent: Option<NodeId>,
        name: Option<&str>,
    ) -> Result<Report, SessionError> {
        let mut params = Map::new();
        params.insert("support".to_owned(), support.clone());
        self.insert_feature(SKETCH, parent, &params, name)
    }

    fn sketch_node(&self, node: NodeId) -> Result<(&Node, Sketch), SessionError> {
        let target = self.open_ref()?.document.get(node)?;
        if target.kind != SKETCH {
            return Err(failed(msg!(
                "session.sketch.not_sketch",
                name = &target.name
            )));
        }
        let sketch = match target.params.value("sketch") {
            Some(value) => read_sketch(value).map_err(failed)?,
            None => Sketch::new(),
        };
        Ok((target, sketch))
    }

    fn tolerance(&self) -> Result<Tol, SessionError> {
        let t = self.open_ref()?.document.tolerance();
        Ok(Tol {
            linear: t.linear,
            angular: t.angular,
        })
    }

    /// Applies the operations to a sketch in order, solves, and stores the
    /// result as one undo step. `data.ops` lists the ids each operation
    /// created, `data.created` all of them, `data.solve` the solve.
    ///
    /// # Errors
    /// An operation is malformed or fails; the message names it by its index
    /// and the sketch is unchanged.
    pub fn edit_sketch(&mut self, node: NodeId, ops: &[Json]) -> Result<Report, SessionError> {
        self.edit_sketch_with(node, ops, &crate::sketch_annotate::Notes::default())
    }

    /// [`Session::edit_sketch`] that also changes what is noted about the
    /// sketch's dimensions, in the same undo step.
    pub(crate) fn edit_sketch_with(
        &mut self,
        node: NodeId,
        ops: &[Json],
        notes: &crate::sketch_annotate::Notes,
    ) -> Result<Report, SessionError> {
        let max_ops = self.options.max_sketch_ops;
        if ops.len() > max_ops {
            return Err(failed(msg!(
                "session.sketch.too_many_ops",
                command = EDIT,
                limit = max_ops
            )));
        }
        let max = self.options.max_sketch_entities;
        let tol = self.tolerance()?;
        let (target, mut sketch) = self.sketch_node(node)?;
        let target = target.clone();
        let target = &target;
        let mut per_op = Vec::with_capacity(ops.len());
        let ids = |s: &Sketch| {
            let entities: Vec<_> = s.entities().map(|e| e.0).collect();
            let constraints: Vec<_> = s.constraints().map(|c| c.0).collect();
            (entities, constraints)
        };
        let first = ids(&sketch);
        let range = self.features.modelling_range();
        // A sketch that already reaches too far may be edited back.
        let limit = sketch.extent().max(range);
        let outside = || msg!("session.sketch.out_of_range", range = Arg::Length(range));
        for (index, json) in ops.iter().enumerate() {
            let name = json.get("op").and_then(Json::as_str).unwrap_or("?");
            let at = |e: Msg| {
                failed(msg!(
                    "session.at_op",
                    command = EDIT,
                    index = index,
                    op = name,
                    cause = e
                ))
            };
            if !bounded(json, range) {
                return Err(at(msg!("session.sketch.number_range")));
            }
            let op: SketchOp =
                serde_json::from_value(json.clone()).map_err(|e| at(Msg::verbatim(e)))?;
            if !notes.unfreezes(&op) {
                crate::sketch_driven::check(target, &op).map_err(at)?;
            }
            let before = ids(&sketch);
            // What an added entity is made of has been checked already.
            let adds = op.only_adds();
            op.apply(&mut sketch, &tol, max).map_err(at)?;
            if !adds && sketch.extent() > limit {
                return Err(at(outside()));
            }
            per_op.push(json!({
                "entities": created(&before.0, sketch.entities().map(|e| e.0)),
                "constraints": created(&before.1, sketch.constraints().map(|c| c.0)),
            }));
        }
        // An unsolvable sketch is stored as edited; the node then reports it.
        let report = sketch
            .solve(&tol, &SolverOptions::default())
            .map_err(|e| failed(msg!("session.at_command", command = EDIT, cause = e.msg())))?;
        if sketch.extent() > limit {
            return Err(failed(msg!(
                "session.at_command",
                command = EDIT,
                cause = outside()
            )));
        }
        let new = json!({
            "entities": created(&first.0, sketch.entities().map(|e| e.0)),
            "constraints": created(&first.1, sketch.constraints().map(|c| c.0)),
        });
        let value = sketch_value(&sketch).map_err(failed)?;
        // What is stored must load again.
        read_sketch(&value)
            .map_err(|e| failed(msg!("session.at_command", command = EDIT, cause = e)))?;
        let gone = crate::sketch_driven::gone(&self.open_ref()?.document, node, &sketch)?;
        let (places, cleared) = notes.changes(target, &new["constraints"], &gone);
        self.apply("edit sketch", Patch::Rebuild, true, |tx, _| {
            cleared
                .iter()
                .try_for_each(|key| tx.remove_param(node, key))?;
            tx.set_param(node, "sketch", value)?;
            gone.iter().try_for_each(|key| tx.remove_param(node, key))?;
            places
                .iter()
                .try_for_each(|(key, at)| tx.set_param(node, key.as_str(), at.clone()))
        })?;
        Ok(Report {
            node: Some(node),
            data: json!({ "ops": per_op, "created": new, "solve": solve_json(&report) }),
            ..self.report()
        })
    }

    /// Degrees of freedom, the state of every entity and the profiles of a
    /// sketch.
    ///
    /// # Errors
    /// Not a sketch.
    pub fn measure_sketch(&mut self, node: NodeId) -> Result<Report, SessionError> {
        self.ensure_design_mode()?;
        let tol = self.tolerance()?;
        let (_, sketch) = self.sketch_node(node)?;
        let bad = |e: mf_sketch::SketchError| failed(e.msg());
        let report = sketch
            .diagnose(&tol, &SolverOptions::default())
            .map_err(bad)?;
        let entities: Vec<Json> = sketch
            .entities()
            .map(|(id, e)| {
                let status = match report.entities.get(&id) {
                    Some(EntityStatus::Reference) => "reference".to_owned(),
                    Some(EntityStatus::Fixed) => "fixed".to_owned(),
                    Some(EntityStatus::Under { free }) => format!("free {free}"),
                    None => "unknown".to_owned(),
                };
                json!({
                    "id": id,
                    "kind": kind_of(&e.geometry),
                    "construction": e.construction,
                    "status": status,
                })
            })
            .collect();
        let profiles = sketch.profiles(&tol).map_err(bad)?;
        let loop_json = |l: &mf_sketch::Loop| {
            let ids: Vec<_> = l.edges.iter().map(|e| e.source).collect();
            json!({ "area": l.area.abs(), "entities": ids })
        };
        let mut total = 0.0;
        let regions: Vec<Json> = profiles
            .profiles
            .iter()
            .map(|p| {
                let area = p.outer.area.abs() - p.holes.iter().map(|h| h.area.abs()).sum::<f64>();
                total += area;
                json!({
                    "area": area,
                    "outer": loop_json(&p.outer),
                    "holes": p.holes.iter().map(loop_json).collect::<Vec<_>>(),
                })
            })
            .collect();
        let problems: Vec<String> = profiles
            .diagnostics
            .iter()
            .map(|d| format!("{d:?}"))
            .collect();
        let mut data = json!({
            "solve": solve_json(&report),
            "degrees_of_freedom": report.degrees_of_freedom,
            "entities": entities,
            "profiles": regions,
            "area": total,
            "problems": problems,
        });
        let open = self.open_ref()?;
        if let Some(FeatureOutput::Sketch(out)) = open.document.output_as::<FeatureOutput>(node) {
            data["frame"] = json!({
                "origin": out.frame.origin.to_array(),
                "x": out.frame.x.to_array(),
                "y": out.frame.y.to_array(),
                "normal": out.frame.z.to_array(),
            });
        }
        Ok(Report {
            node: Some(node),
            data,
            ..self.report()
        })
    }
}
