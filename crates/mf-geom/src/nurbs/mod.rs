//! NURBS machinery shared by curves and surfaces: basis functions, knot
//! vectors, editing operations and interpolation.

pub mod arc;
pub mod basis;
pub(crate) mod interp;
pub mod knots;
pub(crate) mod ops;
