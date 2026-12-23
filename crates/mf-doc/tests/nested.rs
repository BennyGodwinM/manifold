//! Shared sub-assemblies and source path safety.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use mf_doc::product::{DEFINITIONS_KIND, translation};
use mf_doc::*;
use std::path::Path;
use std::time::Instant;

fn product() -> (Document, NodeId) {
    let mut d = Document::new(DocKind::Product, "asm");
    let root = d.root();
    let defs = d
        .transact("defs", |tx| {
            tx.add(root, NodeSpec::new(DEFINITIONS_KIND, "defs"))
        })
        .unwrap();
    (d, defs)
}

fn use_of(tx: &mut Transaction<'_>, parent: NodeId, def: NodeId, x: f64) -> Result<NodeId> {
    let at = translation(x, 0.0, 0.0);
    tx.add_instance(parent, "use", "", SourceNode::Embedded(def), at)
}

/// `levels` definitions, each using the previous one `fan` times; the lowest
/// holds `fan` external parts. Returns the top definition.
fn tower(d: &mut Document, defs: NodeId, levels: usize, fan: usize) -> NodeId {
    d.transact("tower", |tx| {
        let mut below = None;
        let mut step = 1.0;
        let mut top = defs;
        for level in 0..levels {
            top = tx.add(defs, NodeSpec::new("assembly", format!("L{level}")))?;
            for i in 0..fan {
                let x = step * i as f64;
                match below {
                    Some(b) => use_of(tx, top, b, x)?,
                    None => tx.add_instance(
                        top,
                        "part",
                        "parts/p.mfd",
                        SourceNode::External(2),
                        translation(x, 0.0, 0.0),
                    )?,
                };
            }
            below = Some(top);
            step *= fan as f64;
        }
        Ok(top)
    })
    .unwrap()
}

fn leaves(d: &Document) -> Vec<Instance<'_>> {
    let all: Vec<_> = d.instances().collect::<Result<_>>().unwrap();
    all.into_iter()
        .filter(|i| !i.source.path.is_empty())
        .collect()
}

#[test]
fn definitions_are_only_seen_through_their_users() {
    let (mut d, defs) = product();
    tower(&mut d, defs, 2, 3);
    assert_eq!(d.instance_count().unwrap(), 0);
}

#[test]
fn twelve_levels_accumulate_transforms() {
    let (mut d, defs) = product();
    let top = tower(&mut d, defs, 12, 1);
    let root = d.root();
    d.transact("root", |tx| use_of(tx, root, top, 100.0))
        .unwrap();
    let all: Vec<_> = d.instances().collect::<Result<_>>().unwrap();
    assert_eq!(all.len(), 13);
    assert_eq!(all[12].depth, 12);
    assert_eq!(all[12].world[12], 100.0);
    let mut chain = 0;
    let mut at = all[12].parent;
    while let Some(i) = at {
        chain += 1;
        at = all[i].parent;
    }
    assert_eq!(chain, 12);
}

#[test]
fn transforms_add_up_at_every_level() {
    let (mut d, defs) = product();
    let top = tower(&mut d, defs, 12, 2);
    let root = d.root();
    d.transact("root", |tx| use_of(tx, root, top, 0.0)).unwrap();
    // Each level contributes one binary digit of x.
    let mut xs: Vec<f64> = leaves(&d).iter().map(|i| i.world[12]).collect();
    xs.sort_by(f64::total_cmp);
    assert_eq!(xs.len(), 4096);
    assert!(xs.iter().enumerate().all(|(i, &x)| x == i as f64));
}

#[test]
fn ten_thousand_leaves_from_four_definitions() {
    let (mut d, defs) = product();
    let top = tower(&mut d, defs, 4, 10);
    let root = d.root();
    d.transact("root", |tx| use_of(tx, root, top, 0.5)).unwrap();
    let t = Instant::now();
    let found = leaves(&d);
    let time = t.elapsed();
    println!("expand 10000 shared leaves: {time:?}");
    assert!(time.as_secs_f64() < 1.0);
    let mut xs: Vec<f64> = found.iter().map(|i| i.world[12]).collect();
    xs.sort_by(f64::total_cmp);
    assert_eq!(xs.len(), 10_000);
    assert!(xs.iter().enumerate().all(|(i, &x)| x == i as f64 + 0.5));
    assert!(d.len() < 60);
}

#[test]
fn self_containing_definitions_are_errors() {
    let (mut d, defs) = product();
    let (a, b) = d
        .transact("defs", |tx| {
            let a = tx.add(defs, NodeSpec::new("assembly", "a"))?;
            let b = tx.add(defs, NodeSpec::new("assembly", "b"))?;
            Ok((a, b))
        })
        .unwrap();
    let root = d.root();
    d.transact("use", |tx| use_of(tx, root, a, 0.0)).unwrap();
    d.transact("direct", |tx| use_of(tx, a, a, 0.0)).unwrap();
    assert!(matches!(
        d.instance_count(),
        Err(DocError::InstanceCycle { definition, .. }) if definition == a
    ));
    d.undo();
    assert_eq!(d.instance_count().unwrap(), 1);
    d.transact("indirect", |tx| {
        use_of(tx, a, b, 0.0)?;
        use_of(tx, b, a, 0.0)
    })
    .unwrap();
    assert!(matches!(
        d.instance_count(),
        Err(DocError::InstanceCycle { .. })
    ));
    // The iterator stops after the error.
    let results: Vec<_> = d.instances().collect();
    assert_eq!(results.iter().filter(|r| r.is_err()).count(), 1);
    assert!(results.last().unwrap().is_err());
}

