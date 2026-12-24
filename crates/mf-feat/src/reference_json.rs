//! The JSON form of a sub-shape reference, as commands take it.

use mf_diag::{msg, msg::Msg};
use mf_doc::NodeId;
use mf_topo::SubShapeName;
use serde_json::{Value as Json, json};

/// Reads the JSON form of a reference:
/// `{"node": 7, "face": {"role": "end_cap", "element": 0, "piece": 0},
/// "point": [x, y, z]}`. `"edge"` (`{"faces": [face, face], "piece": 0}`) and
/// `"vertex"` (`{"faces": [...], "piece": 0}`) work alike, and `"name"` takes
/// the stored form. A face's `feature` defaults to `node`; the point may be
/// left out, to be filled in from the model.
///
/// # Errors
/// Anything else.
pub fn parse_reference(json: &Json) -> Result<(NodeId, SubShapeName, Option<[f64; 3]>), Msg> {
    let object = json
        .as_object()
        .ok_or_else(|| msg!("feat.reference.object"))?;
    let node = object
        .get("node")
        .and_then(Json::as_u64)
        .ok_or_else(|| msg!("feat.reference.node"))?;
    let mut name = None;
    let mut point = None;
    for (key, value) in object {
        let parsed = match key.as_str() {
            "node" => continue,
            "point" => {
                let p: [f64; 3] = serde_json::from_value(value.clone())
                    .map_err(|_| msg!("feat.reference.point"))?;
                if p.iter().any(|v| !v.is_finite()) {
                    return Err(msg!("feat.reference.point_finite"));
                }
                point = Some(p);
                continue;
            }
            "name" => serde_json::from_value(value.clone()).map_err(|e| unread("name", &e))?,
            "face" => SubShapeName::Face(
                serde_json::from_value(face(value, node)?).map_err(|e| unread("face", &e))?,
            ),
            "edge" => {
                let v = json!([faces(value, node)?, piece(value)]);
                SubShapeName::Edge(serde_json::from_value(v).map_err(|e| unread("edge", &e))?)
            }
            "vertex" => {
                let v = json!([faces(value, node)?, piece(value)]);
                SubShapeName::Vertex(serde_json::from_value(v).map_err(|e| unread("vertex", &e))?)
            }
            other => return Err(msg!("feat.reference.field", field = other)),
        };
        if name.replace(parsed).is_some() {
            return Err(msg!("feat.reference.one_of"));
        }
    }
    let name = name.ok_or_else(|| msg!("feat.reference.one_of"))?;
    Ok((NodeId(node), name, point))
}

fn unread(field: &'static str, error: &serde_json::Error) -> Msg {
    msg!(
        "feat.reference.parse",
        field = field,
        reason = error.to_string()
    )
}

/// Most faces that can meet in the name of an edge or vertex.
const MAX_NAME_FACES: usize = 64;

fn piece(value: &Json) -> Json {
    value.get("piece").cloned().unwrap_or_else(|| json!(0))
}

/// The faces of an edge or vertex, sorted as their names require.
fn faces(value: &Json, node: u64) -> Result<Vec<Json>, Msg> {
    let list = value
        .get("faces")
        .and_then(Json::as_array)
        .filter(|a| a.len() <= MAX_NAME_FACES)
        .ok_or_else(|| msg!("feat.reference.faces"))?;
    let mut names = list
        .iter()
        .map(|f| {
            serde_json::from_value::<mf_topo::FaceName>(face(f, node)?)
                .map_err(|e| unread("face", &e))
        })
        .collect::<Result<Vec<_>, Msg>>()?;
    names.sort_unstable();
    Ok(names.into_iter().map(|n| json!(n)).collect())
}

/// The stored form of a face name.
fn face(value: &Json, node: u64) -> Result<Json, Msg> {
    if value.is_array() {
        return Ok(value.clone());
    }
    let object = value
        .as_object()
        .ok_or_else(|| msg!("feat.reference.face_form"))?;
    if let Some(k) = object.keys().find(|k| {
        !["feature", "role", "element", "piece", "instance", "pattern"].contains(&k.as_str())
    }) {
        return Err(msg!("feat.reference.face_field", field = k));
    }
    let role = match object.get("role").and_then(Json::as_str) {
        Some("primitive") => 0,
        Some("start_cap") => 1,
        Some("end_cap") => 2,
        Some("side") => 3,
        Some("blend") => 4,
        Some("shell") => json!(mf_topo::Role::SHELL).as_u64().unwrap_or_default(),
        _ => return Err(msg!("feat.reference.role")),
    };
    let number = |key: &str, default: u64| match object.get(key) {
        None => Ok(default),
        Some(v) => v
            .as_u64()
            .ok_or_else(|| msg!("feat.reference.whole", name = key)),
    };
    let mut name = vec![
        json!(number("feature", node)?),
        json!(role),
        json!(number("element", 0)?),
        json!(number("piece", 0)?),
    ];
    // A face of a copy: `"instance": [i, j]` of the pattern or mirror
    // `"pattern"`, which defaults to `node`.
    if let Some(at) = object.get("instance") {
        let [i, j]: [u32; 2] =
            serde_json::from_value(at.clone()).map_err(|_| msg!("feat.reference.instance"))?;
        let pattern = number("pattern", node)?;
        name.push(json!(mf_topo::name::instance_marker(pattern, i, j)));
    } else if object.contains_key("pattern") {
        return Err(msg!("feat.reference.pattern"));
    }
    Ok(Json::Array(name))
}
