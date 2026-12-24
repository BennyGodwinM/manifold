//! Sub-shape references given as command arguments.

use mf_diag::{msg, msg::Msg};
use mf_doc::{Document, NodeId};
use mf_feat::{FeatureOutput, ParamSpec, ValueType, refs};
use mf_math::Tol;
use mf_topo::{NameIndex, Resolution, SubShapeName};
use serde_json::{Value as Json, json};

use crate::error::{SessionError, failed};

/// The container of an existing node.
pub(crate) fn container(doc: &Document, node: NodeId) -> NodeId {
    doc.node(node)
        .and_then(|n| n.parent)
        .unwrap_or_else(|| doc.root())
}

/// A reference as it is to be stored by a feature in the container `home`. One
/// given without a point gets one from the model, which also checks that the
/// sub-shape exists, and its `node` becomes the feature that generated the
/// sub-shape, whichever feature's result it was picked on; so does every
/// reference of a list. Other arguments are returned unchanged.
pub(crate) fn complete(
    doc: &Document,
    home: NodeId,
    spec: &ParamSpec,
    value: &Json,
) -> Result<Json, SessionError> {
    match (spec.ty, value) {
        (ValueType::Edges | ValueType::Faces, Json::Array(list))
            if list.len() <= mf_feat::MAX_EDGES =>
        {
            every(doc, home, spec, list)
        }
        (ValueType::OtherThickness, Json::Array(groups)) if groups.len() <= mf_feat::MAX_EDGES => {
            let mut left = mf_feat::MAX_EDGES;
            let mut out = groups.clone();
            for group in &mut out {
                if let Some(Json::Array(faces)) = group.get("faces")
                    && faces.len() <= left
                {
                    left -= faces.len();
                    let full = every(doc, home, spec, faces)?;
                    group["faces"] = full;
                }
            }
            Ok(Json::Array(out))
        }
        (ValueType::Support | ValueType::Axis | ValueType::Direction, _) => {
            one(doc, home, spec, value)
        }
        _ => Ok(value.clone()),
    }
}

/// [`complete`] for every reference of a list.
fn every(
    doc: &Document,
    home: NodeId,
    spec: &ParamSpec,
    list: &[Json],
) -> Result<Json, SessionError> {
    list.iter()
        .map(|item| one(doc, home, spec, item))
        .collect::<Result<Vec<_>, _>>()
        .map(Json::Array)
}

/// [`complete`] for a single reference.
fn one(doc: &Document, home: NodeId, spec: &ParamSpec, value: &Json) -> Result<Json, SessionError> {
    let Some(object) = value.as_object() else {
        return Ok(value.clone());
    };
    let named = ["face", "edge", "vertex", "name"]
        .iter()
        .any(|k| object.contains_key(*k));
    if !named {
        return Ok(value.clone());
    }
    let bad = |e: Msg| failed(msg!("session.parameter", name = &spec.name, cause = e));
    let parsed = refs::parse_reference(value);
    // A reference that is complete but unreadable is reported by the schema.
    if parsed.is_err() && object.contains_key("point") {
        return Ok(value.clone());
    }
    let (node, name, point) = parsed.map_err(bad)?;
    let t = doc.tolerance();
    let tol = Tol {
        linear: t.linear,
        angular: t.angular,
    };
    let mut full = object.clone();
    if point.is_none() {
        let target = doc.get(node)?;
        let Some(FeatureOutput::Solid(body)) = doc.output_as::<FeatureOutput>(node) else {
            return Err(bad(msg!("session.no_solid", name = &target.name)));
        };
        let called = |id| doc.node(id).map(|n| n.name.clone());
        let point = refs::pick_point(body, &name, &tol).map_err(|e| {
            let cause = refs::named(&e, &called);
            bad(msg!(
                "session.on_target",
                name = &target.name,
                cause = cause
            ))
        })?;
        full.insert("point".to_owned(), json!(point));
    }
    if let Some(maker) = generator(doc, home, &name, &tol).filter(|&m| m != node) {
        // The name in full: its short form takes features from `node`.
        for short in ["face", "edge", "vertex"] {
            full.remove(short);
        }
        full.insert("name".to_owned(), json!(name));
        full.insert("node".to_owned(), json!(maker.0));
    }
    Ok(Json::Object(full))
}

/// The feature to record for a new reference to `name`: its maker. A feature
/// outside `home`'s body is looked up on the node the reference records, so
/// there the maker is taken only if its result has the sub-shape itself.
pub(crate) fn generator(
    doc: &Document,
    home: NodeId,
    name: &SubShapeName,
    tol: &Tol,
) -> Option<NodeId> {
    let maker = refs::maker(doc, name)?;
    let mut up = doc.node(maker).and_then(|n| n.parent);
    while let Some(id) = up {
        if id == home && doc.is_sequence(home) {
            return Some(maker);
        }
        up = doc.node(id).and_then(|n| n.parent);
    }
    let Some(FeatureOutput::Solid(body)) = doc.output_as::<FeatureOutput>(maker) else {
        return None;
    };
    matches!(
        NameIndex::new(body, tol).resolve(name),
        Resolution::Exact(_)
    )
    .then_some(maker)
}