#[test]
fn instance_of_its_own_ancestor_is_an_error() {
    let (mut d, _) = product();
    let root = d.root();
    d.transact("ancestor", |tx| {
        let g = tx.add(root, NodeSpec::new("assembly", "g"))?;
        use_of(tx, g, g, 0.0)
    })
    .unwrap();
    assert!(matches!(
        d.instance_count(),
        Err(DocError::InstanceCycle { .. })
    ));
}

#[test]
fn sibling_reuse_is_not_a_cycle() {
    let (mut d, defs) = product();
    let top = tower(&mut d, defs, 2, 2);
    let root = d.root();
    d.transact("root", |tx| {
        let outer = use_of(tx, root, top, 0.0)?;
        use_of(tx, outer, top, 0.0)?;
        use_of(tx, root, top, 0.0)
    })
    .unwrap();
    assert_eq!(leaves(&d).len(), 12);
}

#[test]
fn an_instance_of_an_instance_expands_its_definition() {
    let (mut d, defs) = product();
    let top = tower(&mut d, defs, 1, 3);
    let root = d.root();
    d.transact("alias", |tx| {
        let alias = use_of(tx, defs, top, 5.0)?;
        use_of(tx, root, alias, 1.0)
    })
    .unwrap();
    let xs: Vec<f64> = leaves(&d).iter().map(|i| i.world[12]).collect();
    assert_eq!(xs, [1.0, 2.0, 3.0]);
}

#[test]
fn suppressed_definition_is_empty() {
    let (mut d, defs) = product();
    let top = tower(&mut d, defs, 1, 3);
    let root = d.root();
    d.transact("use", |tx| {
        use_of(tx, root, top, 0.0)?;
        tx.set_suppressed(top, true)
    })
    .unwrap();
    assert_eq!(d.instance_count().unwrap(), 1);
}

#[test]
fn exponential_structures_hit_the_limit() {
    let (mut d, defs) = product();
    let top = tower(&mut d, defs, 40, 2);
    let root = d.root();
    d.transact("root", |tx| use_of(tx, root, top, 0.0)).unwrap();
    let last = d.instances().with_limit(1000).last().unwrap();
    assert!(matches!(
        last,
        Err(DocError::TooManyInstances { limit: 1000 })
    ));
}

#[test]
fn safe_source_paths() {
    for p in [
        "",
        "a.mfd",
        "sub/a.mfd",
        "sub\\a.mfd",
        "./a.mfd",
        "a/../b.mfd",
        "a/b/../../c.mfd",
        "..a/b..c.mfd",
        "console.mfd",
    ] {
        assert!(validate_source_path(p).is_ok(), "{p}");
    }
    assert_eq!(
        resolve_source_path(Path::new("dir"), "a/../b/./c.mfd").unwrap(),
        Path::new("dir").join("b").join("c.mfd")
    );
}

#[test]
fn unsafe_source_paths_are_rejected() {
    let cases = [
        "/etc/passwd",
        "\\windows\\x",
        "C:\\x.mfd",
        "c:x.mfd",
        "\\\\server\\share\\x",
        "//server/share",
        "..",
        "../x.mfd",
        "..\\x.mfd",
        "a/../../x.mfd",
        "a/..\\..\\x",
        ".. /x",
        "a/...",
        "NUL",
        "dir/com1.mfd",
        "a\0b",
        "x.mfd:stream",
        "a/..",
    ];
    for p in cases {
        assert!(
            matches!(validate_source_path(p), Err(DocError::UnsafePath { .. })),
            "{p:?}"
        );
        assert!(resolve_source_path(Path::new("dir"), p).is_err());
    }
}

#[test]
fn unsafe_paths_cannot_enter_a_document() {
    let (mut d, _) = product();
    let root = d.root();
    let r = d.transact("i", |tx| {
        tx.add_instance(root, "x", "../x.mfd", SourceNode::External(1), IDENTITY)
    });
    assert!(matches!(r, Err(DocError::UnsafePath { .. })));
    let id = d
        .transact("i", |tx| {
            tx.add_instance(root, "x", "x.mfd", SourceNode::External(1), IDENTITY)
        })
        .unwrap();
    let r = d.transact("p", |tx| {
        tx.set_param(id, "source", Value::Text("/x".into()))
    });
    assert!(matches!(r, Err(DocError::UnsafePath { node: Some(n), .. }) if n == id));
    assert!(r.unwrap_err().to_string().contains(&id.to_string()));
}

#[test]
fn unsafe_paths_in_files_are_refused() {
    let (mut d, _) = product();
    let root = d.root();
    d.transact("i", |tx| {
        tx.add_instance(root, "x", "ok/x.mfd", SourceNode::External(1), IDENTITY)
    })
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.mfd");
    save_document(&path, &d, &[]).unwrap();
    let mut c = Container::open(&path).unwrap();
    let tree = String::from_utf8(c.sections[1].data().unwrap()).unwrap();
    let tree = tree.replace("ok/x.mfd", "../x.mfd");
    c.sections[1] = Section::new(*b"TREE", Codec::Lz4, tree.as_bytes());
    c.save(&path).unwrap();
    assert!(matches!(
        load_document(&path),
        Err(DocError::UnsafePath { .. })
    ));
}
