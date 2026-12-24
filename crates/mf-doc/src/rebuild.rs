//! Incremental rebuild of dirty nodes.

use crate::document::{Document, Tolerance};
use crate::memo::Cached;
use crate::node::{Node, NodeId, NodeState};
use crate::units::Units;
use mf_diag::msg;
use mf_diag::msg::{Arg, Msg};
use std::any::Any;
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

mod key;
pub(crate) use key::KeyParts;
pub use key::{Cause, Evaluation};

/// Code of the message of a node blocked by a failed input.
const BLOCKED: &str = "doc.blocked.failed";

/// Immutable result of evaluating a node.
pub type Output = Arc<dyn Any + Send + Sync>;

/// What an evaluator sees besides its node: the results of the nodes it
/// depends on and the document's tolerance and units.
#[derive(Clone, Default)]
pub struct Inputs {
    entries: Vec<(NodeId, String, Option<Output>)>,
    soft: Vec<NodeId>,
    /// The nodes of the body, when `soft` is not empty: name and whether
    /// suppressed.
    members: Vec<(NodeId, String, bool)>,
    previous: Option<NodeId>,
    result: Option<NodeId>,
    tolerance: Tolerance,
    units: Units,
}

impl fmt::Debug for Inputs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Inputs")
            .field("ids", &self.ids().collect::<Vec<_>>())
            .field("previous", &self.previous)
            .field("result", &self.result)
            .finish()
    }
}

impl Inputs {
    /// Modelling tolerance of the document being rebuilt.
    pub fn tolerance(&self) -> Tolerance {
        self.tolerance
    }

    /// Display units of the document being rebuilt. Stored values are always
    /// millimetres and radians; these are for messages.
    pub fn units(&self) -> Units {
        self.units
    }

    /// Input node ids: order predecessor first, then the result feature,
    /// then references.
    pub fn ids(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.entries.iter().map(|(id, _, _)| *id)
    }

    /// Result of an input node; `None` if it produces none. For a node that
    /// only sub-shape references into the body name, the result of the
    /// preceding feature, where those sub-shapes are looked up.
    pub fn get(&self, id: NodeId) -> Option<&Output> {
        let id = if self.is_soft(id) { self.previous? } else { id };
        self.entries
            .iter()
            .find(|(i, _, _)| *i == id)
            .and_then(|(_, _, o)| o.as_ref())
    }

    /// Whether [`Inputs::get`] answers for `id` with the preceding feature.
    pub fn is_soft(&self, id: NodeId) -> bool {
        self.soft.contains(&id)
    }

    /// Name of an input node.
    pub fn name(&self, id: NodeId) -> Option<&str> {
        let entry = self.entries.iter().find(|(i, _, _)| *i == id);
        entry.map(|(_, name, _)| name.as_str())
    }

    /// Name and suppression of a node of the body, when a reference is soft;
    /// `None` if there is no such node.
    pub fn member(&self, id: NodeId) -> Option<(&str, bool)> {
        let found = self.members.iter().find(|(i, _, _)| *i == id);
        found.map(|(_, name, off)| (name.as_str(), *off))
    }

    /// Result of an input node, if it has type `T`.
    pub fn get_as<T: Any>(&self, id: NodeId) -> Option<&T> {
        self.get(id).and_then(|o| o.downcast_ref())
    }

    /// The preceding feature, for order-dependent kinds.
    pub fn previous(&self) -> Option<NodeId> {
        self.previous
    }

    /// The result feature, for sequence containers.
    pub fn result(&self) -> Option<NodeId> {
        self.result
    }
}

/// Computes the result of one kind of node.
pub trait Evaluator: Send + Sync {
    /// Evaluates `node` from its parameters and `inputs`.
    ///
    /// # Errors
    /// A message shown on the node in the tree.
    fn evaluate(&self, node: &Node, inputs: &Inputs) -> Result<Output, Msg>;

    /// The input whose result is this node's result unchanged, if that is so:
    /// a container that has nothing to compute. Such a node is not evaluated.
    fn forwards(&self, _node: &Node, _inputs: &Inputs) -> Option<NodeId> {
        None
    }

    /// About how many bytes a result holds, for the bound of the cache.
    fn weight(&self, _output: &Output) -> usize {
        1024
    }
}

/// Evaluators by kind key.
#[derive(Clone, Default)]
pub struct EvaluatorRegistry {
    map: HashMap<String, Arc<dyn Evaluator>>,
    salt: Option<u128>,
}

impl fmt::Debug for EvaluatorRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.map.keys()).finish()
    }
}

impl EvaluatorRegistry {
    /// An empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Declares the evaluators pure: each result follows from the node and its
    /// [`Inputs`] alone, and results may be cached and reused. `salt` stands
    /// for every setting outside them; a new value retires what was cached.
    pub fn set_pure(&mut self, salt: u128) {
        self.salt = Some(salt);
    }

