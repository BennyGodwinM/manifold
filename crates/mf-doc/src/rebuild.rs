//! Incremental rebuild of dirty nodes.

use crate::document::{Document, Tolerance};
use crate::node::{Node, NodeId, NodeState};
use crate::units::Units;
use std::any::Any;
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

/// Immutable result of evaluating a node.
pub type Output = Arc<dyn Any + Send + Sync>;

/// What an evaluator sees besides its node: the results of the nodes it
/// depends on and the document's tolerance and units.
#[derive(Clone, Default)]
pub struct Inputs {
    entries: Vec<(NodeId, Option<Output>)>,
    previous: Option<NodeId>,
    tolerance: Tolerance,
    units: Units,
}

impl fmt::Debug for Inputs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Inputs")
            .field("ids", &self.ids().collect::<Vec<_>>())
            .field("previous", &self.previous)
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

    /// Input node ids: order predecessor first, then references.
    pub fn ids(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.entries.iter().map(|(id, _)| *id)
    }

    /// Result of an input node; `None` if it produces none.
    pub fn get(&self, id: NodeId) -> Option<&Output> {
        self.entries
            .iter()
            .find(|(i, _)| *i == id)
            .and_then(|(_, o)| o.as_ref())
    }

    /// Result of an input node, if it has type `T`.
    pub fn get_as<T: Any>(&self, id: NodeId) -> Option<&T> {
        self.get(id).and_then(|o| o.downcast_ref())
    }

    /// The preceding feature, for order-dependent kinds.
    pub fn previous(&self) -> Option<NodeId> {
        self.previous
    }
}

/// Computes the result of one kind of node.
pub trait Evaluator: Send + Sync {
    /// Evaluates `node` from its parameters and `inputs`.
    ///
    /// # Errors
    /// A message shown on the node in the tree.
    fn evaluate(&self, node: &Node, inputs: &Inputs) -> Result<Output, String>;
}

/// Evaluators by kind key.
#[derive(Clone, Default)]
pub struct EvaluatorRegistry {
    map: HashMap<String, Arc<dyn Evaluator>>,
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
    /// Nodes of kinds without an evaluator (containers, unknown plug-ins).
    pub passive: usize,
}

impl Document {
    /// Evaluates the dirty nodes in dependency order.
    pub fn rebuild(&mut self, registry: &EvaluatorRegistry) -> RebuildReport {
        let mut report = RebuildReport::default();
        for id in self.graph.order(self.dirty.iter().copied()) {
            let Some(node) = self.nodes.get(&id) else {
                continue;
            };
            let mut inputs = Inputs {
                entries: Vec::new(),
                previous: self.graph.deps(id).and_then(|d| d.previous),
                tolerance: self.tolerance,
                units: self.units,
            };
            let mut blocked = None;
            for &input in self.graph.inputs(id) {
                let Some(source) = self.nodes.get(&input) else {
                    blocked = Some(format!("depends on missing node {input}"));
                    break;
                };
                match source.state {
                    NodeState::Error(_) => {
                        blocked = Some(format!("depends on failed node '{}'", source.name));
                    }
                    NodeState::Suppressed => {
                        blocked = Some(format!("depends on suppressed node '{}'", source.name));
                    }
                    _ => inputs
                        .entries
                        .push((input, self.outputs.get(&input).cloned())),
                }
                if blocked.is_some() {
                    break;
                }
            }
            let (state, output) = if let Some(message) = blocked {
                report.skipped += 1;
                (NodeState::Error(message), None)
            } else if let Some(evaluator) = registry.get(&node.kind) {
                match evaluator.evaluate(node, &inputs) {
                    Ok(output) => {
                        report.evaluated += 1;
                        (NodeState::UpToDate, Some(output))
                    }
                    Err(message) => {
                        log::warn!("rebuild of '{}' failed: {message}", node.name);
                        report.failed += 1;
                        (NodeState::Error(message), None)
                    }
                }
            } else {
                report.passive += 1;
                (NodeState::UpToDate, None)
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
