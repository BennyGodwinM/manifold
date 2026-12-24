//! Boolean operations on solids: [`union`], [`subtract`] and [`intersect`].
//!
//! The method is the classical one for boundary representations:
//!
//! 1. face pairs with overlapping boxes are intersected (surface with surface,
//!    edges with surfaces, and edges with edges where faces coincide);
//! 2. every edge of both bodies is split at every point found on it, and the
//!    intersection curves are split at the same points, so that one edge and
//!    one vertex exist per geometric edge and vertex;
//! 3. each face is rebuilt from its boundary and the curves lying on it by
//!    tracing the loops of that arrangement in parameter space;
//! 4. each piece is classified against the other body (inside, outside, on a
//!    face with equal or opposite normal) by coincidence and ray casting;
//! 5. the wanted pieces are sewn along the shared edges and checked.
//!
//! An operation returns a body that passes [`Body::check`] or an error. Cases
//! that are not handled include surfaces that cross where they are tangent
//! and results that would not be manifold.

mod arrange;
mod assemble;
mod classify;
mod contact;
mod cuts;
mod heal;
mod input;
mod local;
mod merge;
mod pcurve;
mod refit;
mod region;
mod split;
mod trace;

use mf_geom::SolveOptions;
use mf_math::Tol;
use mf_topo::timing::scope;
use mf_topo::{Body, BodyKind};

use crate::error::OpsError;

use crate::reason::Reason;

/// Default of [`BooleanOptions::volume_accuracy`]: far finer than the slack.
const DEFAULT_VOLUME_ACCURACY: f64 = 1e-6;
/// Default of [`BooleanOptions::volume_slack`]: above the error of the
/// integrals, far below the volume of a lost or doubled piece.
const DEFAULT_VOLUME_SLACK: f64 = 1e-5;

/// Limits and switches of a boolean operation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BooleanOptions {
    /// Effort of the intersection searches.
    pub solve: SolveOptions,
    /// Most faces the operation may work on: those of the second body and
    /// those of the first within reach of it, or all of both where the whole
    /// of the first body has to be worked over.
    pub max_faces: usize,
    /// Most face pairs with overlapping boxes.
    pub max_face_pairs: usize,
    /// Refuse a result whose volume lies outside the bounds the operands set.
    /// A guard against faults of this module; on by default.
    pub check_volume: bool,
    /// The union of bodies that only touch from outside, along a curve or at
    /// a point, keeps them as two lumps of one body. On by default.
    pub allow_touching_lumps: bool,
    /// Give lumps of any result that meet only at points their own vertex
    /// there, so that a difference like that of equal crossing cylinders is
    /// two lumps of one body rather than refused. Off by default.
    pub split_touching_lumps: bool,
    /// Join adjacent result faces that lie on one surface and have the same
    /// name origin, and then the edges left divided for nothing: two on one
    /// curve between the same two faces, at a vertex this operation made or a
    /// joined face had. Off by default.
    pub merge_faces: bool,
    /// Join adjacent result faces that lie on one surface and whose name
    /// origins differ in the instance marker only, as patterns and mirrors
    /// ask for, and then the divided edges as for `merge_faces`. The joined
    /// face takes the name with the smallest marker (the original's where it
    /// takes part).
    /// Off by default.
    pub merge_instances: bool,
    /// Check every face of the result and integrate every face for the volume
    /// guard. Off by default: faces carried over unchanged from a checked
    /// operand are then only compared with their originals, and their volume
    /// integrals are reused. The result is the same either way.
    pub full_check: bool,
    /// Relative accuracy, in (0, 1), of the volumes the guard integrates anew.
    /// 1e-6 by default.
    pub volume_accuracy: f64,
    /// How far the volume of a result may leave the bounds its operands set,
    /// as a share of their volumes together. 1e-5 by default.
    pub volume_slack: f64,
}

impl Default for BooleanOptions {
    fn default() -> Self {
        Self {
            solve: SolveOptions::default(),
            max_faces: 20_000,
            max_face_pairs: 400_000,
            check_volume: true,
            allow_touching_lumps: true,
            split_touching_lumps: false,
            merge_faces: false,
            merge_instances: false,
            full_check: false,
            volume_accuracy: DEFAULT_VOLUME_ACCURACY,
            volume_slack: DEFAULT_VOLUME_SLACK,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Union,
    Subtract,
    Intersect,
}

impl Op {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Op::Union => "union",
            Op::Subtract => "subtract",
            Op::Intersect => "intersect",
        }
    }
}

