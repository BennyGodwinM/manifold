//! Flattening a document (and the files it references) into placed shapes.

mod external;

use mf_diag::msg;
use mf_diag::msg::{Arg, Msg};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use mf_cmd::value::parse_color;
use mf_doc::product::{DEFINITIONS_KIND, INSTANCE_KIND, PLACEMENT, compose};
use mf_doc::{
    Document, IDENTITY, Instance, Node, NodeId, SourceNode, Value, load_document,
    resolve_source_path,
};
use mf_feat::{
    DISP_TAG, DisplayCache, FeatureRegistry, NodeDisplay, Produces, ShapeCache, ShapeKey,
    lod_fingerprint, node_fingerprint,
};
use mf_topo::Body;

use crate::display;
use crate::options::SessionOptions;

/// One placed shape.
#[derive(Debug, Clone)]
pub(crate) struct Item {
    /// Occurrence of the enclosing instance; 0 for the document itself.
    pub(crate) occurrence: u64,
    /// Instance nodes from the outermost to the innermost.
    pub(crate) chain: Vec<NodeId>,
    /// Feature of this document; for external geometry the instance node.
    pub(crate) feature: NodeId,
    pub(crate) index: u32,
    pub(crate) shape: ShapeKey,
    pub(crate) parent_world: [f64; 16],
    /// Placement below the innermost instance.
    pub(crate) local: [f64; 16],
    pub(crate) world: [f64; 16],
    pub(crate) visible: bool,
    pub(crate) local_visible: bool,
    pub(crate) color: Option<[f32; 4]>,
}

/// A shape of a referenced file, in that file's coordinates.
#[derive(Debug, Clone)]
pub(crate) struct ExternalItem {
    pub(crate) shape: ShapeKey,
    pub(crate) world: [f64; 16],
    pub(crate) visible: bool,
    pub(crate) color: Option<[f32; 4]>,
    /// Nodes of that file containing the shape.
    ancestors: Vec<NodeId>,
}

/// A referenced file, flattened.
#[derive(Debug, Default)]
pub(crate) struct ExternalModel {
    /// What is drawn.
    pub(crate) items: Vec<ExternalItem>,
    /// The solids to measure; only when the file was asked to be built.
    pub(crate) units: Option<Vec<ExternalItem>>,
    /// Bodies of `units` by shape.
    pub(crate) bodies: BTreeMap<ShapeKey, Arc<Body>>,
    pub(crate) errors: Vec<Msg>,
}

/// The result of flattening.
#[derive(Debug, Default)]
pub(crate) struct Flat {
    pub(crate) items: Vec<Item>,
    /// Instance nodes that enclose other occurrences.
    pub(crate) enclosing: HashSet<NodeId>,
    /// Problems by instance node (or root).
    pub(crate) errors: BTreeMap<NodeId, Msg>,
    /// Steps the walk over the occurrences took.
    pub(crate) steps: usize,
}

/// State shared by the flattening of a document and its references.
pub(crate) struct Loader<'a> {
    pub(crate) features: &'a FeatureRegistry,
    pub(crate) options: &'a SessionOptions,
    pub(crate) cache: &'a mut ShapeCache,
    pub(crate) externals: &'a mut BTreeMap<PathBuf, Result<Arc<ExternalModel>, Msg>>,
    /// Build referenced files so that bodies are available.
    pub(crate) need_bodies: bool,
    /// Flatten into solids to measure rather than shapes to draw: whole
    /// results, hidden features included.
    pub(crate) units: bool,
    pub(crate) stack: Vec<PathBuf>,
}

/// A colour given on a node.
pub(crate) fn node_color(node: &Node) -> Option<[f32; 4]> {
    match node.params.value("color") {
        Some(Value::Text(t)) => parse_color(t).map(|c| c.map(|c| f32::from(c) / 255.0)),
        _ => None,
    }
}

pub(crate) fn placement_of(node: &Node) -> [f64; 16] {
    match node.params.value(PLACEMENT) {
        Some(Value::Transform(m)) => *m,
        _ => IDENTITY,
    }
}

/// Shown features of a subtree, not entering definitions or instances below
/// `start`, with their visibility relative to it. With `outermost`, nothing
/// below a shown node is listed.
pub(crate) fn features_under(
    doc: &Document,
    shown: &dyn Fn(NodeId) -> bool,
    start: NodeId,
    outermost: bool,
) -> Vec<(NodeId, bool)> {
    let mut out = Vec::new();
    let mut stack = vec![(start, true)];
    while let Some((id, above)) = stack.pop() {
        let Some(node) = doc.node(id) else { continue };
        let skip = node.is_suppressed()
            || (id != start && (node.kind == DEFINITIONS_KIND || node.kind == INSTANCE_KIND));
        if skip {
            continue;
        }
        let visible = above && node.visible;
        if shown(id) {
            out.push((id, visible));
            if outermost {
                continue;
            }
        }
        stack.extend(node.children.iter().rev().map(|&c| (c, visible)));
    }
    out
}

