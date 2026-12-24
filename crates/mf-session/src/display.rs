//! What each node shows, derived from the results of a rebuild.
//!
//! A body shows the solid of its result feature only. That solid is
//! tessellated once and divided by the feature that made each face, and every
//! share is shown by its feature, so that picking and highlighting work on
//! features. A solid feature outside a body shows its own solid.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use mf_doc::{Document, IN_WORK, Node, NodeId, NodeState, Output, ParamMap, Value};
use mf_feat::{
    FeatureOutput, FeatureRegistry, NodeDisplay, Produces, ShapeCache, ShapeKey, hash,
    node_fingerprint,
};
use mf_topo::Body;

use crate::document::Shown;

/// Whether two results are the same object.
fn same(a: Option<&Output>, b: Option<&Output>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => std::ptr::addr_eq(Arc::as_ptr(a), Arc::as_ptr(b)),
        (None, None) => true,
        _ => false,
    }
}

pub(crate) fn produces(features: &FeatureRegistry, node: &Node) -> Option<Produces> {
    features.schema(&node.kind).map(|s| s.produces)
}

pub(crate) fn is_body(features: &FeatureRegistry, node: &Node) -> bool {
    produces(features, node) == Some(Produces::Body)
}

/// The outermost body strictly above a node.
pub(crate) fn enclosing_body(
    doc: &Document,
    features: &FeatureRegistry,
    id: NodeId,
) -> Option<NodeId> {
    let mut found = None;
    let mut at = doc.node(id).and_then(|n| n.parent);
    while let Some(node) = at.and_then(|a| doc.node(a)) {
        if is_body(features, node) {
            found = Some(node.id);
        }
        at = node.parent;
    }
    found
}

/// Whether a node inside a body is hidden by itself or by a nested body. The
/// outermost body's own visibility is not counted.
pub(crate) fn hidden_in_body(doc: &Document, features: &FeatureRegistry, id: NodeId) -> bool {
    let Some(body) = enclosing_body(doc, features, id) else {
        return false;
    };
    let mut at = Some(id);
    while let Some(node) = at.filter(|&a| a != body).and_then(|a| doc.node(a)) {
        if !node.visible {
            return true;
        }
        at = node.parent;
    }
    false
}

/// Fingerprint of everything that decides a body's result: the in-work child
/// and the features below it, in order.
pub(crate) fn body_fingerprint(doc: &Document, body: NodeId) -> u128 {
    let tolerance = doc.tolerance();
    let Some(node) = doc.node(body) else { return 0 };
    let mut members: Vec<(u64, &str, &ParamMap, bool)> = Vec::new();
    let mut stack: Vec<NodeId> = node.children.iter().rev().copied().collect();
    let mut seen = std::collections::HashSet::from([body]);
    let mut outside = Vec::new();
    while let Some(id) = stack.pop() {
        if let Some(n) = doc.node(id)
            && seen.insert(id)
        {
            members.push((id.0, &n.kind, &n.params, n.is_suppressed()));
            stack.extend(n.children.iter().rev().copied());
            let refs = n.params.iter().filter(|&(name, _)| name != IN_WORK);
            outside.extend(refs.flat_map(|(_, p)| p.value.refs()).copied());
        }
    }
    // Sketches, planes and the like that features use from outside the body.
    while let Some(id) = outside.pop() {
        if let Some(n) = doc.node(id)
            && n.parent != Some(body)
            && seen.insert(id)
        {
            members.push((id.0, &n.kind, &n.params, n.is_suppressed()));
            outside.extend(n.params.iter().flat_map(|(_, p)| p.value.refs()).copied());
        }
    }
    hash::hash_json(&(
        tolerance.linear,
        tolerance.angular,
        node.params.value(IN_WORK),
        members,
    ))
    .unwrap_or_default()
}

fn solid_output(doc: &Document, id: NodeId) -> Option<(&Output, &Arc<Body>)> {
    let output = doc.output(id)?;
    match output.downcast_ref::<FeatureOutput>()? {
        FeatureOutput::Solid(body) => Some((output, body)),
        _ => None,
    }
}

/// The solid to draw for a body: its result, or, while a feature in it fails,
/// the solid after the last feature before the failure.
fn drawn<'a>(doc: &'a Document, body: &Node) -> Option<(&'a Output, &'a Arc<Body>)> {
    if !matches!(body.state, NodeState::Error(_)) {
        return solid_output(doc, body.id);
    }
    let end = match body.params.value(IN_WORK) {
        Some(Value::Ref(id)) => body.children.iter().position(|c| c == id),
        _ => None,
    }
    .map_or(body.children.len(), |at| at + 1);
    body.children[..end]
        .iter()
        .rev()
        .find_map(|&c| solid_output(doc, c))
}

