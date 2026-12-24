//! References to sub-shapes as parameter values, read from and written to
//! JSON.

use mf_diag::{msg, msg::Msg};
use mf_doc::{NodeId, SubList, SubRef, Value};
use serde_json::{Value as Json, json};

use crate::refs;

pub(super) fn reference_json(r: &SubRef) -> Json {
    json!({
        "node": r.node.0,
        "name": serde_json::from_str(&r.name).unwrap_or(Json::Null),
        "point": r.hint,
    })
}

/// Most edges one fillet or chamfer may list.
/// Most edge or face references one parameter takes; a guard against hostile
/// input, far above what a part holds.
pub const MAX_EDGES: usize = 2000;

/// A list of edge references from JSON.
pub(super) fn edge_list(json: &Json) -> Result<Value, Msg> {
    let list = json
        .as_array()
        .filter(|a| (1..=MAX_EDGES).contains(&a.len()))
        .ok_or_else(|| msg!("feat.expected.edge_list", limit = MAX_EDGES))?;
    let items = list
        .iter()
        .map(|item| listed(item, "edge"))
        .collect::<Result<Vec<_>, Msg>>()?;
    sub_list(items).map(Value::SubShapes)
}

/// A list of face references from JSON.
pub(super) fn face_list(json: &Json) -> Result<Value, Msg> {
    let list = json
        .as_array()
        .filter(|a| (1..=MAX_EDGES).contains(&a.len()))
        .ok_or_else(|| msg!("feat.expected.face_list", limit = MAX_EDGES))?;
    let items = list
        .iter()
        .map(|item| listed(item, "face"))
        .collect::<Result<Vec<_>, Msg>>()?;
    sub_list(items).map(Value::SubShapes)
}

/// `[{"faces": [reference, ...], "thickness": t}, ...]`.
pub(super) fn thickness_groups(json: &Json) -> Result<Value, Msg> {
    let wrong = || msg!("feat.expected.thickness_groups");
    let groups = json
        .as_array()
        .filter(|a| (1..=MAX_EDGES).contains(&a.len()))
        .ok_or_else(wrong)?;
    let (mut items, mut values) = (Vec::new(), Vec::new());
    for group in groups {
        let object = group.as_object().filter(|o| o.len() == 2);
        let faces = object.and_then(|o| o.get("faces")).and_then(Json::as_array);
        let value = object
            .and_then(|o| o.get("thickness"))
            .and_then(Json::as_f64)
            .filter(|v| v.is_finite());
        let (Some(faces), Some(value)) = (faces, value) else {
            return Err(wrong());
        };
        if faces.is_empty() || faces.len() > MAX_EDGES - items.len() {
            return Err(msg!("feat.expected.face_count", limit = MAX_EDGES));
        }
        for face in faces {
            items.push(listed(face, "face")?);
            values.push(value);
        }
    }
    let list = sub_list(items)?;
    Ok(Value::ValuedSubShapes { list, values })
}

/// The inverse of [`thickness_groups`]: neighbours of one value share a group.
pub(super) fn thickness_json(list: &SubList, values: &[f64]) -> Json {
    let mut groups: Vec<(f64, Vec<Json>)> = Vec::new();
    for (r, &value) in list.items().iter().zip(values) {
        match groups.last_mut() {
            Some((v, faces)) if v.to_bits() == value.to_bits() => faces.push(reference_json(r)),
            _ => groups.push((value, vec![reference_json(r)])),
        }
    }
    groups
        .into_iter()
        .map(|(value, faces)| json!({ "faces": faces, "thickness": value }))
        .collect()
}

/// One reference of a list, to a sub-shape of the wanted type.
fn listed(item: &Json, what: &str) -> Result<SubRef, Msg> {
    let (node, name, point) = refs::parse_reference(item)?;
    let right = match name {
        mf_topo::SubShapeName::Edge(_) => what == "edge",
        mf_topo::SubShapeName::Face(_) => what == "face",
        mf_topo::SubShapeName::Vertex(_) => false,
    };
    if !right {
        return Err(Msg::new(if what == "edge" {
            "feat.reference.every_edge"
        } else {
            "feat.reference.every_face"
        }));
    }
    Ok(SubRef {
        node,
        name: refs::name_text(&name)?,
        hint: point.ok_or_else(|| msg!("feat.reference.needs_point"))?,
    })
}

fn sub_list(items: Vec<SubRef>) -> Result<SubList, Msg> {
    SubList::try_from(items).map_err(|e| e.msg())
}

/// A sub-shape reference from JSON. The point is required here: only the
/// session can take it from the model.
pub(super) fn sub_shape(json: &Json) -> Result<Value, Msg> {
    let (node, name, point) = refs::parse_reference(json)?;
    Ok(Value::SubShape(SubRef {
        node,
        name: refs::name_text(&name)?,
        hint: point.ok_or_else(|| msg!("feat.reference.needs_point"))?,
    }))
}

pub(super) fn axis_value(json: &Json) -> Result<Value, Msg> {
    let entity = |v: &Json| {
        v.as_i64()
            .filter(|&v| v >= 0)
            .map(Value::Int)
            .ok_or_else(|| msg!("feat.expected.line"))
    };
    let Some(object) = json.as_object() else {
        return entity(json);
    };
    match (object.len(), object.get("entity"), object.get("node")) {
        (1, Some(e), None) => entity(e),
        (1, None, Some(n)) => n
            .as_u64()
            .map(|n| Value::Ref(NodeId(n)))
            .ok_or_else(|| msg!("feat.expected.node")),
        _ => sub_shape(json),
    }
}
