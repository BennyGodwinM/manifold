//! Parametric surfaces.

pub mod cone;
pub mod cylinder;
mod kinds;
pub mod nurbs;
pub mod plane;
mod revolved;
pub mod sphere;
pub mod torus;

use mf_math::{Aabb3, DVec3, Interval, Tol};

pub use cone::Cone;
pub use cylinder::Cylinder;
pub use kinds::Surface;
pub use nurbs::NurbsSurface;
pub use plane::Plane;
pub use sphere::Sphere;
pub use torus::Torus;

use crate::curve::{Curve3, check_range};
use crate::error::GeomError;
use crate::limits::{MAX_GRID, ROUNDING_ULPS};
use crate::measure::integrate_grid;
use crate::project::SurfaceProjection;

/// Grid cells per direction of the first area estimate that scales the
/// integration tolerance.
const ESTIMATE_CELLS: u32 = 4;

/// Point and partial derivatives of a surface.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SurfaceDerivs {
    /// Point.
    pub p: DVec3,
    /// First partial in `u`.
    pub du: DVec3,
    /// First partial in `v`.
    pub dv: DVec3,
    /// Second partial in `u`.
    pub duu: DVec3,
    /// Mixed partial.
    pub duv: DVec3,
    /// Second partial in `v`.
    pub dvv: DVec3,
}

/// Behaviour common to every surface. The normal is `du x dv` normalised.
pub trait ParamSurface {
    /// Natural `(u, v)` domain.
    fn domain(&self) -> (Interval, Interval);

    /// Period in `u`, if periodic.
    fn period_u(&self) -> Option<f64> {
        None
    }

    /// Period in `v`, if periodic.
    fn period_v(&self) -> Option<f64> {
        None
    }

    /// Point and partial derivatives at `(u, v)`.
    fn derivs(&self, u: f64, v: f64) -> SurfaceDerivs;

    /// Point at `(u, v)`.
    fn eval(&self, u: f64, v: f64) -> DVec3 {
        self.derivs(u, v).p
    }

    /// Unit normal along `du x dv`. At singular points the limit taken from
    /// inside the domain is returned; zero only if no limit can be found.
    fn normal(&self, u: f64, v: f64) -> DVec3 {
        singular_normal(self.domain(), u, v, &self.derivs(u, v))
    }

    /// Closest point of the whole natural domain to `p`.
    fn closest_point(&self, p: DVec3, tol: &Tol) -> SurfaceProjection;

    /// Parameters of `p` if it lies on the surface within `tol.linear`.
    fn param_of(&self, p: DVec3, tol: &Tol) -> Option<(f64, f64)> {
        let r = self.closest_point(p, tol);
        (r.distance <= tol.linear).then_some((r.u, r.v))
    }

    /// Bounding box of the patch over the given ranges.
    fn bounding_box(&self, u_range: Interval, v_range: Interval) -> Result<Aabb3, GeomError>;

    /// Exact NURBS form of the patch. Linear directions keep their
    /// parameters; angular directions map through
    /// [`arc_angle_to_param`](crate::arc_angle_to_param()).
    fn to_nurbs(&self, u_range: Interval, v_range: Interval) -> Result<NurbsSurface, GeomError>;

    /// Curve at constant `v`, parametrised by `u` exactly as the surface.
    fn iso_curve_u(&self, v: f64) -> Result<Curve3, GeomError>;

    /// Curve at constant `u`, parametrised by `v` (except for [`Cone`], see
    /// [`Cone::iso_v_param`]).
    fn iso_curve_v(&self, u: f64) -> Result<Curve3, GeomError>;

    /// Values splitting a `u` range into smooth, modestly curved pieces.
    fn breaks_u(&self, range: Interval) -> Vec<f64> {
        vec![range.lo, range.hi]
    }

    /// Values splitting a `v` range into smooth, modestly curved pieces.
    fn breaks_v(&self, range: Interval) -> Vec<f64> {
        vec![range.lo, range.hi]
    }

