//! Mass properties computed exactly from the boundary representation.
//!
//! By the divergence theorem every volume integral of a monomial is a flux
//! through the faces, which [`mf_topo::integrate`] evaluates on the exact
//! surfaces.

use mf_geom::{ParamCurve, SurfaceDerivs};
use mf_math::{DMat3, DVec3, Tol};
use mf_topo::integrate::integrate_face;
use mf_topo::{Body, BodyKind, EdgeId, Entity, FaceId, TopoError};

use crate::error::OpsError;

/// Sweeps allowed to the Jacobi eigenvalue iteration; it converges in a few.
const JACOBI_SWEEPS: usize = 32;

/// Properties of a solid of unit density.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MassProps {
    /// Enclosed volume (cavities subtracted).
    pub volume: f64,
    /// Total area of all faces.
    pub area: f64,
    /// Centre of mass.
    pub centroid: DVec3,
    /// Inertia tensor about the centroid in world axes. Off-diagonal entries
    /// are minus the products of inertia.
    pub inertia: DMat3,
    /// Eigenvalues of the inertia tensor, ascending.
    pub principal_moments: DVec3,
    /// Matching unit axes as columns, right-handed. Where moments coincide any
    /// axes of that eigenspace are correct.
    pub principal_axes: DMat3,
}

fn topo(operation: &'static str) -> impl Fn(TopoError) -> OpsError {
    move |source| OpsError::Topology { operation, source }
}

fn accuracy_ok(operation: &'static str, accuracy: f64) -> Result<(), OpsError> {
    if accuracy > 0.0 && accuracy < 1.0 {
        Ok(())
    } else {
        Err(OpsError::InvalidInput {
            operation,
            reason: format!("accuracy must lie in (0, 1), got {accuracy}"),
        })
    }
}

/// Centre and size used to keep the integrals well conditioned.
fn reference(body: &Body) -> (DVec3, f64, f64) {
    let b = body.bounding_box();
    let centre = b.center();
    let size = b.diagonal().length().max(f64::MIN_POSITIVE);
    let noise = 64.0 * f64::EPSILON * (1.0 + centre.length() / size);
    (centre, size, noise)
}

fn area_element(d: &SurfaceDerivs) -> [f64; 1] {
    [d.du.cross(d.dv).length()]
}

/// Area of one face, to the relative `accuracy`.
pub fn face_area(body: &Body, face: FaceId, accuracy: f64) -> Result<f64, OpsError> {
    const OP: &str = "face_area";
    accuracy_ok(OP, accuracy)?;
    let (_, size, noise) = reference(body);
    integrate_face(
        body,
        face,
        accuracy.max(noise),
        [size * size],
        &area_element,
    )
    .map(|[a]| a)
    .map_err(topo(OP))
}

/// Length of one edge.
pub fn edge_length(body: &Body, edge: EdgeId, tol: &Tol) -> Result<f64, OpsError> {
    const OP: &str = "edge_length";
    let e = body.edge(edge).ok_or_else(|| OpsError::InvalidInput {
        operation: OP,
        reason: format!("no edge {edge}"),
    })?;
    e.curve
        .length(e.range, tol)
        .map_err(|source| OpsError::Geometry {
            operation: OP,
            source,
        })
}

