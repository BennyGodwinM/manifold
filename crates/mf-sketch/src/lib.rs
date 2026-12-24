//! Two-dimensional parametric sketches of the Manifold CAD system: entities,
//! geometric and dimensional constraints, the constraint solver and profile
//! extraction.
//!
//! Lengths are millimetres, angles radians, everything is `f64`. Tolerances are
//! passed as [`Tol`](mf_math::Tol).
//!
//! A [`Sketch`] owns entities and constraints under stable ids.
//! [`Sketch::solve`] and [`Sketch::drag`] are transactional: unless the report
//! says [`Status::Solved`], the sketch is unchanged. [`Sketch::diagnose`]
//! reports degrees of freedom and redundant or conflicting constraints without
//! moving anything, and [`Sketch::profiles`] extracts closed loops, using
//! [`Sketch::crossings`] to refuse those that cross.
//!
//! The editing operations ([`Sketch::trim`], [`Sketch::offset`],
//! [`Sketch::mirror`] and the rest) are transactional: they keep the
//! constraints that still hold, remove and report the others, and solve.

pub mod constraint;
pub mod crossing;
mod edit;
pub mod entity;
pub mod error;
mod extent;
mod ops;
pub mod profile;
mod shape;
mod sketch;
mod solver;
mod storage;
mod validate;

pub use constraint::{Constraint, ConstraintId, ConstraintKind};
pub use crossing::{Crossing, CrossingKind};
pub use edit::Removed;
pub use entity::{Entity, EntityId, Geometry};
pub use error::SketchError;
pub use ops::{CornerJoin, CornerTrim, EditOptions, EditReport, End, Side, Transform};
pub use profile::{Diagnostic, Loop, Profile, ProfileEdge, Profiles, SketchCurve};
pub use sketch::Sketch;
pub use solver::{EntityStatus, SolveReport, SolverOptions, Status};