    /// Registers the evaluator of a kind, replacing any earlier one.
    pub fn register(&mut self, kind: impl Into<String>, evaluator: Arc<dyn Evaluator>) {
        self.map.insert(kind.into(), evaluator);
    }

    /// The evaluator of a kind.
    pub fn get(&self, kind: &str) -> Option<&dyn Evaluator> {
        self.map.get(kind).map(Arc::as_ref)
    }
}

/// Counts of one rebuild.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RebuildReport {
    /// Nodes evaluated successfully.
    pub evaluated: usize,
    /// Nodes whose evaluator returned an error.
    pub failed: usize,
    /// Nodes not evaluated because an input failed or is suppressed.
    pub skipped: usize,
    /// Nodes of kinds without an evaluator (containers, unknown plug-ins) and
    /// containers that forward a result.
    pub passive: usize,
    /// Nodes whose result was found in the cache.
    pub reused: usize,
}

impl Document {
    /// Evaluates the dirty nodes in dependency order.
    pub fn rebuild(&mut self, registry: &EvaluatorRegistry) -> RebuildReport {
        let mut report = RebuildReport::default();
        self.evaluations.clear();
        for id in self.graph.order(self.dirty.iter().copied()) {
            let Some(node) = self.nodes.get(&id) else {
                continue;
            };
            let mut inputs = self.inputs_for(node);
            let all = std::mem::take(&mut inputs.entries);
            let mut blocked = None;
            for &input in self.graph.inputs(id) {
                let Some(source) = self.nodes.get(&input) else {
                    blocked = Some(msg!("doc.blocked.missing", node = input.to_string()));
                    break;
                };
                match &source.state {
                    // Along a feature chain the message keeps naming the
                    // feature that failed first.
                    NodeState::Error(cause)
                        if self.message_of(cause).is_some_and(|m| m.code() == BLOCKED)
                            && (inputs.previous == Some(input) || inputs.result == Some(input)) =>
                    {
                        blocked = self.message_of(cause).cloned();
                    }
                    NodeState::Error(_) => {
                        let name = Arg::node(input.0, &source.name);
                        blocked = Some(msg!("doc.blocked.failed", name = name));
                    }
                    NodeState::Suppressed => {
                        let name = Arg::node(input.0, &source.name);
                        blocked = Some(msg!("doc.blocked.suppressed", name = name));
                    }
                    _ => inputs
                        .entries
                        .extend(all.iter().find(|e| e.0 == input).cloned()),
                }
                if blocked.is_some() {
                    break;
                }
            }
            let mut parts = None;
            let (state, output) = if let Some(message) = blocked {
                report.skipped += 1;
                (NodeState::Error(self.say(&message)), None)
            } else if let Some(evaluator) = registry.get(&node.kind) {
                if let Some(source) = evaluator.forwards(node, &inputs) {
                    report.passive += 1;
                    parts = self.keys.get(&source).cloned();
                    (NodeState::UpToDate, inputs.get(source).cloned())
                } else {
                    parts = self.key_parts(registry.salt, node, &inputs);
                    let key = parts.as_ref().and_then(KeyParts::key);
                    let found = key.and_then(|k| self.memo.get(k));
                    let result = match found {
                        Some(found) => {
                            report.reused += 1;
                            if let Some(parts) = &mut parts {
                                parts.stamp = found.stamp;
                            }
                            found.result
                        }
                        None => {
                            let cause = parts
                                .as_ref()
                                .map_or(Cause::Uncached, |p| p.cause(self.keys.get(&id)));
                            log::debug!("evaluating '{}': {cause:?}", node.name);
                            self.evaluations.push(Evaluation { node: id, cause });
                            let result = evaluator.evaluate(node, &inputs);
                            match &result {
                                Ok(_) => report.evaluated += 1,
                                Err(message) => {
                                    log::warn!("rebuild of '{}' failed: {message}", node.name);
                                    report.failed += 1;
                                }
                            }
                            if let (Some(key), Some(parts)) = (key, &mut parts) {
                                parts.stamp = key;
                                let weight = match &result {
                                    Ok(output) => evaluator.weight(output),
                                    Err(message) => message.to_string().len(),
                                };
                                let cached = Cached {
                                    result: result.clone(),
                                    stamp: key,
                                };
                                self.memo.put(key, cached, weight);
                            }
                            result
                        }
                    };
                    match result {
                        Ok(output) => (NodeState::UpToDate, Some(output)),
                        Err(message) => (NodeState::Error(self.say(&message)), None),
                    }
                }
            } else {
                report.passive += 1;
                (NodeState::UpToDate, None)
            };
            match parts {
                Some(parts) => self.keys.insert(id, parts),
                None => self.keys.remove(&id),
            };
            match output {
                Some(o) => self.outputs.insert(id, o),
                None => self.outputs.remove(&id),
            };
            self.set_state(id, state);
        }
        report
    }
}
