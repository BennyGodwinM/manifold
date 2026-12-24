//! `hole.create`: a hole on a planar face together with the sketch holding its
//! point, as one undo step.

use mf_cmd::{Args, CommandMeta};
use mf_diag::{msg, msg::Msg};
use mf_doc::{NodeId, NodeSpec, Value};
use mf_feat::{FeatureOutput, Produces, SKETCH, hole::HOLE, refs, sketch_value};
use mf_math::{DVec2, DVec3, Tol};
use mf_sketch::Sketch;
use serde_json::{Value as Json, json};

use crate::args::Reader;
use crate::commands::SessionCommand;
use crate::error::{SessionError, failed};
use crate::insert::{add_feature, parent_for};
use crate::instance::Patch;
use crate::session::{Report, Session};
use crate::sketch_ops::SketchOp;

/// Arguments of the command that are not parameters of the hole.
const OWN: [&str; 5] = ["support", "at", "point", "parent", "name"];
/// Parameters of the hole that the command fills in itself.
const FILLED: [&str; 4] = ["support", "position", "u", "v"];

fn create(s: &mut Session, args: &Args) -> Result<Report, SessionError> {
    s.ensure_design_mode()?;
    let schema = s
        .features()
        .schema(HOLE)
        .cloned()
        .ok_or_else(|| failed(msg!("session.hole.unavailable")))?;
    let mut allowed: Vec<&str> = OWN.to_vec();
    allowed.extend(
        schema
            .params
            .iter()
            .map(|p| p.name.as_str())
            .filter(|n| !FILLED.contains(n)),
    );
    let a = Reader::new("hole.create", args, &allowed)?;
    let numbers = |name: &str, count: usize| -> Result<Option<Vec<f64>>, SessionError> {
        let Some(json) = args.get(name).filter(|j| !j.is_null()) else {
            return Ok(None);
        };
        serde_json::from_value::<Vec<f64>>(json.clone())
            .ok()
            .filter(|v| v.len() == count)
            .filter(|v| v.iter().all(|x| x.abs() <= mf_feat::MAX_COORDINATE))
            .map(Some)
            .ok_or_else(|| a.bad(name, msg!("session.arg.numbers", count = count)))
    };
    let at = numbers("at", 2)?;
    let point = numbers("point", 3)?;

    let doc = &s.open_ref()?.document;
    let parent = parent_for(doc, Produces::Solid, a.node("parent")?)?;
    let spec_of = |name: &str| {
        schema
            .param(name)
            .ok_or_else(|| failed(msg!("session.hole.no_parameter", name = name)))
    };
    let support_spec = spec_of("support")?;
    let support = support_spec
        .parse_json(&crate::refs::complete(
            doc,
            parent,
            support_spec,
            a.value("support")?,
        )?)
        .map_err(|e| failed(msg!("session.parameter", name = "support", cause = e)))?;
    let not_flat = || failed(msg!("session.hole.support"));
    let Value::SubShape(reference) = &support else {
        return Err(not_flat());
    };
    // The hole goes behind the body's result: a face of this body is looked
    // up there, as the rebuild will.
    let own = std::iter::successors(doc.node(reference.node), |n| {
        n.parent.and_then(|p| doc.node(p))
    })
    .any(|n| n.id == parent);
    let source = match doc.result_feature(parent) {
        Some(before) if own => before,
        _ => reference.node,
    };
    let Some(FeatureOutput::Solid(body)) = doc.output_as::<FeatureOutput>(source) else {
        return Err(failed(msg!("session.hole.support_no_solid")));
    };
    let t = doc.tolerance();
    let tol = Tol {
        linear: t.linear,
        angular: t.angular,
    };
    let margin = s.features().reference_margin();
    let found = refs::resolve(body, reference, margin, &tol).map_err(failed)?;
    let mf_topo::SubShapeId::Face(face) = found.id else {
        return Err(not_flat());
    };
    let frame = refs::face_frame(body, face, &tol).map_err(failed)?;
    let at = match (at, point) {
        (Some(at), None) => DVec2::new(at[0], at[1]),
        // The nearest place of the face's plane, in the frame of the face.
        (None, Some(p)) => frame
            .point_to_local(DVec3::new(p[0], p[1], p[2]))
            .truncate(),
        _ => return Err(a.bad("at", msg!("session.arg.at_or_point"))),
    };

    let mut sketch = Sketch::new();
    let add: SketchOp = serde_json::from_value(json!({ "op": "add_point", "at": [at.x, at.y] }))
        .map_err(|e| failed(Msg::verbatim(e)))?;
    add.apply(&mut sketch, &tol, s.options().max_sketch_entities)
        .map_err(failed)?;
    let contents = sketch_value(&sketch).map_err(failed)?;

    let mut values = Vec::new();
    for p in &schema.params {
        let value = match args
            .get(&p.name)
            .filter(|_| !FILLED.contains(&p.name.as_str()))
        {
            Some(json) => p
                .parse_json(json)
                .map_err(|e| failed(msg!("session.parameter", name = &p.name, cause = e)))?,
            None if p.name == "support" => support.clone(),
            None => p.default.clone(),
        };
        values.push((p.name.clone(), value));
    }
    let name = match a.text("name")? {
        Some(name) => {
            crate::edit::check_name(name)?;
            name.to_owned()
        }
        None => doc.unique_name(&mf_diag::i18n::tr(&schema.label_key)),
    };
    let sketch_label = s
        .features()
        .schema(SKETCH)
        .map_or_else(|| SKETCH.to_owned(), |k| mf_diag::i18n::tr(&k.label_key));
    let sketch_spec = NodeSpec::new(SKETCH, doc.unique_name(&sketch_label))
        .with_param("support", support)
        .with_param("sketch", contents);
    let mut made: Option<NodeId> = None;
    let node = s.apply("hole", Patch::Rebuild, true, |tx, _| {
        let sketch = add_feature(tx, parent, sketch_spec, false)?;
        tx.set_visible(sketch, false)?;
        made = Some(sketch);
        let spec = values
            .into_iter()
            .fold(NodeSpec::new(HOLE, name), |spec, (key, value)| {
                if key == "position" {
                    spec.with_param(key, Value::Ref(sketch))
                } else {
                    spec.with_param(key, value)
                }
            });
        add_feature(tx, parent, spec, true)
    })?;
    Ok(Report {
        node: Some(node),
        data: json!({ "sketch": made.map(|s| Json::from(s.0)) }),
        ..s.report()
    })
}

/// The commands, for [`crate::command_table`].
pub(crate) fn commands() -> Vec<SessionCommand> {
    vec![SessionCommand {
        meta: CommandMeta::new(
            "hole.create",
            "Hole",
            "Drill a hole in a planar face",
            "hole",
        ),
        run: create,
    }]
}
