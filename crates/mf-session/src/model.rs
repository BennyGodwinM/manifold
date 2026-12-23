//! Flattening a document (and the files it references) into placed shapes.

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
    pub(crate) items: Vec<ExternalItem>,
    /// Bodies by shape, when the file had to be or was asked to be built.
    pub(crate) bodies: BTreeMap<ShapeKey, Arc<Body>>,
    pub(crate) errors: Vec<String>,
}

/// The result of flattening.
#[derive(Debug, Default)]
pub(crate) struct Flat {
    pub(crate) items: Vec<Item>,
    /// Instance nodes that enclose other occurrences.
    pub(crate) enclosing: HashSet<NodeId>,
    /// Problems by instance node (or root).
    pub(crate) errors: BTreeMap<NodeId, String>,
}

/// State shared by the flattening of a document and its references.
pub(crate) struct Loader<'a> {
    pub(crate) features: &'a FeatureRegistry,
    pub(crate) options: &'a SessionOptions,
    pub(crate) cache: &'a mut ShapeCache,
    pub(crate) externals: &'a mut BTreeMap<PathBuf, Result<Arc<ExternalModel>, String>>,
    /// Build referenced files so that bodies are available.
    pub(crate) need_bodies: bool,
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
/// `start`, with their visibility relative to it.
pub(crate) fn features_under(
    doc: &Document,
    shown: &dyn Fn(NodeId) -> bool,
    start: NodeId,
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
        }
        stack.extend(node.children.iter().rev().map(|&c| (c, visible)));
    }
    out
}

impl Loader<'_> {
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
        for (feature, visible) in features_under(doc, &has, doc.root()) {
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
        for instance in doc.instances().with_limit(self.options.max_instances) {
            let instance = match instance {
                Ok(i) => i,
                Err(e) => {
                    flat.errors.insert(doc.root(), e.to_string());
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
                let mut target = match source.node {
                    Some(SourceNode::Embedded(id)) => Some(id),
                    _ => None,
                };
                if target.and_then(|t| doc.node(t)).is_none() {
                    let message = format!("{}: its definition does not exist", node.name);
                    flat.errors.insert(node.id, message);
                }
                let mut visited = HashSet::new();
                while let Some(id) = target.filter(|&id| visited.insert(id)) {
                    let features = definitions
                        .entry(id)
                        .or_insert_with(|| features_under(doc, &has, id));
                    for &(feature, local_visible) in features.iter() {
                        let color = doc.node(feature).and_then(node_color).or(base.color);
                        for (index, shape) in keys(feature).into_iter().enumerate() {
                            flat.items.push(Item {
                                feature,
                                index: u32::try_from(index).unwrap_or(u32::MAX),
                                shape,
                                visible: visible && local_visible,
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
            } else {
                let external = match folder {
                    Some(folder) => self.external(folder, source.path),
                    None => Err("save the product before using referenced files".to_owned()),
                };
                let external = match external {
                    Ok(e) => e,
                    Err(e) => {
                        flat.errors.insert(node.id, format!("{}: {e}", node.name));
                        continue;
                    }
                };
                if let Some(e) = external.errors.first() {
                    flat.errors.insert(node.id, format!("{}: {e}", node.name));
                }
                let root = NodeId(1);
                let wanted = match source.node {
                    Some(SourceNode::External(n)) if NodeId(n) != root => Some(NodeId(n)),
                    _ => None,
                };
                let matching = external
                    .items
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
                let message = format!("more than {} shapes", self.options.max_instances);
                flat.errors.insert(doc.root(), message);
                break;
            }
        }
        flat
    }

    /// The model of a referenced file, loaded once.
    pub(crate) fn external(
        &mut self,
        folder: &Path,
        relative: &str,
    ) -> Result<Arc<ExternalModel>, String> {
        let path = resolve_source_path(folder, relative).map_err(|e| e.to_string())?;
        if let Some(known) = self.externals.get(&path) {
            let usable = !self.need_bodies
                || known
                    .as_ref()
                    .is_ok_and(|m| m.items.iter().all(|i| m.bodies.contains_key(&i.shape)));
            if usable {
                return known.clone();
            }
        }
        if self.stack.contains(&path) {
            return Err(format!("'{relative}' references itself"));
        }
        if self.stack.len() >= self.options.max_link_depth {
            return Err(format!("'{relative}': references are nested too deeply"));
        }
        self.stack.push(path.clone());
        let result = self.load(&path, relative).map(Arc::new);
        self.stack.pop();
        self.externals.insert(path, result.clone());
        result
    }

    fn load(&mut self, path: &Path, relative: &str) -> Result<ExternalModel, String> {
        if !path.is_file() {
            return Err(format!("referenced file '{relative}' is missing"));
        }
        let loaded = load_document(path).map_err(|e| format!("cannot open '{relative}': {e}"))?;
        let mut doc = loaded.document;
        let cached = loaded
            .extra_sections
            .iter()
            .find(|s| s.tag() == DISP_TAG)
            .and_then(|s| DisplayCache::from_section(s).ok())
            .filter(|c| !self.need_bodies && is_fresh(&doc, self.features, self.cache, c));
        let mut bodies = BTreeMap::new();
        let shown: BTreeMap<NodeId, NodeDisplay> = match cached {
            Some(cache) => {
                for (key, meshes) in cache.shapes {
                    self.cache.insert(key, meshes);
                }
                cache.nodes
            }
            None => {
                doc.rebuild(&self.features.evaluators(doc.tolerance()));
                let mut shown = BTreeMap::new();
                for node in doc.nodes() {
                    let solid = self
                        .features
                        .schema(&node.kind)
                        .is_some_and(|s| s.produces == Produces::Solid);
                    let Some(output) = doc
                        .output_as::<mf_feat::FeatureOutput>(node.id)
                        .filter(|_| solid)
                    else {
                        continue;
                    };
                    let mut entry = NodeDisplay::default();
                    for (body, key) in output
                        .solids()
                        .iter()
                        .zip(self.cache.ensure(output.solids()))
                    {
                        if let Ok(key) = key {
                            bodies.insert(key, body.clone());
                            entry.keys.push(key);
                        }
                    }
                    shown.insert(node.id, entry);
                }
                shown
            }
        };
        let keys = |id| shown.get(&id).map(|s| s.keys.clone()).unwrap_or_default();
        let mut next = 0;
        let flat = self.flatten(&doc, &keys, path.parent(), &mut |_, _| {
            next += 1;
            next
        });
        for item in &flat.items {
            // Bodies of files nested below this one.
            if !bodies.contains_key(&item.shape)
                && let Some(body) = self
                    .externals
                    .values()
                    .flatten()
                    .find_map(|m| m.bodies.get(&item.shape))
            {
                bodies.insert(item.shape, body.clone());
            }
        }
        let items = flat
            .items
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
            .collect();
        Ok(ExternalModel {
            items,
            bodies,
            errors: flat.errors.into_values().collect(),
        })
    }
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
            let shown = features
                .schema(&node.kind)
                .is_some_and(|s| s.produces == Produces::Solid);
            if !shown || node.is_suppressed() {
                return true;
            }
            display.nodes.get(&node.id).is_some_and(|entry| {
                node_fingerprint(node, doc.tolerance()).is_ok_and(|f| f == entry.fingerprint)
            })
        })
}