impl Loader<'_> {
    /// The features below `start` to list, with their visibility. A hidden
    /// feature of a body contributes nothing to what is drawn.
    fn listed(
        &self,
        doc: &Document,
        has: &dyn Fn(NodeId) -> bool,
        start: NodeId,
    ) -> Vec<(NodeId, bool)> {
        let mut out = features_under(doc, has, start, self.units);
        if !self.units {
            out.retain(|&(id, _)| !display::hidden_in_body(doc, self.features, id));
        }
        out
    }

    /// Flattens `doc`, whose node shapes are `keys`, resolving references
    /// from `folder`. `occurrence` numbers an instance within its parent.
    pub(crate) fn flatten(
        &mut self,
        doc: &Document,
        keys: &dyn Fn(NodeId) -> Vec<ShapeKey>,
        folder: Option<&Path>,
        occurrence: &mut dyn FnMut(u64, NodeId) -> u64,
    ) -> Flat {
        let mut flat = Flat::default();
        let has = |id| !keys(id).is_empty();
        for (feature, visible) in self.listed(doc, &has, doc.root()) {
            let color = doc.node(feature).and_then(node_color);
            for (index, shape) in keys(feature).into_iter().enumerate() {
                flat.items.push(Item {
                    occurrence: 0,
                    chain: Vec::new(),
                    feature,
                    index: u32::try_from(index).unwrap_or(u32::MAX),
                    shape,
                    parent_world: IDENTITY,
                    local: IDENTITY,
                    world: IDENTITY,
                    visible,
                    local_visible: visible,
                    color,
                });
            }
        }
        let mut definitions: HashMap<NodeId, Vec<(NodeId, bool)>> = HashMap::new();
        // Occurrence number, world transform and chain of every instance seen.
        let mut seen: Vec<(u64, [f64; 16], Vec<NodeId>)> = Vec::new();
        let range = self.features.modelling_range();
        let mut walk = doc.instances().with_limit(self.options.max_instances);
        for instance in &mut walk {
            let instance = match instance {
                Ok(i) => i,
                Err(e) => {
                    flat.errors.insert(doc.root(), e.msg());
                    break;
                }
            };
            let Instance {
                node,
                world,
                parent,
                visible,
                source,
                ..
            } = instance;
            let (above, parent_world, mut chain) = match parent.and_then(|p| seen.get(p)) {
                Some((occurrence, world, chain)) => {
                    flat.enclosing.extend(chain.last().copied());
                    (*occurrence, *world, chain.clone())
                }
                None => (0, IDENTITY, Vec::new()),
            };
            let own = occurrence(above, node.id);
            chain.push(node.id);
            seen.push((own, world, chain.clone()));
            if let Some(message) = out_of_range(node, &world, range) {
                flat.errors.insert(node.id, message);
                continue;
            }
            let base = Item {
                occurrence: own,
                chain,
                feature: node.id,
                index: 0,
                shape: ShapeKey(0),
                parent_world,
                local: IDENTITY,
                world,
                visible,
                local_visible: true,
                color: node_color(node),
            };
            if source.path.is_empty() {
                let target = match source.node {
                    Some(SourceNode::Embedded(id)) => Some(id),
                    _ => None,
                };
                self.embedded(doc, keys, target, &base, &mut definitions, &mut flat);
            } else {
                let external = match folder {
                    Some(folder) => self.external(folder, source.path),
                    None => Err(msg!("session.external.save_first")),
                };
                let external = match external {
                    Ok(e) => e,
                    Err(e) => {
                        flat.errors.insert(node.id, at_node(&node.name, e));
                        continue;
                    }
                };
                if let Some(e) = external.errors.first() {
                    flat.errors.insert(node.id, at_node(&node.name, e.clone()));
                }
                let root = NodeId(1);
                let wanted = match source.node {
                    Some(SourceNode::External(n)) if NodeId(n) != root => Some(NodeId(n)),
                    _ => None,
                };
                let items = if self.units {
                    external.units.as_deref().unwrap_or_default()
                } else {
                    &external.items
                };
                let matching = items
                    .iter()
                    .filter(|i| wanted.is_none_or(|w| i.ancestors.contains(&w)));
                for (index, item) in matching.enumerate() {
                    flat.items.push(Item {
                        index: u32::try_from(index).unwrap_or(u32::MAX),
                        shape: item.shape,
                        local: item.world,
                        world: compose(&world, &item.world),
                        visible: visible && item.visible,
                        local_visible: item.visible,
                        color: base.color.or(item.color),
                        ..base.clone()
                    });
                }
            }
            if flat.items.len() > self.options.max_instances {
                let limit = self.options.max_instances;
                let message = msg!("session.instance.too_many", limit = limit);
                flat.errors.insert(doc.root(), message);
                break;
            }
        }
        flat.steps = walk.steps();
        flat
    }

    /// The shapes of one occurrence, `base`, of the definition `target`.
    fn embedded(
        &mut self,
        doc: &Document,
        keys: &dyn Fn(NodeId) -> Vec<ShapeKey>,
        mut target: Option<NodeId>,
        base: &Item,
        definitions: &mut HashMap<NodeId, Vec<(NodeId, bool)>>,
        flat: &mut Flat,
    ) {
        if target.and_then(|t| doc.node(t)).is_none() {
            let name = doc.node(base.feature).map_or("", |n| n.name.as_str());
            let message = msg!("session.instance.no_definition", node = name);
            flat.errors.insert(base.feature, message);
        }
        let has = |id| !keys(id).is_empty();
        let mut visited = HashSet::new();
        while let Some(id) = target.filter(|&id| visited.insert(id)) {
            let features = definitions
                .entry(id)
                .or_insert_with(|| self.listed(doc, &has, id));
            for &(feature, local_visible) in features.iter() {
                let color = doc.node(feature).and_then(node_color).or(base.color);
                for (index, shape) in keys(feature).into_iter().enumerate() {
                    flat.items.push(Item {
                        feature,
                        index: u32::try_from(index).unwrap_or(u32::MAX),
                        shape,
                        visible: base.visible && local_visible,
                        local_visible,
                        color,
                        ..base.clone()
                    });
                }
            }
            let next = doc.node(id).filter(|n| n.kind == INSTANCE_KIND);
            target = match next.map(|n| n.params.value(mf_doc::product::SOURCE_NODE)) {
                Some(Some(Value::Ref(next))) => Some(*next),
                _ => None,
            };
        }
    }

    /// What [`Loader::flatten`] finds for `node`, an instance just added at
    /// the end of the product whose embedded definition holds no instances.
    pub(crate) fn appended(
        &mut self,
        doc: &Document,
        keys: &dyn Fn(NodeId) -> Vec<ShapeKey>,
        node: &Node,
        occurrence: &mut dyn FnMut(u64, NodeId) -> u64,
    ) -> Flat {
        let mut flat = Flat::default();
        let world = compose(&IDENTITY, &placement_of(node));
        let base = Item {
            occurrence: occurrence(0, node.id),
            chain: vec![node.id],
            feature: node.id,
            index: 0,
            shape: ShapeKey(0),
            parent_world: IDENTITY,
            local: IDENTITY,
            world,
            visible: node.visible,
            local_visible: true,
            color: node_color(node),
        };
        if let Some(message) = out_of_range(node, &world, self.features.modelling_range()) {
            flat.errors.insert(node.id, message);
            return flat;
        }
        let target = match node.params.value(mf_doc::product::SOURCE_NODE) {
            Some(Value::Ref(id)) => Some(*id),
            _ => None,
        };
        self.embedded(doc, keys, target, &base, &mut HashMap::new(), &mut flat);
        flat
    }
}

