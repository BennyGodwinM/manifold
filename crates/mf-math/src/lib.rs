//! Numeric foundation of the Manifold CAD kernel.
//!
//! Everything is `f64`. Lengths are millimetres and angles are radians.
//! Tolerances are passed in as [`Tol`] (or as explicit arguments), never
//! hard coded. Downstream crates import their maths types from here.

pub mod aabb;
pub mod angle;
pub mod frame;
pub mod interval;
pub mod linalg;
pub mod poly;
pub mod predicates;
pub mod quad;
#[allow(clippy::excessive_precision)]
mod quad_tables;
pub mod roots;
pub mod tol;

pub use aabb::{Aabb2, Aabb3};
pub use frame::{Frame, FrameError, Transform};
pub use glam::{DAffine2, DAffine3, DMat2, DMat3, DMat4, DQuat, DVec2, DVec3, DVec4};
pub use interval::Interval;
pub use linalg::LinAlgError;
pub use predicates::{Sign, incircle, orient2d, orient3d};
pub use quad::QuadError;
pub use roots::RootError;
pub use tol::Tol;
