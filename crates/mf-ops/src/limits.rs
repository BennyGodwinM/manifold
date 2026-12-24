//! Factors shared by several operations. Each scales a tolerance the caller
//! passes (or is a multiple of rounding noise), so no document needs another.

/// Tolerances within which points reached by two different constructions (a
/// trim line, a corner, a split edge) are one: each carries up to one
/// tolerance of its own, and so does the comparison.
pub(crate) const MEET: f64 = 4.0;
/// Tolerances to each side of an edge at which a point counts as lying on it:
/// one for the point and one for the edge.
pub(crate) const BESIDE: f64 = 2.0;
/// Tolerances beyond which a construction has plainly missed its target; well
/// above the error of an iterative solve that converged.
pub(crate) const MISSED: f64 = 10.0;
/// Relative slack that absorbs the rounding of a few dozen `f64` operations.
pub(crate) const ROUNDING: f64 = 1e-9;