/// The error of an instance placed outside the modelling range.
fn out_of_range(node: &Node, world: &[f64; 16], range: f64) -> Option<Msg> {
    let reach = world[12..15].iter().fold(0.0_f64, |m, v| m.max(v.abs()));
    (reach > range).then(|| {
        let range = Arg::Length(range);
        at_node(
            &node.name,
            msg!("session.instance.out_of_range", range = range),
        )
    })
}

fn at_node(name: &str, cause: Msg) -> Msg {
    msg!("feat.at_node", node = name, cause = cause)
}

/// The items of a flattened referenced file, with the nodes containing each.
fn external_items(doc: &Document, items: &[Item]) -> Vec<ExternalItem> {
    items
        .iter()
        .map(|item| {
            let mut ancestors = item.chain.clone();
            for &from in item.chain.iter().chain(std::iter::once(&item.feature)) {
                let mut at = Some(from);
                while let Some(id) = at {
                    ancestors.push(id);
                    at = doc.node(id).and_then(|n| n.parent);
                }
            }
            ExternalItem {
                shape: item.shape,
                world: item.world,
                visible: item.visible,
                color: item.color,
                ancestors,
            }
        })
        .collect()
}

/// Whether a display cache matches the document and the current settings.
pub(crate) fn is_fresh(
    doc: &Document,
    features: &FeatureRegistry,
    cache: &ShapeCache,
    display: &DisplayCache,
) -> bool {
    lod_fingerprint(cache.lods()).is_ok_and(|f| f == display.lod_fingerprint)
        && doc.nodes().all(|node| {
            let kind = display::produces(features, node);
            if node.is_suppressed() {
                return true;
            }
            let entry = display.nodes.get(&node.id);
            match kind {
                Some(Produces::Solid) => entry.is_some_and(|entry| {
                    node_fingerprint(node, doc.tolerance()).is_ok_and(|f| f == entry.fingerprint)
                }),
                // Caches written before schema 3 have no entry for a body:
                // its shapes then follow from its features alone.
                Some(Produces::Body) => entry.is_none_or(|entry| {
                    entry.fingerprint == display::body_fingerprint(doc, node.id)
                }),
                _ => true,
            }
        })
}
