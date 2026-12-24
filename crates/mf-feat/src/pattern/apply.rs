//! Joining the copies to the solid.
//!
//! Copies whose boxes are clear of each other go into one boolean operation as
//! a body of several lumps, so that a pattern of `n` separate holes is one
//! operation and not `n`, each against an ever larger solid. Copies that may
//! touch go into different operations.

use std::sync::Arc;

use mf_diag::msg;
use mf_diag::msg::{Arg, Msg};
use mf_math::{Aabb3, Tol};
use mf_ops::BooleanOptions;
use mf_topo::Body;
use mf_topo::name::instance_marker;
use rayon::prelude::*;

use super::layout::Instance;
use crate::combine::{CombineMode, combine};
use crate::kernel;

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
) -> Result<Arc<Body>, Msg> {
    // The pattern is a feature of its own: it fuses, whatever its object did.
    let mode = match mode {
        CombineMode::Assemble => CombineMode::Add,
        other => other,
    };
    // In parallel; the first failure in instance order is the one reported.
    let made: Vec<Result<Copy, Msg>> = instances
        .par_iter()
        .map(|Instance { at, transform }| {
            let body = tool
                .with_instance(instance_marker(feature, at.0, at.1))
                .transformed(transform, tol)
                .map_err(|e| at_instance(*at, kernel::topo(&e)))?;
            let bounds = body.bounding_box();
            Ok(Copy {
                at: *at,
                body,
                bounds,
            })
        })
        .collect();
    let mut copies = made.into_iter().collect::<Result<Vec<_>, _>>()?;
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
            .map_err(|e| kernel::topo(&e))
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
) -> Result<Arc<Body>, Msg> {
    let mut failed = Vec::new();
    let mut count = 0_usize;
    for Copy { at, body, .. } in batch {
        match combine(Some(&solid), Arc::new(body), mode, tol, options) {
            Ok(result) => solid = result,
            Err(e) => {
                count += 1;
                if failed.len() < MAX_REPORTED {
                    failed.push(at_instance(at, e));
                }
            }
        }
    }
    let more = count - failed.len();
    let Some(joined) = failed
        .into_iter()
        .rev()
        .reduce(|rest, first| msg!("feat.instances_pair", first = first, rest = rest))
    else {
        return Ok(solid);
    };
    Err(match more {
        0 => joined,
        _ => msg!(
            "feat.instances_more",
            failures = Arg::Msg(Box::new(joined)),
            count = more
        ),
    })
}

fn at_instance(at: (u32, u32), cause: Msg) -> Msg {
    msg!("feat.at_instance", i = at.0, j = at.1, cause = cause)
}
