//! Adding instances to a product, at a cost that does not grow with the
//! number already there, and how the scene follows a change.

use mf_diag::msg;
use std::collections::HashSet;

use mf_doc::product::{DEFINITIONS_KIND, INSTANCE_KIND, SourceNode};
use mf_doc::{
    DocError, DocKind, Document, IDENTITY, NodeId, Value, resolve_source_path, validate_source_path,
};
use mf_feat::kinds;

use crate::edit::{check_name, check_rigid, get};
use crate::error::{SessionError, failed};
use crate::session::{Report, Session};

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

/// How the scene follows a change.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Patch {
    /// Computed again.
    Rebuild,
    /// Only the placement or visibility of this instance changed.
    Moved(NodeId),
    /// An instance of an embedded definition without instances of its own was
    /// added at the end of the product.
    Appended,
}

/// Whether a definition is made of features only.
fn holds_no_instances(doc: &Document, definition: NodeId) -> bool {
    let mut stack = vec![definition];
    while let Some(node) = stack.pop().and_then(|id| doc.node(id)) {
        if node.kind == INSTANCE_KIND {
            return false;
        }
        stack.extend(node.children.iter().copied());
    }
    true
}
impl Session {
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
            return Err(failed(msg!("session.instance.product_only")));
        }
        let parent = parent.unwrap_or(doc.root());
        let container = get(doc, parent)?;
        if parent != doc.root() && container.kind != kinds::GROUP {
            return Err(failed(msg!(
                "session.instance.no_instances",
                name = &container.name
            )));
        }
        let placement = placement.unwrap_or(IDENTITY);
        check_rigid(doc, &Value::Transform(placement))?;
        let (path, source, base) = match (definition, path) {
            (Some(id), None) => {
                let node = get(doc, id)?;
                if id == doc.root() || node.kind == DEFINITIONS_KIND {
                    return Err(failed(msg!(
                        "session.instance.not_instantiable",
                        name = &node.name
                    )));
                }
                if contains(doc, id, parent) {
                    return Err(failed(msg!("session.instance.cycle", name = &node.name)));
                }
                (String::new(), SourceNode::Embedded(id), node.name.clone())
            }
            (None, Some(path)) => {
                validate_source_path(path)?;
                if path.is_empty() {
                    return Err(failed(msg!("session.instance.empty_path")));
                }
                if open.path.is_none() {
                    return Err(failed(msg!("session.instance.save_first")));
                }
                let base = std::path::Path::new(path)
                    .file_stem()
                    .map_or_else(|| path.to_owned(), |s| s.to_string_lossy().into_owned());
                (path.to_owned(), SourceNode::External(1), base)
            }
            _ => return Err(failed(msg!("session.instance.definition_or_path"))),
        };
        let name = match name {
            Some(n) => {
                check_name(n)?;
                n.to_owned()
            }
            None => doc.unique_name(&base),
        };
        let limit = self.options.max_instances;
        let path_read_again = (!path.is_empty()).then(|| path.clone());
        // One more occurrence at the end of the product, which can be counted
        // and drawn without walking the others.
        let simple = parent == doc.root()
            && matches!(source, SourceNode::Embedded(id) if holds_no_instances(doc, id));
        let known = open
            .expansion
            .filter(|&(revision, _)| simple && revision == doc.revision())
            .map(|(_, steps)| steps);
        let mut steps = None;
        let patch = if simple {
            Patch::Appended
        } else {
            Patch::Rebuild
        };
        let node = self.apply("insert instance", patch, true, |tx, _| {
            let node = tx.add_instance(parent, name, path, source, placement)?;
            steps = Some(match known {
                // A visit and an expansion.
                Some(steps) if steps + 2 <= limit => steps + 2,
                Some(_) => return Err(DocError::TooManyInstances { limit }),
                None => {
                    let mut walk = tx.document().instances().with_limit(limit);
                    walk.try_for_each(|i| i.map(drop))?;
                    walk.steps()
                }
            });
            Ok(node)
        })?;
        if let Some(steps) = steps {
            let open = self.open_mut()?;
            open.expansion = Some((open.document.revision(), steps));
        }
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
}
