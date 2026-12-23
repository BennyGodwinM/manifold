//! Changes to the active document. Each is one undoable transaction followed
//! by an incremental rebuild.

use std::collections::HashSet;

use mf_doc::product::{DEFINITIONS_KIND, INSTANCE_KIND, PLACEMENT, SourceNode};
use mf_doc::{
    DocError, DocKind, Document, IDENTITY, NodeId, NodeSpec, Transaction, Value,
    resolve_source_path, validate_source_path,
};
use mf_feat::{FeatureRegistry, Produces, ValueType, kinds};
use mf_math::{DMat4, Tol, Transform};
use serde_json::{Map, Value as Json, json};

use crate::document::Mode;
use crate::error::{SessionError, failed};
use crate::session::{Report, Session, selection_test};

const MAX_NAME: usize = 256;

fn check_name(name: &str) -> Result<(), SessionError> {
    if name.trim().is_empty() || name.len() > MAX_NAME || name.chars().any(char::is_control) {
        return Err(failed("a name must be 1 to 256 printable characters"));
    }
    Ok(())
}

/// `base.n` with the smallest unused `n`.
fn unique_name(doc: &Document, base: &str) -> String {
    let taken: HashSet<&str> = doc.nodes().map(|n| n.name.as_str()).collect();
    (1..)
        .map(|n| format!("{base}.{n}"))
        .find(|name| !taken.contains(name.as_str()))
        .unwrap_or_else(|| base.to_owned())
}

/// Placements must be rigid so that shapes keep their size and handedness.
fn check_rigid(doc: &Document, value: &Value) -> Result<(), SessionError> {
    let Value::Transform(m) = value else {
        return Ok(());
    };
    let t = doc.tolerance();
    let tol = Tol {
        linear: t.linear,
        angular: t.angular,
    };
    let rigid =
        Transform::from_mat4(DMat4::from_cols_array(m), &tol).is_ok_and(|t| t.is_rigid(&tol));
    if rigid {
        Ok(())
    } else {
        Err(failed("placement must be a rigid motion"))
    }
}

fn get(doc: &Document, id: NodeId) -> Result<&mf_doc::Node, SessionError> {
    Ok(doc.get(id)?)
}

/// Whether `target` is part of what an instance of `definition` shows,
/// directly or through further instances.
fn contains(doc: &Document, definition: NodeId, target: NodeId) -> bool {
    let mut seen = HashSet::new();
    let mut stack = vec![definition];
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        if id == target {
            return true;
        }
        let Some(node) = doc.node(id) else { continue };
        stack.extend(node.children.iter().copied());
        if node.kind == INSTANCE_KIND
            && let Some(Value::Ref(next)) = node.params.value(mf_doc::product::SOURCE_NODE)
        {
            stack.push(*next);
        }
    }
    false
}

/// Keeps a body's member list equal to its unsuppressed solid children.
fn sync_members(
    tx: &mut Transaction<'_>,
    features: &FeatureRegistry,
    body: Option<NodeId>,
    without: Option<NodeId>,
) -> mf_doc::Result<()> {
    let doc = tx.document();
    let Some(node) = body
        .and_then(|b| doc.node(b))
        .filter(|n| n.kind == kinds::PART_BODY)
    else {
        return Ok(());
    };
    let id = node.id;
    let members: Vec<NodeId> = node
        .children
        .iter()
        .copied()
        .filter(|&c| Some(c) != without)
        .filter(|&c| {
            doc.node(c).is_some_and(|n| {
                !n.is_suppressed()
                    && features
                        .schema(&n.kind)
                        .is_some_and(|s| matches!(s.produces, Produces::Solid | Produces::Solids))
            })
        })
        .collect();
    tx.set_param(id, kinds::MEMBERS, Value::RefList(members))
}

/// Adds the names of the nodes to errors that only know ids.
fn explain(doc: &Document, e: DocError) -> SessionError {
    let name = |id: NodeId| {
        doc.node(id)
            .map_or_else(|| id.to_string(), |n| n.name.clone())
    };
    match e {
        DocError::HasDependents { node, dependents } => failed(format!(
            "'{}' is used by {}",
            name(node),
            dependents
                .iter()
                .take(5)
                .map(|&d| format!("'{}'", name(d)))
                .collect::<Vec<_>>()
                .join(", ")
        )),
        DocError::Cycle { from, to } => failed(format!(
            "'{}' cannot depend on '{}': that is a cycle",
            name(from),
            name(to)
        )),
        other => other.into(),
    }
}