/// A body's shares of its drawn solid, by feature node.
struct Split {
    source: Option<Output>,
    groups: Vec<(NodeId, ShapeKey)>,
    error: Option<String>,
}

fn split_body(doc: &Document, node: &Node, old: Option<&Shown>, cache: &mut ShapeCache) -> Split {
    let drawn = drawn(doc, node);
    let source = drawn.map(|(o, _)| o.clone());
    if let Some(old) = old
        && source.is_some()
        && same(old.source.as_ref(), source.as_ref())
        && old.groups.iter().all(|(_, k)| cache.get(*k).is_some())
    {
        return Split {
            source,
            groups: old.groups.clone(),
            error: None,
        };
    }
    let (groups, error) = match drawn.map(|(_, body)| cache.ensure_split(body)) {
        None => (Vec::new(), None),
        Some(Ok(parts)) => (
            parts.into_iter().map(|(f, k)| (NodeId(f), k)).collect(),
            None,
        ),
        Some(Err(e)) => (Vec::new(), Some(format!("{}: {e}", node.name))),
    };
    Split {
        source,
        groups,
        error,
    }
}

/// The outermost body a node is in, or is.
fn body_of(doc: &Document, features: &FeatureRegistry, id: NodeId) -> Option<NodeId> {
    enclosing_body(doc, features, id)
        .or_else(|| doc.node(id).filter(|n| is_body(features, n)).map(|n| n.id))
}

/// Every key a node shows.
fn keys_of(shown: Option<&Shown>) -> Vec<ShapeKey> {
    shown.map_or_else(Vec::new, |s| {
        let groups = s.groups.iter().map(|g| g.1);
        s.entry.keys.iter().copied().chain(groups).collect()
    })
}

