//! Kinds by key, and the bridge to `mf-doc` evaluators.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use mf_doc::{Evaluator, EvaluatorRegistry, Inputs, Node, Output, Tolerance};
use mf_math::{Frame, Tol};
use mf_topo::Body;

use crate::error::FeatError;
use crate::hash::hash_json;
use crate::schema::FeatureSchema;

/// Result of evaluating a feature.
#[derive(Debug, Clone)]
pub enum FeatureOutput {
    /// One solid.
    Solid(Arc<Body>),
    /// Several solids.
    Solids(Vec<Arc<Body>>),
    /// A reference frame.
    Frame(Frame),
    /// Nothing.
    None,
}

impl FeatureOutput {
    /// The solids of the result, if any.
    pub fn solids(&self) -> &[Arc<Body>] {
        match self {
            Self::Solid(b) => std::slice::from_ref(b),
            Self::Solids(b) => b,
            Self::Frame(_) | Self::None => &[],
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
        };
        crate::kinds::register_builtins(&mut registry);
        registry
    }
}

struct Adapter {
    eval: Arc<dyn FeatureEval>,
    tol: Tol,
    calls: Arc<AtomicUsize>,
}

impl Evaluator for Adapter {
    fn evaluate(&self, node: &Node, inputs: &Inputs) -> Result<Output, String> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        match self.eval.evaluate(node, inputs, &self.tol) {
            Ok(output) => Ok(Arc::new(output)),
            Err(reason) => Err(format!("{}: {reason}", node.name)),
        }
    }
}

impl FeatureRegistry {
    /// The built-in kinds.
    pub fn new() -> Self {
        Self::default()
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

    /// The evaluator table for a document with this tolerance.
    pub fn evaluators(&self, tolerance: Tolerance) -> EvaluatorRegistry {
        let tol = Tol {
            linear: tolerance.linear,
            angular: tolerance.angular,
        };
        let mut out = EvaluatorRegistry::new();
        for (kind, eval) in &self.evals {
            out.register(
                kind.clone(),
                Arc::new(Adapter {
                    eval: eval.clone(),
                    tol,
                    calls: self.calls.clone(),
                }),
            );
        }
        out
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
