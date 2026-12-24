//! How a solid feature's own solid joins the solid built so far.

use std::sync::Arc;

use mf_diag::{msg, msg::Msg};
use mf_math::Tol;
use mf_ops::{BooleanOptions, OpsError};
use mf_topo::Body;

use crate::kernel;

/// Hidden parameter of a solid feature (not part of its schema) that keeps the
/// meaning of files written before boolean operations: unless it is stored as
/// `false`, a feature that adds material assembles its solid instead of fusing
/// it. Commands store `false` in every solid feature they create; files that
/// lack the parameter, and nodes rewritten by `upgrade_legacy`, assemble.
pub const ASSEMBLE: &str = "assemble";

/// What a feature does with its tool solid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombineMode {
    /// Adds material.
    Add,
    /// Keeps the tool as a lump of its own beside the solid, without a
    /// boolean operation: how bodies worked before boolean operations.
    Assemble,
    /// Takes material away.
    Remove,
    /// Keeps only the common material.
    Intersect,
}

/// The body after a feature: `previous` (the result of the features before
/// it) changed by the feature's `tool` solid with a boolean operation. Added
/// material that touches or overlaps the solid fuses with it; material apart
/// from it stays a separate lump of the same body.
///
/// # Errors
/// - `Remove` or `Intersect` with no solid before the feature.
/// - Nothing would be left of the solid.
/// - The boolean operation declined the pair (for example a tangential
///   contact); the message says which faces were involved.
pub fn combine(
    previous: Option<&Arc<Body>>,
    tool: Arc<Body>,
    mode: CombineMode,
    tol: &Tol,
    options: &BooleanOptions,
) -> Result<Arc<Body>, Msg> {
    let Some(previous) = previous else {
        return match mode {
            CombineMode::Add | CombineMode::Assemble => Ok(tool),
            CombineMode::Remove => Err(msg!("feat.combine.nothing_to_remove")),
            CombineMode::Intersect => Err(msg!("feat.combine.nothing_to_intersect")),
        };
    };
    if mode == CombineMode::Assemble {
        return Body::merge(&[previous.as_ref().clone(), tool.as_ref().clone()], tol)
            .map(Arc::new)
            .map_err(|e| kernel::topo(&e));
    }
    let result = match mode {
        CombineMode::Add => mf_ops::union(previous, &tool, tol, options),
        CombineMode::Remove => mf_ops::subtract(previous, &tool, tol, options),
        CombineMode::Intersect => mf_ops::intersect(previous, &tool, tol, options),
        // Assembling returned above; it takes no boolean operation.
        CombineMode::Assemble => return Ok(tool),
    };
    match result {
        Ok(body) => Ok(Arc::new(body)),
        Err(OpsError::EmptyResult { .. }) => Err(Msg::new(match mode {
            CombineMode::Add | CombineMode::Assemble => "feat.combine.empty",
            CombineMode::Remove => "feat.combine.removes_all",
            CombineMode::Intersect => "feat.combine.nothing_common",
        })),
        Err(e) => Err(kernel::ops(&e)),
    }
}