impl Session {
    /// One transaction, rebuild and display refresh. `patch` names the only
    /// instance node affected, when the scene can be updated in place.
    fn apply<T>(
        &mut self,
        label: &str,
        patch: Option<NodeId>,
        geometry: bool,
        f: impl FnOnce(&mut Transaction<'_>, &FeatureRegistry) -> mf_doc::Result<T>,
    ) -> Result<T, SessionError> {
        let id = self.active_id()?;
        let spare = self.options.spare_shapes;
        let history = self.options.delta_history;
        let open = self
            .documents
            .get_mut(&id)
            .ok_or(SessionError::UnknownDocument(id))?;
        if geometry {
            open.ensure_design(&self.features, spare);
        }
        let features = &self.features;
        let before = open.document.revision();
        let result = open.document.transact(label, |tx| f(tx, features));
        let value = result.map_err(|e| explain(&open.document, e))?;
        if open.document.revision() == before {
            return Ok(value);
        }
        if open.mode == Mode::Design {
            open.document
                .rebuild(&self.features.evaluators(open.document.tolerance()));
            open.refresh_shapes(&self.features, spare);
        }
        open.prune_selection();
        let patched =
            patch.is_some_and(|node| open.scene.patch_instance(&open.document, node, history));
        if !patched {
            open.scene.invalidate();
        }
        Ok(value)
    }

    /// Inserts a feature. Parameters not given take the schema defaults.
    ///
    /// # Errors
    /// Unknown kind, bad parameter or parent.
    pub fn insert_feature(
        &mut self,
        kind: &str,
        parent: Option<NodeId>,
        params: &Map<String, Json>,
        name: Option<&str>,
    ) -> Result<Report, SessionError> {
        let schema = self
            .features
            .schema(kind)
            .cloned()
            .ok_or_else(|| failed(format!("unknown feature kind '{kind}'")))?;
        if kind == INSTANCE_KIND {
            return Err(failed("use product.insert_instance to add instances"));
        }
        let doc = &self.open_ref()?.document;
        let parent = match parent {
            Some(p) => p,
            None if schema.produces == Produces::Solid => {
                let root = get(doc, doc.root())?;
                root.children
                    .iter()
                    .copied()
                    .find(|&c| doc.node(c).is_some_and(|n| n.kind == kinds::PART_BODY))
                    .ok_or_else(|| failed("there is no body; give a parent"))?
            }
            None => doc.root(),
        };
        let container = get(doc, parent)?;
        let allowed = parent == doc.root()
            || [kinds::PART_BODY, kinds::GROUP, DEFINITIONS_KIND]
                .contains(&container.kind.as_str());
        if !allowed {
            return Err(failed(format!("'{}' cannot hold features", container.name)));
        }
        if let Some(unknown) = params.keys().find(|k| schema.param(k).is_none()) {
            return Err(failed(format!("{kind} has no parameter '{unknown}'")));
        }
        let name = match name {
            Some(n) => {
                check_name(n)?;
                n.to_owned()
            }
            None => unique_name(doc, &mf_diag::i18n::tr(&schema.label_key)),
        };
        let mut spec = NodeSpec::new(kind, name);
        for p in &schema.params {
            let value = match params.get(&p.name) {
                Some(json) => p
                    .parse_json(json)
                    .map_err(|e| failed(format!("parameter '{}': {e}", p.name)))?,
                None => p.default.clone(),
            };
            spec = spec.with_param(p.name.clone(), value);
        }
        if kind == kinds::PART_BODY {
            spec = spec.with_param(kinds::MEMBERS, Value::RefList(Vec::new()));
        }
        let node = self.apply("insert", None, true, |tx, features| {
            let node = tx.add(parent, spec)?;
            sync_members(tx, features, Some(parent), None)?;
            Ok(node)
        })?;
        Ok(Report {
            node: Some(node),
            ..self.report()
        })
    }

    /// Changes one parameter.
    ///
    /// # Errors
    /// Unknown node or parameter, or a value the schema rejects.
    pub fn set_parameter(
        &mut self,
        node: NodeId,
        name: &str,
        value: &Json,
    ) -> Result<Report, SessionError> {
        let doc = &self.open_ref()?.document;
        let kind = &get(doc, node)?.kind;
        let spec = self
            .features
            .schema(kind)
            .and_then(|s| s.param(name))
            .ok_or_else(|| failed(format!("{kind} has no parameter '{name}'")))?;
        let value = spec
            .parse_json(value)
            .map_err(|e| failed(format!("parameter '{name}': {e}")))?;
        let instance = kind == INSTANCE_KIND && name == PLACEMENT;
        if spec.ty == ValueType::Transform {
            check_rigid(doc, &value)?;
        }
        let patch = instance.then_some(node);
        // An instance placement does not touch geometry, so a lightweight
        // product stays lightweight.
        self.apply("set parameter", patch, !instance, |tx, _| {
            tx.set_param(node, name, value)
        })?;
        Ok(self.report())
    }

    /// Renames a node; renaming the root renames the document.
    ///
    /// # Errors
    /// Unknown node or unusable name.
    pub fn rename(&mut self, node: NodeId, name: &str) -> Result<Report, SessionError> {
        check_name(name)?;
        self.apply("rename", None, false, |tx, _| {
            tx.rename(node, name)?;
            if node == tx.document().root() {
                tx.set_document_name(name)?;
            }
            Ok(())
        })?;
        Ok(self.report())
    }

    /// Removes a node with everything below it.
    ///
    /// # Errors
    /// The root, an unknown node, or a node that others use.
    pub fn delete(&mut self, node: NodeId) -> Result<Report, SessionError> {
        let parent = get(&self.open_ref()?.document, node)?.parent;
        self.apply("delete", None, true, |tx, features| {
            sync_members(tx, features, parent, Some(node))?;
            tx.remove(node)
        })?;
        Ok(self.report())
    }

    /// Switches a feature off or on.
    ///
    /// # Errors
    /// The root or an unknown node.
    pub fn suppress(&mut self, node: NodeId, suppressed: bool) -> Result<Report, SessionError> {
        let parent = get(&self.open_ref()?.document, node)?.parent;
        self.apply("suppress", None, true, |tx, features| {
            tx.set_suppressed(node, suppressed)?;
            sync_members(tx, features, parent, None)
        })?;
        Ok(self.report())
    }

    /// Shows or hides a node. Does not need geometry.
    ///
    /// # Errors
    /// Unknown node.
    pub fn set_visible(&mut self, node: NodeId, visible: bool) -> Result<Report, SessionError> {
        let instance = get(&self.open_ref()?.document, node)?.kind == INSTANCE_KIND;
        self.apply("visibility", instance.then_some(node), false, |tx, _| {
            tx.set_visible(node, visible)
        })?;
        Ok(self.report())
    }

    /// Adds an instance of a definition in this product or of a part file
    /// referenced by a path relative to the product.
    ///
    /// # Errors
    /// Bad source, parent or placement, or the instance would contain itself.
    pub fn insert_instance(
        &mut self,
        definition: Option<NodeId>,
        path: Option<&str>,
        placement: Option<[f64; 16]>,
        parent: Option<NodeId>,
        name: Option<&str>,
    ) -> Result<Report, SessionError> {
        let open = self.open_ref()?;
        let doc = &open.document;
        if doc.kind() != DocKind::Product {
            return Err(failed("instances can only be added to a product"));
        }
        let parent = parent.unwrap_or(doc.root());
        let container = get(doc, parent)?;
        if parent != doc.root() && container.kind != kinds::GROUP {
            return Err(failed(format!(
                "'{}' cannot hold instances",
                container.name
            )));
        }
        let placement = placement.unwrap_or(IDENTITY);
        check_rigid(doc, &Value::Transform(placement))?;
        let (path, source, base) = match (definition, path) {
            (Some(id), None) => {
                let node = get(doc, id)?;
                if id == doc.root() || node.kind == DEFINITIONS_KIND {
                    return Err(failed(format!("'{}' cannot be instantiated", node.name)));
                }
                if contains(doc, id, parent) {
                    return Err(failed(format!(
                        "that would put '{}' inside itself (a cycle)",
                        node.name
                    )));
                }
                (String::new(), SourceNode::Embedded(id), node.name.clone())
            }
            (None, Some(path)) => {
                validate_source_path(path)?;
                if path.is_empty() {
                    return Err(failed("the path is empty"));
                }
                if open.path.is_none() {
                    return Err(failed("save the product before adding file references"));
                }
                let base = std::path::Path::new(path)
                    .file_stem()
                    .map_or_else(|| path.to_owned(), |s| s.to_string_lossy().into_owned());
                (path.to_owned(), SourceNode::External(1), base)
            }
            _ => return Err(failed("give either a definition or a path")),
        };
        let name = match name {
            Some(n) => {
                check_name(n)?;
                n.to_owned()
            }
            None => unique_name(doc, &base),
        };
        let limit = self.options.max_instances;
        let path_read_again = (!path.is_empty()).then(|| path.clone());
        let node = self.apply("insert instance", None, true, |tx, _| {
            let node = tx.add_instance(parent, name, path, source, placement)?;
            tx.document()
                .instances()
                .with_limit(limit)
                .try_for_each(|i| i.map(drop))?;
            Ok(node)
        })?;
        // The file may have changed or appeared since it was last read.
        if let Some(path) = path_read_again {
            let open = self.open_mut()?;
            if let Some(folder) = open.path.as_ref().and_then(|p| p.parent())
                && let Ok(file) = resolve_source_path(folder, &path)
            {
                open.externals.remove(&file);
            }
            open.scene.invalidate();
        }
        self.update_scene()?;
        Ok(Report {
            node: Some(node),
            ..self.report()
        })
    }

    /// Reads referenced files again.
    ///
    /// # Errors
    /// No document.
    pub fn refresh_links(&mut self) -> Result<Report, SessionError> {
        let open = self.open_mut()?;
        open.externals.clear();
        open.scene.invalidate();
        self.update_scene()?;
        Ok(self.report())
    }

    fn history(&mut self, redo: bool) -> Result<Report, SessionError> {
        let id = self.active_id()?;
        let spare = self.options.spare_shapes;
        let open = self
            .documents
            .get_mut(&id)
            .ok_or(SessionError::UnknownDocument(id))?;
        let available = if redo {
            !open.document.redo_stack_names().is_empty()
        } else {
            !open.document.undo_stack_names().is_empty()
        };
        let mut step = None;
        if available {
            open.ensure_design(&self.features, spare);
            step = if redo {
                open.document.redo()
            } else {
                open.document.undo()
            };
            open.document
                .rebuild(&self.features.evaluators(open.document.tolerance()));
            open.refresh_shapes(&self.features, spare);
            open.prune_selection();
            open.scene.invalidate();
        }
        Ok(Report {
            data: json!({ "step": step }),
            ..self.report()
        })
    }

    /// Undoes the latest step; `data.step` is its name, or null.
    ///
    /// # Errors
    /// No document.
    pub fn undo(&mut self) -> Result<Report, SessionError> {
        self.history(false)
    }

    /// Redoes the latest undone step.
    ///
    /// # Errors
    /// No document.
    pub fn redo(&mut self) -> Result<Report, SessionError> {
        self.history(true)
    }

    /// Replaces or extends the selection (not an undoable change).
    ///
    /// # Errors
    /// Unknown node.
    pub fn select(&mut self, nodes: &[NodeId], add: bool) -> Result<Report, SessionError> {
        let history = self.options.delta_history;
        let open = self.open_mut()?;
        for &n in nodes {
            open.document.get(n)?;
        }
        if !add {
            open.selection.clear();
        }
        let mut have: HashSet<NodeId> = open.selection.iter().copied().collect();
        open.selection
            .extend(nodes.iter().copied().filter(|&n| have.insert(n)));
        {
            let selected = selection_test(&open.document, &open.selection);
            open.scene.reselect(&selected, history);
        }
        Ok(self.report())
    }
}
