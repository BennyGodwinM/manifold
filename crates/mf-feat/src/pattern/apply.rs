//! Joining the copies to the solid.
//!
//! Copies whose boxes are clear of each other go into one boolean operation as
//! a body of several lumps, so that a pattern of `n` separate holes is one
//! operation and not `n`, each against an ever larger solid. Copies that may
//! touch go into different operations.

use std::sync::Arc;

use mf_math::{Aabb3, Tol};
use mf_ops::BooleanOptions;
use mf_topo::Body;
use mf_topo::name::instance_marker;

use super::layout::Instance;
use crate::combine::{CombineMode, combine};

/// Boxes nearer than this many linear tolerances count as touching.
const CLEARANCE: f64 = 10.0;
/// Most failed instances named in one message.
const MAX_REPORTED: usize = 8;

/// A moved and marked copy of a tool.
struct Copy {
    at: (u32, u32),
    body: Body,
    bounds: Aabb3,
}

fn clear(a: &Aabb3, b: &Aabb3, gap: f64) -> bool {
    (a.min - b.max).max_element() > gap || (b.min - a.max).max_element() > gap
}

/// First-fit groups of copies that are clear of each other.
fn batches(copies: Vec<Copy>, gap: f64) -> Vec<Vec<Copy>> {
    let mut out: Vec<Vec<Copy>> = Vec::new();
    for copy in copies {
        let free = out
            .iter()
            .position(|g| g.iter().all(|o| clear(&o.bounds, &copy.bounds, gap)));
        match free {
            Some(i) => out[i].push(copy),
            None => out.push(vec![copy]),
        }
    }
    out
}

/// Makes the copies of `tool` and joins them to `solid`.
pub(super) fn apply(
    solid: Arc<Body>,
    tool: &Body,
    mode: CombineMode,
    instances: &[Instance],
    feature: u64,
    tol: &Tol,
    options: &BooleanOptions,
) -> Result<Arc<Body>, String> {
    // The pattern is a feature of its own: it fuses, whatever its object did.
    let mode = match mode {
        CombineMode::Assemble => CombineMode::Add,
        other => other,
    };
    let mut copies = Vec::with_capacity(instances.len());
    for Instance { at, transform } in instances {
        let body = tool
            .with_instance(instance_marker(feature, at.0, at.1))
            .transformed(transform, tol)
            .map_err(|e| format!("instance ({}, {}): {e}", at.0, at.1))?;
        let bounds = body.bounding_box();
        copies.push(Copy {
            at: *at,
            body,
            bounds,
        });
    }
    let gap = CLEARANCE * tol.linear;
    if mode == CombineMode::Remove {
        // What lies clear of the solid takes nothing from it.
        let whole = solid.bounding_box();
        copies.retain(|c| !clear(&whole, &c.bounds, gap));
    }
    let mut solid = solid;
    for batch in batches(copies, gap) {
        let bodies: Vec<Body> = batch.iter().map(|c| c.body.clone()).collect();
        let together = Body::merge(&bodies, tol)
            .map_err(|e| e.to_string())
            .and_then(|b| combine(Some(&solid), Arc::new(b), mode, tol, options));
        solid = match together {
            Ok(result) => result,
            // One by one, to find the instances at fault.
            Err(_) => one_by_one(solid, batch, mode, tol, options)?,
        };
    }
    Ok(solid)
}

fn one_by_one(
    mut solid: Arc<Body>,
    batch: Vec<Copy>,
    mode: CombineMode,
    tol: &Tol,
    options: &BooleanOptions,
) -> Result<Arc<Body>, String> {
    let mut failed = Vec::new();
    let mut count = 0_usize;
    for Copy { at, body, .. } in batch {
        match combine(Some(&solid), Arc::new(body), mode, tol, options) {
            Ok(result) => solid = result,
            Err(e) => {
                count += 1;
                if failed.len() < MAX_REPORTED {
                    failed.push(format!("instance ({}, {}): {e}", at.0, at.1));
                }
            }
        }
    }
    if count == 0 {
        return Ok(solid);
    }
    if count > failed.len() {
        failed.push(format!("and {} more instances", count - failed.len()));
    }
    Err(failed.join("; "))
}