    /// Estimated grid divisions `(u, v)` for display so that the deviation
    /// stays near `chord_tol` and normals turn at most `angle_tol` per cell.
    /// Each is between 1 and [`MAX_GRID`]; invalid
    /// limits or ranges give `(1, 1)`.
    fn sample_counts(
        &self,
        u_range: Interval,
        v_range: Interval,
        chord_tol: f64,
        angle_tol: f64,
    ) -> (usize, usize);

    /// Whether the surface repeats in `u`.
    fn is_periodic_u(&self) -> bool {
        self.period_u().is_some()
    }

    /// Whether the surface repeats in `v`.
    fn is_periodic_v(&self) -> bool {
        self.period_v().is_some()
    }

    /// Whether the `u` ends of the natural domain meet within `tol.linear`.
    fn is_closed_u(&self, _tol: &Tol) -> bool {
        self.is_periodic_u()
    }

    /// Whether the `v` ends of the natural domain meet within `tol.linear`.
    fn is_closed_v(&self, _tol: &Tol) -> bool {
        self.is_periodic_v()
    }

    /// Area of the untrimmed patch, by quadrature of `|du x dv|`, to within
    /// about `tol.linear` times the patch size.
    fn area(&self, u_range: Interval, v_range: Interval, tol: &Tol) -> Result<f64, GeomError> {
        check_range(u_range)?;
        check_range(v_range)?;
        let ub = self.breaks_u(u_range);
        let vb = self.breaks_v(v_range);
        let jacobian = |u, v| {
            let d = self.derivs(u, v);
            d.du.cross(d.dv).length()
        };
        let mut estimate = 0.0;
        for i in 0..ESTIMATE_CELLS {
            for j in 0..ESTIMATE_CELLS {
                let u = u_range.lerp((2 * i + 1) as f64 / (2 * ESTIMATE_CELLS) as f64);
                let v = v_range.lerp((2 * j + 1) as f64 / (2 * ESTIMATE_CELLS) as f64);
                estimate += jacobian(u, v) / 16.0;
            }
        }
        estimate *= u_range.length() * v_range.length();
        let abs = tol.linear * estimate.sqrt().max(tol.linear);
        integrate_grid(jacobian, &ub, &vb, abs.max(f64::MIN_POSITIVE))
    }
}

/// Unit `du x dv`, or its one-sided limit where the cross product vanishes.
fn singular_normal(domain: (Interval, Interval), u: f64, v: f64, d: &SurfaceDerivs) -> DVec3 {
    let noise = ROUNDING_ULPS * f64::EPSILON;
    let n = d.du.cross(d.dv);
    let scale = d.du.length().max(d.dv.length());
    if n.length() > noise * scale * scale {
        return n.normalize();
    }
    // First-order change of the cross product stepping inwards.
    let inward = |x: f64, r: Interval| if x < r.mid() { 1.0 } else { -1.0 };
    let along_u = (d.duu.cross(d.dv) + d.du.cross(d.duv)) * inward(u, domain.0);
    let along_v = (d.duv.cross(d.dv) + d.du.cross(d.dvv)) * inward(v, domain.1);
    let best = if along_v.length() >= along_u.length() {
        along_v
    } else {
        along_u
    };
    best.try_normalize().unwrap_or(DVec3::ZERO)
}

/// Divisions of an arc of `sweep` radians and `radius` for half the chord
/// tolerance and the angle tolerance.
pub(crate) fn arc_divisions(radius: f64, sweep: f64, chord_tol: f64, angle_tol: f64) -> usize {
    if !(chord_tol > 0.0 && angle_tol > 0.0 && sweep.is_finite() && radius.is_finite()) {
        return 1;
    }
    let cos = (1.0 - 0.5 * chord_tol / radius.max(f64::MIN_POSITIVE)).max(-1.0);
    let step = (2.0 * cos.acos()).min(angle_tol);
    (sweep.abs() / step).ceil().clamp(1.0, MAX_GRID as f64) as usize
}
