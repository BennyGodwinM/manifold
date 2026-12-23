//! Kinds by key, and the bridge to `mf-doc` evaluators.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use mf_doc::{
    Document, Evaluator, EvaluatorRegistry, Inputs, Node, NodeId, Output, Tolerance, Value,
};
use mf_math::{Frame, Tol};
use mf_ops::BooleanOptions;
use mf_topo::Body;

use crate::context::Context;
use crate::error::FeatError;
use crate::hash::hash_json;
use crate::schema::{FeatureSchema, Produces, ValueType, profile_points};
use crate::sketch::SketchOutput;

/// Result of evaluating a feature.
#[derive(Debug, Clone)]
pub enum FeatureOutput {
    /// A solid: for a feature of a body, the body after that feature.
    Solid(Arc<Body>),
    /// A reference frame.
    Frame(Frame),
    /// A solved sketch.
    Sketch(Arc<SketchOutput>),
    /// Nothing.
    None,
}

impl FeatureOutput {
    /// The solid of the result, if any, as a list of at most one.
    pub fn solids(&self) -> &[Arc<Body>] {
        match self {
            Self::Solid(b) => std::slice::from_ref(b),
            Self::Frame(_) | Self::Sketch(_) | Self::None => &[],
        }
    }
}

/// Computes the result of one kind of feature.
pub trait FeatureEval: Send + Sync {
    /// Evaluates a node with the document tolerance.
    ///
    /// # Errors
    /// The reason; the node name is added by the registry.
    fn evaluate(&self, node: &Node, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, String>;
}

/// All known feature kinds. Built-in kinds are present from the start.
pub struct FeatureRegistry {
    schemas: BTreeMap<String, FeatureSchema>,
    evals: BTreeMap<String, Arc<dyn FeatureEval>>,
    calls: Arc<AtomicUsize>,
    context: Arc<Context>,
}

impl std::fmt::Debug for FeatureRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set().entries(self.schemas.keys()).finish()
    }
}

impl Default for FeatureRegistry {
    fn default() -> Self {
        let mut registry = Self {
            schemas: BTreeMap::new(),
            evals: BTreeMap::new(),
            calls: Arc::default(),
            context: Arc::default(),
        };
        let context = registry.context.clone();
        crate::register::register_builtins(&mut registry, &context);
        registry
    }
}

struct Adapter {
    eval: Arc<dyn FeatureEval>,
    calls: Arc<AtomicUsize>,
}

impl Evaluator for Adapter {
    fn evaluate(&self, node: &Node, inputs: &Inputs) -> Result<Output, String> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        let tolerance = inputs.tolerance();
        let tol = Tol {
            linear: tolerance.linear,
            angular: tolerance.angular,
        };
        match self.eval.evaluate(node, inputs, &tol) {
            Ok(output) => Ok(Arc::new(output)),
            Err(reason) => {
                let reason = crate::refs::missing_maker(node, inputs).unwrap_or(reason);
                let called = |id| inputs.member(id).map(|(name, _)| name.to_owned());
                let reason = crate::refs::named(&reason, &called);
                Err(format!("{}: {reason}", node.name))
            }
        }
    }
}

impl FeatureRegistry {
    /// The built-in kinds.
    pub fn new() -> Self {
        Self::default()
    }

    /// The re-attach ratio of sub-shape references (see [`crate::refs`]).
    pub fn reference_margin(&self) -> f64 {
        self.context.reference_margin()
    }

    /// Sets the re-attach ratio; values below 1 count as 1.
    pub fn set_reference_margin(&self, margin: f64) {
        self.context.set_reference_margin(margin);
    }

    /// Sets the most instances one pattern may have, for later rebuilds.
    pub fn set_max_pattern_instances(&self, max: usize) {
        self.context.set_max_instances(max);
    }

    /// The options every boolean operation of a rebuild uses.
    pub fn boolean_options(&self) -> BooleanOptions {
        self.context.boolean()
    }

    /// Sets the options of boolean operations for later rebuilds.
    pub fn set_boolean_options(&self, options: BooleanOptions) {
        self.context.set_boolean(options);
    }

