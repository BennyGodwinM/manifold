//! Mass properties computed exactly from the boundary representation.
//!
//! By the divergence theorem every volume integral of a monomial is a flux
//! through the faces, which [`mf_topo::integrate`] evaluates on the exact
//! surfaces.

use mf_geom::{ParamCurve, SurfaceDerivs};
use mf_math::{Aabb3, DMat3, DVec3, Tol};
use mf_topo::integrate::integrate_face;
use mf_topo::{Body, BodyKind, EdgeId, Entity, FaceId, ShellId, TopoError};

use crate::error::OpsError;

use crate::reason::Reason;

/// Rounding noise of an integrand, in units of the last place of one.
const NOISE_ULPS: f64 = 64.0;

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
            reason: Reason::BadAccuracy { accuracy },
        })
    }
}

/// Centre, size and rounding noise used to keep the integrals over a box well
/// conditioned.
fn reference(b: Aabb3) -> (DVec3, f64, f64) {
    let centre = b.center();
    let size = b.diagonal().length().max(f64::MIN_POSITIVE);
    let noise = NOISE_ULPS * f64::EPSILON * (1.0 + centre.length() / size);
    (centre, size, noise)
}

fn area_element(d: &SurfaceDerivs) -> [f64; 1] {
    [d.du.cross(d.dv).length()]
}

/// Area of one face, to the relative `accuracy`.
pub fn face_area(body: &Body, face: FaceId, accuracy: f64) -> Result<f64, OpsError> {
    const OP: &str = "face_area";
    accuracy_ok(OP, accuracy)?;
    let shell = body.face(face).map_or(ShellId(0), |f| f.shell);
    let (_, size, noise) = reference(body.shell_bounding_box(shell));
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
    let e = body.edge(edge).ok_or(OpsError::InvalidInput {
        operation: OP,
        reason: Reason::NoSuchEdge { edge },
    })?;
    e.curve
        .length(e.range, tol)
        .map_err(|source| OpsError::Geometry {
            operation: OP,
            source,
        })
}

/// Integrals over one shell about its own reference point.
struct ShellMoments {
    centre: DVec3,
    /// Signed volume, first moments, then second moments xx yy zz xy yz zx.
    moments: [f64; 10],
    area: f64,
}

fn shell_moments(body: &Body, shell: ShellId, accuracy: f64) -> Result<ShellMoments, OpsError> {
    const OP: &str = "mass_properties";
    let (r, size, noise) = reference(body.shell_bounding_box(shell));
    let acc = accuracy.max(noise);
    let (l2, l3) = (size * size, size * size * size);
    let (l4, l5) = (l3 * size, l3 * l2);
    let scale = [l3, l4, l4, l4, l5, l5, l5, l5, l5, l5];
    let integrand = |d: &SurfaceDerivs| {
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
    let mut out = ShellMoments {
        centre: r,
        moments: [0.0; 10],
        area: 0.0,
    };
    for &face in body.faces_of_shell(shell) {
        let flux = integrate_face(body, face, acc, scale, &integrand).map_err(topo(OP))?;
        // The face normal is opposite to du x dv on a reversed face.
        let sign = if body.face(face).is_some_and(|f| f.reversed) {
            -1.0
        } else {
            1.0
        };
        for i in 0..10 {
            out.moments[i] += sign * flux[i];
        }
        let [a] = integrate_face(body, face, acc, [l2], &area_element).map_err(topo(OP))?;
        out.area += a;
    }
    Ok(out)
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
            reason: Reason::SheetNoVolume,
        });
    }
    let r = body.bounding_box().center();
    let mut sum = [0.0; 10];
    let mut area = 0.0;
    // Shell by shell, each about its own centre, so that lumps far apart do
    // not loosen each other's accuracy.
    for shell in body.shell_ids() {
        let part = shell_moments(body, shell, accuracy)?;
        let (d, m) = (part.centre - r, part.moments);
        let v = m[0];
        sum[0] += v;
        for i in 0..3 {
            let j = (i + 1) % 3;
            sum[1 + i] += m[1 + i] + v * d[i];
            sum[4 + i] += m[4 + i] + 2.0 * d[i] * m[1 + i] + v * d[i] * d[i];
            sum[7 + i] += m[7 + i] + d[i] * m[1 + j] + d[j] * m[1 + i] + v * d[i] * d[j];
        }
        area += part.area;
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