/// Brings `shown`, what the nodes show, in line with the results of the last
/// rebuild for the `touched` nodes and the bodies holding them, tessellating
/// bodies that are new; `errors` follows the nodes whose entry has an error.
/// The cost is that of what was touched, not of the document. Returns whether
/// any node shows other shapes than before.
pub(crate) fn refresh(
    doc: &Document,
    features: &FeatureRegistry,
    cache: &mut ShapeCache,
    shown: &mut BTreeMap<NodeId, Shown>,
    errors: &mut BTreeSet<NodeId>,
    touched: &BTreeSet<NodeId>,
) -> bool {
    let tolerance = doc.tolerance();
    let tol = mf_math::Tol {
        linear: tolerance.linear,
        angular: tolerance.angular,
    };
    // A body is divided among its features, so it is looked at whole.
    let bodies_touched: BTreeSet<NodeId> = touched
        .iter()
        .filter_map(|&id| body_of(doc, features, id))
        .collect();
    let mut set = touched.clone();
    let mut stack: Vec<NodeId> = bodies_touched.iter().copied().collect();
    while let Some(id) = stack.pop() {
        set.insert(id);
        stack.extend(doc.node(id).into_iter().flat_map(|n| &n.children));
    }
    let before: Vec<Vec<ShapeKey>> = set.iter().map(|id| keys_of(shown.get(id))).collect();
    let mut splits: BTreeMap<NodeId, Split> = BTreeMap::new();
    for node in bodies_touched.iter().filter_map(|&id| doc.node(id)) {
        if !node.is_suppressed() {
            let split = split_body(doc, node, shown.get(&node.id), cache);
            splits.insert(node.id, split);
        }
    }
    let mut share: HashMap<NodeId, Vec<ShapeKey>> = HashMap::new();
    for &(node, key) in splits.values().flat_map(|s| &s.groups) {
        share.entry(node).or_default().push(key);
    }
    let mut fresh = Vec::new();
    let mut bodies = Vec::new();
    for &id in &set {
        let old = shown.remove(&id);
        let Some(node) = doc.node(id).filter(|n| !n.is_suppressed()) else {
            continue;
        };
        let fingerprint = || node_fingerprint(node, tolerance).unwrap_or_default();
        let error = match &node.state {
            NodeState::Error(e) => Some(e.clone()),
            _ => None,
        };
        if produces(features, node) == Some(Produces::Sketch) {
            let mut next = Shown {
                entry: NodeDisplay {
                    fingerprint: 0,
                    keys: Vec::new(),
                    error,
                },
                ..Shown::default()
            };
            let output = doc.output(node.id);
            if let Some(FeatureOutput::Sketch(sketch)) =
                output.and_then(|o| o.downcast_ref::<FeatureOutput>())
            {
                if let Some(s) = old
                    && same(s.source.as_ref(), output)
                {
                    shown.insert(node.id, s);
                    continue;
                }
                next.source = output.cloned();
                match cache.ensure_sketch(sketch, &tol) {
                    Ok(key) => next.entry.keys.extend(key),
                    Err(e) => next.entry.error = Some(format!("{}: {e}", node.name)),
                }
            }
            next.entry.fingerprint = fingerprint();
            shown.insert(node.id, next);
            continue;
        }
        let Some(kind) = produces(features, node) else {
            // A plug-in kind that is not loaded keeps its cached shapes.
            if let Some(s) = old
                && s.entry.fingerprint == fingerprint()
            {
                shown.insert(node.id, s);
            }
            continue;
        };
        let solid = matches!(kind, Produces::Solid | Produces::Body);
        if !solid && error.is_none() {
            continue;
        }
        let mut next = Shown {
            entry: NodeDisplay {
                fingerprint: 0,
                keys: Vec::new(),
                error,
            },
            ..Shown::default()
        };
        if kind == Produces::Body {
            // The fingerprint of a body covers its features; it is computed
            // when the file is written.
            if let Some(split) = splits.remove(&node.id) {
                next.entry.error = next.entry.error.or(split.error);
                next.source = split.source;
                next.groups = split.groups;
            }
        } else {
            next.entry.fingerprint = fingerprint();
            if enclosing_body(doc, features, node.id).is_some() {
                next.entry
                    .keys
                    .extend(share.get(&node.id).into_iter().flatten().copied());
            } else if kind == Produces::Solid {
                let output = doc.output(node.id);
                if let Some(s) = old
                    && output.is_some()
                    && same(s.source.as_ref(), output)
                {
                    shown.insert(node.id, s);
                    continue;
                }
                next.source = output.cloned();
                let solids = solid_output(doc, node.id).map(|(_, b)| b.clone());
                if let Some(body) = solids {
                    fresh.push(node.id);
                    bodies.push(body);
                }
            }
        }
        shown.insert(node.id, next);
    }
    for (id, key) in fresh.into_iter().zip(cache.ensure(&bodies)) {
        let Some(entry) = shown.get_mut(&id).map(|s| &mut s.entry) else {
            continue;
        };
        match key {
            Ok(key) => entry.keys.push(key),
            Err(e) => {
                let name = doc.node(id).map_or("", |n| n.name.as_str());
                entry.error = Some(format!("{name}: {e}"));
            }
        }
    }
    let mut changed = false;
    for (id, before) in set.iter().zip(before) {
        let now = shown.get(id);
        changed |= keys_of(now) != before;
        if now.is_some_and(|s| s.entry.error.is_some()) {
            errors.insert(*id);
        } else {
            errors.remove(id);
        }
    }
    changed
}

/// What every node of a rebuilt document shows.
pub(crate) fn shown_of(
    doc: &Document,
    features: &FeatureRegistry,
    cache: &mut ShapeCache,
) -> BTreeMap<NodeId, Shown> {
    let mut shown = BTreeMap::new();
    let all = doc.nodes().map(|n| n.id).collect();
    refresh(doc, features, cache, &mut shown, &mut BTreeSet::new(), &all);
    shown
}

/// Every solid result of a rebuilt document: the key of each node's solid,
/// and the solids by key. For measuring.
pub(crate) fn solids(
    doc: &Document,
    features: &FeatureRegistry,
    cache: &mut ShapeCache,
) -> (HashMap<NodeId, ShapeKey>, BTreeMap<ShapeKey, Arc<Body>>) {
    let mut keys = HashMap::new();
    let mut bodies = BTreeMap::new();
    for node in doc.nodes() {
        // A body whose feature fails still shows, and measures as, its last
        // good solid; without it, its features would be counted one by one.
        let found = if is_body(features, node) {
            drawn(doc, node)
        } else {
            solid_output(doc, node.id)
        };
        if let Some((_, body)) = found {
            match cache.key_of(body) {
                Ok(key) => {
                    keys.insert(node.id, key);
                    bodies.insert(key, body.clone());
                }
                Err(e) => log::warn!("'{}' cannot be measured: {e}", node.name),
            }
        }
    }
    (keys, bodies)
}