/// Volume, area, centroid and inertia of a solid body, each to about the
/// relative `accuracy` (limited by rounding when the body is far from the
/// origin compared with its size).
pub fn mass_properties(body: &Body, accuracy: f64) -> Result<MassProps, OpsError> {
    const OP: &str = "mass_properties";
    accuracy_ok(OP, accuracy)?;
    if body.kind() != BodyKind::Solid {
        return Err(OpsError::InvalidInput {
            operation: OP,
            reason: "a sheet body encloses no volume".into(),
        });
    }
    let (r, size, noise) = reference(body);
    let acc = accuracy.max(noise);
    let (l2, l3) = (size * size, size * size * size);
    let (l4, l5) = (l3 * size, l3 * l2);
    // volume, first moments, second moments xx yy zz xy yz zx
    let scale = [l3, l4, l4, l4, l5, l5, l5, l5, l5, l5];
    let moments = |d: &SurfaceDerivs| {
        let p = d.p - r;
        let n = d.du.cross(d.dv);
        let q = p * p;
        let c = q * p;
        [
            p.dot(n) / 3.0,
            q.x * n.x / 2.0,
            q.y * n.y / 2.0,
            q.z * n.z / 2.0,
            c.x * n.x / 3.0,
            c.y * n.y / 3.0,
            c.z * n.z / 3.0,
            (q.x * p.y * n.x + p.x * q.y * n.y) / 4.0,
            (q.y * p.z * n.y + p.y * q.z * n.z) / 4.0,
            (q.z * p.x * n.z + p.z * q.x * n.x) / 4.0,
        ]
    };
    let mut sum = [0.0; 10];
    let mut area = 0.0;
    for face in body.face_ids() {
        let flux = integrate_face(body, face, acc, scale, &moments).map_err(topo(OP))?;
        // The face normal is opposite to du x dv on a reversed face.
        let sign = if body.face(face).is_some_and(|f| f.reversed) {
            -1.0
        } else {
            1.0
        };
        for i in 0..10 {
            sum[i] += sign * flux[i];
        }
        let [a] = integrate_face(body, face, acc, [l2], &area_element).map_err(topo(OP))?;
        area += a;
    }
    let volume = sum[0];
    if !(volume > 0.0 && volume.is_finite()) {
        return Err(topo(OP)(TopoError::Integration(Entity::Body)));
    }
    let c = DVec3::new(sum[1], sum[2], sum[3]) / volume;
    // Second moments about the centroid.
    let xx = sum[4] - volume * c.x * c.x;
    let yy = sum[5] - volume * c.y * c.y;
    let zz = sum[6] - volume * c.z * c.z;
    let xy = sum[7] - volume * c.x * c.y;
    let yz = sum[8] - volume * c.y * c.z;
    let zx = sum[9] - volume * c.z * c.x;
    let inertia = DMat3::from_cols(
        DVec3::new(yy + zz, -xy, -zx),
        DVec3::new(-xy, zz + xx, -yz),
        DVec3::new(-zx, -yz, xx + yy),
    );
    let (principal_moments, principal_axes) = symmetric_eigen(inertia);
    Ok(MassProps {
        volume,
        area,
        centroid: r + c,
        inertia,
        principal_moments,
        principal_axes,
    })
}

/// Cyclic Jacobi iteration for a symmetric matrix: eigenvalues ascending and a
/// right-handed matrix of eigenvectors.
fn symmetric_eigen(m: DMat3) -> (DVec3, DMat3) {
    let mut a = [
        m.x_axis.to_array(),
        m.y_axis.to_array(),
        m.z_axis.to_array(),
    ];
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let scale: f64 = a.iter().flatten().map(|x| x.abs()).fold(0.0, f64::max);
    for _ in 0..JACOBI_SWEEPS {
        let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
        if off <= f64::EPSILON * scale {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q] == 0.0 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = theta.signum() / (theta.abs() + theta.hypot(1.0));
            let c = 1.0 / t.hypot(1.0);
            let s = t * c;
            for row in &mut a {
                let (x, y) = (row[p], row[q]);
                row[p] = c * x - s * y;
                row[q] = s * x + c * y;
            }
            for k in 0..3 {
                let (x, y) = (a[p][k], a[q][k]);
                a[p][k] = c * x - s * y;
                a[q][k] = s * x + c * y;
            }
            for k in 0..3 {
                let (x, y) = (v[p][k], v[q][k]);
                v[p][k] = c * x - s * y;
                v[q][k] = s * x + c * y;
            }
        }
    }
    let mut order = [0, 1, 2];
    order.sort_by(|&i, &j| a[i][i].total_cmp(&a[j][j]));
    let values = DVec3::from_array(order.map(|i| a[i][i]));
    let [x, y, _] = order.map(|i| DVec3::from_array(v[i]));
    (values, DMat3::from_cols(x, y, x.cross(y)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jacobi_diagonalises() {
        let m = DMat3::from_cols(
            DVec3::new(4.0, 1.0, -2.0),
            DVec3::new(1.0, 3.0, 0.5),
            DVec3::new(-2.0, 0.5, 5.0),
        );
        let (w, v) = symmetric_eigen(m);
        let back = v * DMat3::from_diagonal(w) * v.transpose();
        assert!(back.abs_diff_eq(m, 1e-13));
        assert!(w.x <= w.y && w.y <= w.z);
        assert!((v.determinant() - 1.0).abs() < 1e-14);
    }

    #[test]
    fn jacobi_handles_repeated_and_zero_matrices() {
        let (w, v) = symmetric_eigen(DMat3::from_diagonal(DVec3::splat(2.0)));
        assert_eq!(w, DVec3::splat(2.0));
        assert_eq!(v, DMat3::IDENTITY);
        assert_eq!(symmetric_eigen(DMat3::ZERO).0, DVec3::ZERO);
    }
}
