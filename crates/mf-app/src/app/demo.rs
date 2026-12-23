//! `--demo`: a part built with the same commands a user would use.

use mf_cmd::Args;
use serde_json::{Value, json};

use crate::defaults::demo as size;
use crate::script::Step;

fn step(id: &str, args: Value) -> Step {
    let args = match args {
        Value::Object(map) => map.into_iter().collect(),
        _ => Args::new(),
    };
    Step {
        id: id.to_owned(),
        args,
    }
}

/// A translation to grid place `n`, column-major.
fn place(n: usize) -> [f64; 16] {
    let mut m = mf_doc::IDENTITY;
    m[12] = (n % size::COLUMNS) as f64 * size::PITCH;
    m[13] = (n / size::COLUMNS) as f64 * size::PITCH;
    m
}

/// A new part with one of each primitive.
pub fn steps(name: &str) -> Vec<Step> {
    let [dx, dy, dz] = size::BLOCK;
    let [radius, height] = size::CYLINDER;
    let [bottom, top, tall] = size::CONE;
    let [ring, tube] = size::TORUS;
    let features = [
        ("prim.block", json!({"dx": dx, "dy": dy, "dz": dz})),
        ("prim.cylinder", json!({"radius": radius, "height": height})),
        (
            "prim.cone",
            json!({"bottom_radius": bottom, "top_radius": top, "height": tall}),
        ),
        ("prim.sphere", json!({"radius": size::SPHERE})),
        (
            "prim.torus",
            json!({"major_radius": ring, "minor_radius": tube}),
        ),
        (
            "prim.prism",
            json!({"profile": size::PRISM, "height": size::PRISM_HEIGHT}),
        ),
    ];
    let mut out = vec![step("doc.new_part", json!({"name": name}))];
    for (n, (kind, mut params)) in features.into_iter().enumerate() {
        params["placement"] = json!(place(n));
        out.push(step(
            "feature.insert",
            json!({"kind": kind, "params": params}),
        ));
    }
    out
}
