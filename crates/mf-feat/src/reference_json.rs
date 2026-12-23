//! The JSON form of a sub-shape reference, as commands take it.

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
pub fn parse_reference(json: &Json) -> Result<(NodeId, SubShapeName, Option<[f64; 3]>), String> {
    let object = json
        .as_object()
        .ok_or("a sub-shape reference is an object")?;
    let node = object
        .get("node")
        .and_then(Json::as_u64)
        .ok_or("a sub-shape reference needs a 'node' id")?;
    let mut name = None;
    let mut point = None;
    for (key, value) in object {
        let parsed = match key.as_str() {
            "node" => continue,
            "point" => {
                let p: [f64; 3] = serde_json::from_value(value.clone())
                    .map_err(|_| "'point' must be three numbers")?;
                if p.iter().any(|v| !v.is_finite()) {
                    return Err("'point' is not finite".into());
                }
                point = Some(p);
                continue;
            }
            "name" => serde_json::from_value(value.clone()).map_err(|e| format!("name: {e}"))?,
            "face" => SubShapeName::Face(
                serde_json::from_value(face(value, node)?).map_err(|e| format!("face: {e}"))?,
            ),
            "edge" => {
                let v = json!([faces(value, node)?, piece(value)]);
                SubShapeName::Edge(serde_json::from_value(v).map_err(|e| format!("edge: {e}"))?)
            }
            "vertex" => {
                let v = json!([faces(value, node)?, piece(value)]);
                SubShapeName::Vertex(serde_json::from_value(v).map_err(|e| format!("vertex: {e}"))?)
            }
            other => return Err(format!("unknown field '{other}' in a sub-shape reference")),
        };
        if name.replace(parsed).is_some() {
            return Err("give one of 'face', 'edge', 'vertex' or 'name'".into());
        }
    }
    let name = name.ok_or("give one of 'face', 'edge', 'vertex' or 'name'")?;
    Ok((NodeId(node), name, point))
}

fn piece(value: &Json) -> Json {
    value.get("piece").cloned().unwrap_or_else(|| json!(0))
}

/// The faces of an edge or vertex, sorted as their names require.
fn faces(value: &Json, node: u64) -> Result<Vec<Json>, String> {
    let list = value
        .get("faces")
        .and_then(Json::as_array)
        .filter(|a| a.len() <= 64)
        .ok_or("expected a list 'faces'")?;
    let mut names = list
        .iter()
        .map(|f| {
            serde_json::from_value::<mf_topo::FaceName>(face(f, node)?)
                .map_err(|e| format!("face: {e}"))
        })
        .collect::<Result<Vec<_>, String>>()?;
    names.sort_unstable();
    Ok(names.into_iter().map(|n| json!(n)).collect())
}

/// The stored form of a face name.
fn face(value: &Json, node: u64) -> Result<Json, String> {
    if value.is_array() {
        return Ok(value.clone());
    }
    let object = value.as_object().ok_or("a face is an object or a list")?;
    if let Some(k) = object.keys().find(|k| {
        !["feature", "role", "element", "piece", "instance", "pattern"].contains(&k.as_str())
    }) {
        return Err(format!("unknown field '{k}' in a face"));
    }
    let role = match object.get("role").and_then(Json::as_str) {
        Some("primitive") => 0,
        Some("start_cap") => 1,
        Some("end_cap") => 2,
        Some("side") => 3,
        Some("blend") => 4,
        Some("shell") => json!(mf_topo::Role::SHELL).as_u64().unwrap_or_default(),
        _ => return Err("role must be primitive, start_cap, end_cap, side, blend or shell".into()),
    };
    let number = |key: &str, default: u64| match object.get(key) {
        None => Ok(default),
        Some(v) => v.as_u64().ok_or(format!("'{key}' must be a whole number")),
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
        let wrong = "'instance' is [i, j]";
        let [i, j]: [u32; 2] = serde_json::from_value(at.clone()).map_err(|_| wrong)?;
        let pattern = number("pattern", node)?;
        name.push(json!(mf_topo::name::instance_marker(pattern, i, j)));
    } else if object.contains_key("pattern") {
        return Err("'pattern' goes with 'instance'".into());
    }
    Ok(Json::Array(name))
}
