//! Error type of the crate.

use mf_math::{FrameError, QuadError, RootError};
use thiserror::Error;

/// Errors from building and querying geometry.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum GeomError {
    /// A radius or half angle is out of range or not finite.
    #[error("invalid dimension: {0}")]
    InvalidDimension(&'static str),
    /// A direction or point is zero or not finite where it must not be.
    #[error("invalid vector: {0}")]
    InvalidVector(&'static str),
    /// NURBS degree, knots, control points or weights are inconsistent.
    #[error("invalid NURBS definition: {0}")]
    InvalidNurbs(&'static str),
    /// A parameter range is empty.
    #[error("parameter range is empty")]
    EmptyRange,
    /// A finite parameter range is required.
    #[error("parameter range is unbounded or not finite")]
    UnboundedRange,
    /// A parameter lies outside the domain where the operation is defined.
    #[error("parameter {0} is outside the domain")]
    ParamOutOfRange(f64),
    /// The requested length runs past the end of the curve.
    #[error("length {0} runs past the end of the curve")]
    LengthOutOfRange(f64),
    /// The result would collapse to a point or otherwise degenerate.
    #[error("degenerate geometry: {0}")]
    Degenerate(&'static str),
    /// The result has no exact representation in the requested form.
    #[error("not exactly representable: {0}")]
    NotRepresentable(&'static str),
    /// An intersection search hit a limit of [`SolveOptions`](crate::SolveOptions)
    /// before it could decide; no partial answer is returned.
    #[error("intersection could not be decided: {0}")]
    Undecided(&'static str),
    /// A frame or transform is invalid.
    #[error(transparent)]
    Frame(#[from] FrameError),
    /// Numerical integration failed.
    #[error(transparent)]
    Quad(#[from] QuadError),
    /// Root finding failed.
    #[error(transparent)]
    Root(#[from] RootError),
}