    /// Adds a kind with its English strings. A kind without an evaluator is a
    /// container.
    ///
    /// # Errors
    /// [`FeatError::DuplicateKind`].
    pub fn register(
        &mut self,
        schema: FeatureSchema,
        eval: Option<Arc<dyn FeatureEval>>,
        english: &[(&str, &str)],
    ) -> Result<(), FeatError> {
        if self.schemas.contains_key(&schema.kind) {
            return Err(FeatError::DuplicateKind(schema.kind));
        }
        mf_diag::i18n::register(english);
        if let Some(eval) = eval {
            self.evals.insert(schema.kind.clone(), eval);
        }
        self.schemas.insert(schema.kind.clone(), schema);
        Ok(())
    }

    /// The schema of a kind.
    pub fn schema(&self, kind: &str) -> Option<&FeatureSchema> {
        self.schemas.get(kind)
    }

    /// All schemas in kind order.
    pub fn schemas(&self) -> impl Iterator<Item = &FeatureSchema> {
        self.schemas.values()
    }

    /// Declares to `doc` which kinds are bodies and which are features of a
    /// body, so that they depend on each other in tree order. Needed once for
    /// a new or loaded document; a document that already knows is unchanged.
    ///
    /// # Errors
    /// The document's references contradict the order of its features.
    pub fn prepare(&self, doc: &mut Document) -> Result<(), FeatError> {
        let features: Vec<&str> = self
            .schemas
            .values()
            .filter(|s| s.order_dependent)
            .map(|s| s.kind.as_str())
            .collect();
        for body in self
            .schemas
            .values()
            .filter(|s| s.produces == Produces::Body)
        {
            doc.mark_sequence(&body.kind, features.iter().copied())?;
        }
        doc.set_formula_host(Arc::new(crate::knowledge::SketchDimensions));
        Ok(())
    }

    /// The evaluator table. Each evaluation uses the tolerance of the
    /// document being rebuilt.
    pub fn evaluators(&self) -> EvaluatorRegistry {
        let mut out = EvaluatorRegistry::new();
        for (kind, eval) in &self.evals {
            out.register(
                kind.clone(),
                Arc::new(Adapter {
                    eval: eval.clone(),
                    calls: self.calls.clone(),
                }),
            );
        }
        out
    }

    /// Rewrites values that older files stored in a superseded form (point
    /// lists held as JSON text) into the current one, as one transaction, and
    /// returns the nodes changed. Values that cannot be read are left for the
    /// evaluator to report. Saving the document then writes the new form.
    ///
    /// # Errors
    /// The document model rejected a change.
    pub fn upgrade_legacy(&self, doc: &mut Document) -> Result<Vec<NodeId>, FeatError> {
        let mut changes = Vec::new();
        for node in doc.nodes() {
            let Some(schema) = self.schema(&node.kind) else {
                continue;
            };
            for spec in schema.params.iter().filter(|p| p.ty == ValueType::Profile) {
                if let Some(param) = node.params.get(&spec.name)
                    && matches!(param.value, Value::Text(_))
                    && let Ok(points) = profile_points(&param.value)
                {
                    let mut param = param.clone();
                    param.value = Value::Points2(points);
                    changes.push((node.id, spec.name.clone(), param));
                }
            }
        }
        let mut nodes: Vec<NodeId> = changes.iter().map(|c| c.0).collect();
        nodes.dedup();
        if !changes.is_empty() {
            doc.transact("upgrade", |tx| {
                changes
                    .into_iter()
                    .try_for_each(|(id, name, param)| tx.set_param(id, name, param))
            })?;
        }
        Ok(nodes)
    }

    /// How many evaluator calls were made through this registry.
    pub fn evaluation_count(&self) -> usize {
        self.calls.load(Ordering::Relaxed)
    }
}

/// Fingerprint of everything in a node that its geometry depends on, apart
/// from its inputs. A cached display entry with another fingerprint is stale.
///
/// # Errors
/// The node cannot be serialised.
pub fn node_fingerprint(node: &Node, tolerance: Tolerance) -> Result<u128, FeatError> {
    hash_json(&(
        &node.kind,
        &node.params,
        tolerance.linear,
        tolerance.angular,
    ))
    .map_err(|e| FeatError::Shape(e.to_string()))
}
