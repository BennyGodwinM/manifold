//! Curves and surfaces of the Manifold CAD kernel.
//!
//! Lengths are millimetres, angles radians, everything is `f64`. Tolerances are
//! passed as [`Tol`](mf_math::Tol). Curves implement [`ParamCurve`], surfaces
//! implement [`ParamSurface`]; bring the trait into scope to use the common API.
//!
//! # Parametrisations
//!
//! | Type | Parameters |
//! |---|---|
//! | [`Line3`], [`Line2`] | distance from the origin |
//! | [`Circle3`], [`Ellipse3`] | angle about frame `z` from frame `x` |
//! | [`Circle2`], [`Ellipse2`] | angle from `x_dir`, counter-clockwise unless `clockwise` |
//! | [`Plane`] | distance along frame `x`, `y` |
//! | [`Cylinder`], [`Cone`] | angle about `z`, height along `z` |
//! | [`Sphere`] | longitude, latitude |
//! | [`Torus`] | angle about `z`, angle round the tube |
//! | NURBS | knot parameter (clamped knot vectors) |
//!
//! Surface normals are the normalised `du x dv`.

pub mod curve;
pub mod error;
pub mod intersect;
pub mod limits;
pub mod measure;
pub mod nurbs;
pub mod point;
pub mod project;
pub mod reason;
pub mod reasons;
mod sample;
pub mod surface;

pub use curve::{
    Circle2, Circle3, Curve2, Curve3, Ellipse2, Ellipse3, Line, Line2, Line3, Nurbs, NurbsCurve2,
    NurbsCurve3, ParamCurve,
};
pub use error::GeomError;
pub use intersect::{
    Coincidence, ContactPoint, CurveCurve, CurveHit, CurveOverlap, CurveSurface, HitKind,
    IntersectionCurve, SurfaceHit, SurfaceSurface, curve_curve_2d, curve_curve_2d_general,
    curve_curve_3d, curve_curve_3d_general, curve_surface, curve_surface_general, surface_surface,
    surface_surface_general,
};
pub use limits::SolveOptions;
pub use nurbs::arc::{arc_angle_to_param, arc_param_to_angle};
pub use point::Point;
pub use project::{CurveProjection, SurfaceProjection};
pub use reason::{Field, Mm, Rad, Value};
pub use reasons::Reason;
pub use surface::{
    Cone, Cylinder, NurbsSurface, ParamSurface, Plane, Sphere, Surface, SurfaceDerivs, Torus,
};
