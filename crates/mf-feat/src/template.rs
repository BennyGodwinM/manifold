//! Starting documents.

use mf_doc::{DocKind, Document, NodeSpec, Value};

use crate::combine::ASSEMBLE;
use crate::error::FeatError;
use crate::kinds;
use crate::registry::FeatureRegistry;

/// A part with the xy, yz and zx planes and an empty body, ready to model in.
/// The undo history is empty.
///
/// # Errors
/// The document model rejected a node.
pub fn new_part_template(name: &str) -> Result<Document, FeatError> {
    let mut doc = Document::new(DocKind::Part, name);
    let root = doc.root();
    doc.transact("template", |tx| {
        for (label, normal, x) in [
            ("xy plane", [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
            ("yz plane", [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            ("zx plane", [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        ] {
            tx.add(
                root,
                NodeSpec::new(kinds::PLANE, label)
                    .with_param("origin", Value::Point([0.0; 3]))
                    .with_param("normal", Value::Vector(normal))
                    .with_param("x_direction", Value::Vector(x)),
            )?;
        }
        tx.add(
            root,
            NodeSpec::new(kinds::PART_BODY, "PartBody").with_param(ASSEMBLE, Value::Bool(false)),
        )?;
        Ok(())
    })?;
    FeatureRegistry::new().prepare(&mut doc)?;
    doc.clear_history();
    Ok(doc)
}

/// An empty product with a place for shared definitions.
///
/// # Errors
/// The document model rejected a node.
pub fn new_product_template(name: &str) -> Result<Document, FeatError> {
    let mut doc = Document::new(DocKind::Product, name);
    let root = doc.root();
    doc.transact("template", |tx| {
        tx.add(
            root,
            NodeSpec::new(mf_doc::product::DEFINITIONS_KIND, "Definitions"),
        )
    })?;
    FeatureRegistry::new().prepare(&mut doc)?;
    doc.clear_history();
    Ok(doc)
}
