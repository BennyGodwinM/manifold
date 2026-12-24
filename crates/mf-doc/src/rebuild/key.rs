//! What a result was computed from: the key it is cached under and why it
//! is computed again.

use super::Inputs;
use crate::document::Document;
use crate::memo::{Cached, hash_of};
use crate::node::{Node, NodeId};

/// Why an evaluator was called.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// The node had not been computed.
    New,
    /// Its own parameters, name or place changed.
    Definition,
    /// The result of this input changed.
    Input(NodeId),
    /// The tolerance, the units or a setting changed.
    Settings,
    /// Nothing changed, but the earlier result was no longer cached.
    Evicted,
    /// The evaluator does not declare its results cacheable.
    Uncached,
}

/// One evaluator call of a rebuild.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Evaluation {
    /// The node evaluated.
    pub node: NodeId,
    /// Why.
    pub cause: Cause,
}

/// What a result was computed from.
#[derive(Debug, Clone)]
pub(crate) struct KeyParts {
    env: u128,
    pub(super) own: u128,
    inputs: Vec<(NodeId, Option<u128>)>,
    pub(crate) stamp: u128,
}

impl KeyParts {
    pub(super) fn key(&self) -> Option<u128> {
        hash_of(&(self.env, self.own, &self.inputs))
    }

    /// Why a result with these parts is not the one computed from `old`.
    pub(super) fn cause(&self, old: Option<&KeyParts>) -> Cause {
        let Some(old) = old else {
            return Cause::New;
        };
        if old.env != self.env {
            return Cause::Settings;
        }
        if old.own != self.own {
            return Cause::Definition;
        }
        let changed = self.inputs.iter().find(|i| !old.inputs.contains(i));
        changed.map_or(Cause::Evicted, |&(id, _)| Cause::Input(id))
    }
}

impl Document {
    /// Hash of what an evaluator sees of the node itself.
    pub(super) fn own_hash(&self, node: &Node, inputs: &Inputs) -> Option<u128> {
        let names: Vec<(NodeId, &str)> = inputs
            .entries
            .iter()
            .map(|(id, name, _)| (*id, name.as_str()))
            .collect();
        hash_of(&(
            (
                node.id,
                &node.kind,
                &node.name,
                &node.params,
                &node.children,
            ),
            (
                inputs.previous,
                inputs.result,
                &inputs.soft,
                &inputs.members,
            ),
            names,
        ))
    }

    /// The parts of the cache key of a node; `None` if it cannot be cached.
    pub(super) fn key_parts(
        &self,
        salt: Option<u128>,
        node: &Node,
        inputs: &Inputs,
    ) -> Option<KeyParts> {
        let salt = salt?;
        let sources: Option<Vec<_>> = inputs
            .entries
            .iter()
            .map(|(id, _, output)| match output {
                Some(_) => self.keys.get(id).map(|k| (*id, Some(k.stamp))),
                None => Some((*id, None)),
            })
            .collect();
        let t = inputs.tolerance;
        Some(KeyParts {
            env: hash_of(&(salt, t, inputs.units))?,
            own: self.own_hash(node, inputs)?,
            inputs: sources?,
            stamp: 0,
        })
    }

    /// The inputs of a node as its evaluator sees them, without results.
    pub(super) fn inputs_for(&self, node: &Node) -> Inputs {
        let deps = self.graph.deps(node.id);
        let mut inputs = Inputs {
            entries: Vec::new(),
            soft: deps.map_or_else(Vec::new, |d| d.soft.to_vec()),
            members: Vec::new(),
            previous: deps.and_then(|d| d.previous),
            result: deps.and_then(|d| d.result),
            tolerance: self.tolerance,
            units: self.units,
        };
        if !inputs.soft.is_empty() {
            let mut stack: Vec<NodeId> = node.parent.into_iter().collect();
            while let Some(n) = stack.pop().and_then(|x| self.nodes.get(&x)) {
                stack.extend(n.children.iter().copied());
                let member = (n.id, n.name.clone(), n.is_suppressed());
                inputs.members.push(member);
            }
        }
        for &input in self.graph.inputs(node.id) {
            if let Some(source) = self.nodes.get(&input) {
                let output = self.outputs.get(&input).cloned();
                inputs.entries.push((input, source.name.clone(), output));
            }
        }
        inputs
    }

    /// After a change to a node that leaves its result right (a new position
    /// hint): the result is also found under the node's new definition.
    pub(crate) fn rekey_result(&mut self, id: NodeId) {
        let (Some(node), Some(output)) = (self.nodes.get(&id), self.outputs.get(&id)) else {
            return;
        };
        let inputs = self.inputs_for(node);
        let own = self.own_hash(node, &inputs);
        let output = output.clone();
        let (Some(own), Some(parts)) = (own, self.keys.get_mut(&id)) else {
            return;
        };
        parts.own = own;
        if let Some(key) = parts.key() {
            let cached = Cached {
                result: Ok(output),
                stamp: parts.stamp,
            };
            self.memo.put(key, cached, 0);
        }
    }
}
