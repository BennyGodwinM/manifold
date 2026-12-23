#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use mf_session::{NodeId, Report, SceneSnapshot, Session, SessionOptions, TreeNode};
use serde_json::{Value, json};

pub fn session() -> Session {
    Session::default()
}

/// A session whose unsaved journals go to `dir`.
pub fn session_in(dir: &std::path::Path) -> Session {
    Session::new(SessionOptions {
        recovery_dir: dir.join("recovery"),
        ..SessionOptions::default()
    })
}

pub fn run(s: &mut Session, id: &str, args: Value) -> Report {
    match s.execute_json(id, &args) {
        Ok(r) => r,
        Err(e) => panic!("{id} {args}: {e}"),
    }
}

pub fn fail(s: &mut Session, id: &str, args: Value) -> String {
    match s.execute_json(id, &args) {
        Ok(r) => panic!("{id} {args} succeeded: {r:?}"),
        Err(e) => e.to_string(),
    }
}

pub fn node(s: &Session, name: &str) -> NodeId {
    s.active()
        .unwrap()
        .document()
        .nodes()
        .find(|n| n.name == name)
        .unwrap_or_else(|| panic!("no node {name}"))
        .id
}

pub fn insert(s: &mut Session, kind: &str, params: Value) -> Report {
    run(
        s,
        "feature.insert",
        json!({ "kind": kind, "params": params }),
    )
}

pub const PRIMITIVES: [(&str, &str); 6] = [
    ("prim.block", "Block.1"),
    ("prim.cylinder", "Cylinder.1"),
    ("prim.cone", "Cone.1"),
    ("prim.sphere", "Sphere.1"),
    ("prim.torus", "Torus.1"),
    ("prim.prism", "Prism.1"),
];

/// Parameters placing a primitive in the `i`th place of a row along x.
pub fn apart(i: usize) -> Value {
    json!({ "placement": at(SPACING * i as f64, 0.0, 0.0) })
}

/// Distance along x between the primitives of [`all_primitives`]; more than any
/// of them is wide, so that each stays a lump of its own.
pub const SPACING: f64 = 40.0;

/// A new part with one of each primitive, side by side: the block at the
/// origin, the others at steps of [`SPACING`] along x.
pub fn all_primitives(s: &mut Session) {
    run(s, "doc.new_part", json!({ "name": "All" }));
    for (i, (kind, _)) in PRIMITIVES.into_iter().enumerate() {
        let r = insert(s, kind, apart(i));
        assert!(r.errors.is_empty(), "{:?}", r.errors);
    }
}

/// Scene content without identities that depend on the session.
pub type Picture = (u64, String, [u64; 16], bool, Vec<Vec<u8>>);

pub fn picture(scene: &SceneSnapshot) -> Vec<Picture> {
    scene
        .instances
        .iter()
        .map(|i| {
            (
                i.node.0,
                i.shape.to_string(),
                i.transform.map(f64::to_bits),
                i.visible,
                scene.shapes[&i.shape]
                    .lods
                    .iter()
                    .map(|m| m.to_bytes())
                    .collect(),
            )
        })
        .collect()
}

pub fn find<'a>(tree: &'a TreeNode, name: &str) -> Option<&'a TreeNode> {
    if tree.label == name {
        return Some(tree);
    }
    tree.children.iter().find_map(|c| find(c, name))
}

/// A product with `parts` block definitions, returned by body id.
pub fn product_with_parts(s: &mut Session, parts: usize) -> Vec<NodeId> {
    run(s, "doc.new_product", json!({ "name": "Asm" }));
    let definitions = node(s, "Definitions");
    (0..parts)
        .map(|i| {
            let body = run(
                s,
                "feature.insert",
                json!({"kind": "part.body", "parent": definitions, "name": format!("Def.{i}")}),
            )
            .node
            .unwrap();
            run(
                s,
                "feature.insert",
                json!({"kind": "prim.block", "parent": body, "params": {"dx": 1 + i}}),
            );
            body
        })
        .collect()
}

pub fn at(x: f64, y: f64, z: f64) -> [f64; 16] {
    let mut m = [0.0; 16];
    for i in 0..4 {
        m[i * 5] = 1.0;
    }
    m[12] = x;
    m[13] = y;
    m[14] = z;
    m
}
