//! A large product for performance checks.

use mf_diag::{msg, msg::Msg};
use mf_doc::product::{DEFINITIONS_KIND, SourceNode, translation};
use mf_doc::{DocKind, Document, NodeId, NodeSpec, Value};
use mf_feat::{ASSEMBLE, FeatureRegistry, ShapeCache, kinds, lod_fingerprint};
use mf_tess::{LodSet, TessOptions};

use crate::document::Mode;
use crate::error::{SessionError, failed};
use crate::session::{Report, Session};

const MAX_SHAPES: usize = 1000;
const SPACING: f64 = 40.0;
/// Finest tessellation a caller may ask for.
const MAX_DETAIL: u32 = 64;
/// Longest triangle side of the finest level at detail 1 (mm).
const EDGE_LEN: f64 = 8.0;

/// The session's levels, each `detail` times finer.
fn finer(lods: &LodSet, detail: u32) -> Result<LodSet, SessionError> {
    let by = f64::from(detail);
    let levels = lods
        .levels()
        .iter()
        .map(|level| TessOptions {
            chord_tol: level.chord_tol / by,
            angle_tol: level.angle_tol / by,
            max_edge_len: Some(level.max_edge_len.unwrap_or(EDGE_LEN) / by),
            min_segments_per_circle: level
                .min_segments_per_circle
                .saturating_mul(detail)
                .min(4096),
            ..*level
        })
        .collect();
    LodSet::new(levels).map_err(|e| failed(Msg::verbatim(e)))
}

/// Kind and lengths of the `i`-th distinct shape.
fn shape(i: usize) -> (&'static str, Vec<(&'static str, f64)>) {
    // Unique for every index, small enough to keep the grid spacing.
    let s = i as f64 * 0.01;
    match i % 6 {
        0 => (
            kinds::BLOCK,
            vec![("dx", 8.0 + s), ("dy", 6.0), ("dz", 4.0)],
        ),
        1 => (kinds::CYLINDER, vec![("radius", 3.0 + s), ("height", 9.0)]),
        2 => (
            kinds::CONE,
            vec![
                ("bottom_radius", 5.0 + s),
                ("top_radius", 2.0),
                ("height", 8.0),
            ],
        ),
        3 => (kinds::SPHERE, vec![("radius", 4.0 + s)]),
        4 => (
            kinds::TORUS,
            vec![("major_radius", 7.0 + s), ("minor_radius", 2.0)],
        ),
        _ => (kinds::PRISM, vec![("height", 5.0 + s)]),
    }
}

fn product(
    features: &FeatureRegistry,
    shapes: usize,
    instances: usize,
) -> mf_doc::Result<Document> {
    let mut doc = Document::new(DocKind::Product, "Stress");
    let root = doc.root();
    doc.transact("stress product", |tx| {
        let definitions = tx.add(root, NodeSpec::new(DEFINITIONS_KIND, "Definitions"))?;
        let mut parts: Vec<NodeId> = Vec::with_capacity(shapes);
        for i in 0..shapes {
            let body = tx.add(
                definitions,
                NodeSpec::new(kinds::PART_BODY, format!("Part.{}", i + 1))
                    .with_param(ASSEMBLE, Value::Bool(false)),
            )?;
            let (kind, lengths) = shape(i);
            let mut spec = NodeSpec::new(kind, format!("Shape.{}", i + 1))
                .with_param(ASSEMBLE, Value::Bool(false));
            for p in features.schema(kind).into_iter().flat_map(|s| &s.params) {
                let value = lengths
                    .iter()
                    .find(|(n, _)| *n == p.name)
                    .map_or_else(|| p.default.clone(), |&(_, v)| Value::Length(v));
                spec = spec.with_param(p.name.clone(), value);
            }
            tx.add(body, spec)?;
            parts.push(body);
        }
        let side = instances.isqrt().max(1);
        for i in 0..instances {
            tx.add_instance(
                root,
                format!("Instance.{}", i + 1),
                "",
                SourceNode::Embedded(parts[i % shapes]),
                translation(
                    (i % side) as f64 * SPACING,
                    (i / side) as f64 * SPACING,
                    0.0,
                ),
            )?;
        }
        Ok(())
    })?;
    doc.clear_history();
    Ok(doc)
}

impl Session {
    /// A new product of `instances` instances of `shapes` distinct parts.
    ///
    /// # Errors
    /// The counts are out of range.
    pub fn stress_product(
        &mut self,
        shapes: usize,
        instances: usize,
    ) -> Result<Report, SessionError> {
        self.stress_product_detailed(shapes, instances, 1)
    }

    /// [`Session::stress_product`] with shapes tessellated `detail` times
    /// finer, for heavy rendering checks.
    ///
    /// # Errors
    /// The counts or the detail are out of range.
    pub fn stress_product_detailed(
        &mut self,
        shapes: usize,
        instances: usize,
        detail: u32,
    ) -> Result<Report, SessionError> {
        if !(1..=MAX_DETAIL).contains(&detail) {
            return Err(failed(msg!("session.stress.detail", limit = MAX_DETAIL)));
        }
        if !(1..=MAX_SHAPES).contains(&shapes) || instances > self.options.max_instances {
            return Err(failed(msg!(
                "session.stress.size",
                shapes = MAX_SHAPES,
                instances = self.options.max_instances
            )));
        }
        let mut doc = product(&self.features, shapes, instances)?;
        self.features.prepare(&mut doc)?;
        let id = self.adopt(doc, Mode::Lightweight);
        if let Some(open) = self.documents.get_mut(&id) {
            open.saved_revision = None;
            if detail > 1 {
                let lods = finer(&self.options.lods, detail)?;
                open.lod_fingerprint = lod_fingerprint(&lods)?;
                open.cache = ShapeCache::new(lods);
            }
            open.ensure_design(&self.features, self.options.spare_shapes);
        }
        Ok(self.report())
    }
}
