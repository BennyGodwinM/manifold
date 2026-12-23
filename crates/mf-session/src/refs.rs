//! Sub-shape references given as command arguments.

use mf_doc::Document;
use mf_feat::{FeatureOutput, ParamSpec, ValueType, refs};
use mf_math::Tol;
use serde_json::{Value as Json, json};

use crate::error::{SessionError, failed};

/// A reference given without a point gets one from the model, which also
/// checks that the sub-shape exists. Other arguments are returned unchanged.
pub(crate) fn complete(
    doc: &Document,
    spec: &ParamSpec,
    value: &Json,
) -> Result<Json, SessionError> {
    let referring = matches!(spec.ty, ValueType::Support | ValueType::Axis);
    let Some(object) = value.as_object() else {
        return Ok(value.clone());
    };
    let named = ["face", "edge", "vertex", "name"]
        .iter()
        .any(|k| object.contains_key(*k));
    if !referring || !named || object.contains_key("point") {
        return Ok(value.clone());
    }
    let bad = |e: String| failed(format!("parameter '{}': {e}", spec.name));
    let (node, name, _) = refs::parse_reference(value).map_err(bad)?;
    let target = doc.get(node)?;
    let Some(FeatureOutput::Solid(body)) = doc.output_as::<FeatureOutput>(node) else {
        return Err(bad(format!("'{}' has no solid", target.name)));
    };
    let t = doc.tolerance();
    let tol = Tol {
        linear: t.linear,
        angular: t.angular,
    };
    let point = refs::pick_point(body, &name, &tol)
        .map_err(|e| bad(format!("on '{}' {e}", target.name)))?;
    let mut full = object.clone();
    full.insert("point".to_owned(), json!(point));
    Ok(Json::Object(full))
}
