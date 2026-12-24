//! Finding where the new surfaces meet at a vertex.

use mf_geom::{ParamCurve, ParamSurface, Surface};
use mf_math::{DMat3, DVec3, Tol};
use mf_topo::{Body, EdgeId, FaceId};

use super::Cx;

/// Sweeps allowed to the Jacobi eigenvalue iteration; it converges in a few.
const JACOBI_SWEEPS: usize = 32;

/// Off-diagonal size at which the Jacobi rotations of a 3x3 matrix of unit
/// normals are done: machine rounding.
const DIAGONAL: f64 = 1e-15;
/// Share of the tolerance below which a Newton step no longer moves the point.
const SETTLED: f64 = 1e-3;
/// Tolerances of angle within which two normals are the same constraint.
const SAME_NORMAL: f64 = 10.0;
/// Share of the tolerance within which a solved vertex lies on a surface.
const ON_SURFACE: f64 = 0.5;

/// Most Gauss-Newton steps for one vertex.
const STEPS: usize = 40;
/// Directions weaker than this (relative to the strongest) count as free.
const WEAK: f64 = 1e-10;

/// Signed distance of `p` from a surface, along its normal, and the unit
/// gradient.
pub(super) fn signed(surface: &Surface, p: DVec3, tol: &Tol) -> (f64, DVec3) {
    match surface {
        Surface::Plane(s) => {
            let f = s.frame();
            ((p - f.origin).dot(f.z), f.z)
        }
        Surface::Cylinder(s) => {
            let f = s.frame();
            let w = p - f.origin;
            let out = w - f.z * w.dot(f.z);
            let n = out.normalize_or_zero();
            (out.length() - s.radius(), n)
        }
        Surface::Sphere(s) => {
            let w = p - s.frame().origin;
            (w.length() - s.radius(), w.normalize_or_zero())
        }
        Surface::Cone(s) => {
            let f = s.frame();
            let w = p - f.origin;
            let h = w.dot(f.z);
            let out = w - f.z * h;
            let (sin, cos) = s.half_angle().sin_cos();
            let n = out.normalize_or_zero() * cos - f.z * sin;
            ((out.length() - s.radius_at(h)) * cos, n)
        }
        Surface::Torus(s) => {
            let f = s.frame();
            let w = p - f.origin;
            let out = (w - f.z * w.dot(f.z)).normalize_or_zero();
            let from = w - out * s.major();
            (from.length() - s.minor(), from.normalize_or_zero())
        }
        Surface::Nurbs(_) => {
            let r = surface.closest_point(p, tol);
            let n = surface.normal(r.u, r.v);
            ((p - r.point).dot(n), n)
        }
    }
}

/// The two faces of an edge along which they are tangent (same normal), at its
/// middle. A seam is not such an edge.
pub(super) fn tangent_edge(cx: &Cx, body: &Body, id: EdgeId) -> Option<[FaceId; 2]> {
    let [a, b] = body.faces_of_edge(id)[..] else {
        return None;
    };
    if a == b {
        return None;
    }
    let e = body.edge(id)?;
    let p = e.curve.eval(e.range.mid());
    let normal = |f: FaceId| {
        let face = body.face(f)?;
        let n = signed(&face.surface, p, cx.tol).1;
        Some(if face.reversed { -n } else { n })
    };
    let (m, n) = (normal(a)?, normal(b)?);
    (m.cross(n).length() <= SAME_NORMAL * cx.angle() && m.dot(n) > 0.0).then_some([a, b])
}

/// Eigenvalues and eigenvectors of a symmetric matrix by Jacobi rotations.
fn eigen(m: DMat3) -> ([f64; 3], [DVec3; 3]) {
    let mut a = m.to_cols_array_2d();
    let mut v = DMat3::IDENTITY.to_cols_array_2d();
    for _ in 0..JACOBI_SWEEPS {
        let mut off = 0.0;
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            let x = a[p][q];
            off += x.abs();
            if x == 0.0 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * x);
            let t = theta.signum() / (theta.abs() + theta.hypot(1.0));
            let c = 1.0 / t.hypot(1.0);
            let s = t * c;
            for row in &mut a {
                let (l, r) = (row[p], row[q]);
                row[p] = c * l - s * r;
                row[q] = s * l + c * r;
            }
            for k in 0..3 {
                let (l, r) = (a[p][k], a[q][k]);
                a[p][k] = c * l - s * r;
                a[q][k] = s * l + c * r;
            }
            for k in 0..3 {
                let (l, r) = (v[p][k], v[q][k]);
                v[p][k] = c * l - s * r;
                v[q][k] = s * l + c * r;
            }
        }
        if off <= DIAGONAL {
            break;
        }
    }
    ([a[0][0], a[1][1], a[2][2]], v.map(DVec3::from_array))
}

/// The least step `x` with `n . x = r` in the least-squares sense over rows
/// `(n, r)`, and the directions the rows leave free.
fn least_squares(rows: &[(DVec3, f64)]) -> (DVec3, Vec<DVec3>) {
    let mut m = DMat3::ZERO;
    let mut b = DVec3::ZERO;
    for &(n, r) in rows {
        m += DMat3::from_cols(n * n.x, n * n.y, n * n.z);
        b += n * r;
    }
    let (values, vectors) = eigen(m);
    let strongest = values.iter().fold(0.0_f64, |a, &v| a.max(v));
    let mut x = DVec3::ZERO;
    let mut free = Vec::new();
    for (value, axis) in values.into_iter().zip(vectors) {
        if value > WEAK * strongest.max(1.0) {
            x += axis * (axis.dot(b) / value);
        } else {
            free.push(axis);
        }
    }
    (x, free)
}

/// The point near `start` on all `surfaces`. Where they leave a direction free
/// (a seam or a tangent edge) the `guides` `(t, q)` ask for `t . (p - q) = 0`.
/// `None` if the surfaces have no common point there.
pub(super) fn meet(
    cx: &Cx,
    surfaces: &[&Surface],
    guides: &[(DVec3, DVec3)],
    start: DVec3,
) -> Option<DVec3> {
    let mut p = start;
    let small = SETTLED * cx.tol.linear;
    for _ in 0..STEPS {
        let rows: Vec<(DVec3, f64)> = surfaces
            .iter()
            .map(|s| {
                let (d, n) = signed(s, p, cx.tol);
                (n, -d)
            })
            .collect();
        let (mut step, free) = least_squares(&rows);
        if !free.is_empty() && !guides.is_empty() {
            // Solve the guides within the free directions only.
            let within: Vec<(DVec3, f64)> = guides
                .iter()
                .map(|&(t, q)| {
                    let row = free.iter().map(|&a| a * a.dot(t)).sum::<DVec3>();
                    (row, -t.dot(p + step - q))
                })
                .collect();
            let extra = least_squares(&within).0;
            step += free.iter().map(|&a| a * a.dot(extra)).sum::<DVec3>();
        }
        p += step;
        if !p.is_finite() {
            return None;
        }
        if step.length() <= small {
            break;
        }
    }
    surfaces
        .iter()
        .all(|s| signed(s, p, cx.tol).0.abs() <= ON_SURFACE * cx.tol.linear)
        .then_some(p)
}