/// The context every stage works in.
pub(crate) struct Cx<'a> {
    pub op: &'static str,
    pub tol: &'a Tol,
    pub opts: &'a BooleanOptions,
}

impl Cx<'_> {
    pub fn unsupported(&self, reason: Reason) -> OpsError {
        OpsError::Unsupported {
            operation: self.op,
            reason,
        }
    }
}

/// The material of `a` or `b`.
pub fn union(a: &Body, b: &Body, tol: &Tol, opts: &BooleanOptions) -> Result<Body, OpsError> {
    run(Op::Union, a, b, tol, opts)
}

/// The material of `a` that is not in `b`.
pub fn subtract(a: &Body, b: &Body, tol: &Tol, opts: &BooleanOptions) -> Result<Body, OpsError> {
    run(Op::Subtract, a, b, tol, opts)
}

/// The material common to `a` and `b`.
pub fn intersect(a: &Body, b: &Body, tol: &Tol, opts: &BooleanOptions) -> Result<Body, OpsError> {
    run(Op::Intersect, a, b, tol, opts)
}

fn run(op: Op, a: &Body, b: &Body, tol: &Tol, opts: &BooleanOptions) -> Result<Body, OpsError> {
    let cx = Cx {
        op: op.name(),
        tol,
        opts,
    };
    let invalid = |reason: Reason| OpsError::InvalidInput {
        operation: op.name(),
        reason,
    };
    if !(tol.linear > 0.0 && tol.angular > 0.0) {
        return Err(invalid(Reason::BadTolerance));
    }
    if a.kind() != BodyKind::Solid || b.kind() != BodyKind::Solid {
        return Err(invalid(Reason::NotBothSolids));
    }
    match local::applies(a, &cx).and_then(|()| local::run(op, &cx, a, b)) {
        Ok(body) => {
            crate::route::note(None);
            return Ok(body);
        }
        Err(why) => crate::route::note(Some(why)),
    }
    let faces = a.face_ids().len() + b.face_ids().len();
    if faces > opts.max_faces {
        return Err(invalid(Reason::TooManyFaces {
            limit: opts.max_faces,
        }));
    }
    let t = scope("bool 1 model");
    let mut model = input::Model::new(&cx, a, b)?;
    drop(t);
    let t = scope("bool 2 cuts");
    let cuts = cuts::find(&cx, &mut model)?;
    drop(t);
    let t = scope("bool 3 split");
    let mut graph = split::split(&cx, &mut model, cuts)?;
    drop(t);
    let t = scope("bool 4 arrange");
    let pieces = arrange::faces(&cx, &model, &graph)?;
    drop(t);
    let counts = contact::piece_counts(model.faces.len(), &pieces);
    let t = scope("bool 5 classify");
    let pieces = classify::classify(&cx, &model, &graph, pieces, None)?;
    drop(t);
    if let Some(body) = contact::whole(op, &cx, &graph, &pieces, &model, [a, b], false)? {
        return Ok(body);
    }
    let mut kept = assemble::select(op, &model, pieces);
    if kept.is_empty() {
        return Err(OpsError::EmptyResult {
            operation: cx.op,
            reason: Reason::NothingBounds,
        });
    }
    let sheets: Vec<_> = kept.iter().map(|k| (k.face, k.loops.as_slice())).collect();
    let t = scope("bool 6 self touch");
    contact::self_touch(&cx, &model, &graph, &sheets, &counts)?;
    drop(t);
    let t = scope("bool 7 merge");
    if opts.merge_faces || opts.merge_instances {
        let (merged, mut freed) = merge::merge(&cx, &model, &graph, kept)?;
        kept = merged;
        freed.extend(heal::added(&model, &kept));
        heal::heal(&cx, &model, &mut graph, &mut kept, &freed);
    }
    drop(t);
    let t = scope("bool 8 build");
    let body = assemble::build(&cx, &model, &graph, &kept, [a, b])?;
    drop(t);
    if opts.check_volume {
        let _t = scope("bool 9 volume check");
        assemble::guard(op, &cx, a, b, &body)?;
    }
    Ok(body)
}
