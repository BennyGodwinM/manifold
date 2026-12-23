//! Similarity transforms of bodies.

use mf_geom::ParamCurve;
use mf_math::{DAffine2, DMat3, DMat4, DVec2, DVec3, Tol, Transform};

use crate::body::{Body, BodyData, periods};
use crate::error::TopoError;
use crate::ids::{CoedgeId, Entity, FaceId};

impl Body {
    /// The mirror image of the body in the plane through `point` with normal
    /// `normal`: [`transformed`](Self::transformed) by that reflection, so
    /// analytic surfaces stay analytic and normals still point outwards.
    pub fn mirrored(&self, point: DVec3, normal: DVec3, tol: &Tol) -> Result<Body, TopoError> {
        self.transformed(&reflection(point, normal, tol)?, tol)
    }

    /// The body moved by a rigid motion, uniform scale or mirror, checked
    /// against `tol`. Under a mirror every loop is turned round so that the
    /// winding conventions still hold; ids and names are preserved.
    pub fn transformed(&self, t: &Transform, tol: &Tol) -> Result<Body, TopoError> {
        if !t.is_uniform_scale(tol) {
            return Err(TopoError::NotSimilarity);
        }
        let mirror = t.is_mirror();
        let mut d: BodyData = self.data.clone();
        for v in &mut d.vertices {
            v.point = t.point(v.point);
        }
        for (i, e) in d.edges.iter_mut().enumerate() {
            let at = Entity::Edge(crate::ids::EdgeId::from_index(i));
            let curve = e
                .curve
                .transformed(t, tol)
                .map_err(|source| TopoError::Geometry { entity: at, source })?;
            e.range.lo = e.curve.transformed_param(e.range.lo, t, tol);
            e.range.hi = e.curve.transformed_param(e.range.hi, t, tol);
            e.curve = curve;
        }
        for i in 0..d.faces.len() {
            let id = FaceId::from_index(i);
            let at = Entity::Face(id);
            let geom = |source| TopoError::Geometry { entity: at, source };
            let old = &self.data.faces[i].surface;
            let surface = old.transformed(t, tol).map_err(geom)?;
            // The parameter map is affine: recover it from three points.
            let map = |u: f64, v: f64| {
                let (a, b) = old.transformed_params(t, tol, u, v);
                DVec2::new(a, b)
            };
            let origin = map(0.0, 0.0);
            let m = DAffine2::from_cols(map(1.0, 0.0) - origin, map(0.0, 1.0) - origin, origin);
            let coedges: Vec<CoedgeId> = d.faces[i]
                .loops
                .iter()
                .flat_map(|&l| self.coedges_of_loop(l))
                .collect();
            for &c in &coedges {
                let c = &mut d.coedges[c.index()];
                let curve = c.pcurve.transformed(&m, tol).map_err(geom)?;
                c.pcurve_range.lo = c.pcurve.transformed_param(c.pcurve_range.lo, &m, tol);
                c.pcurve_range.hi = c.pcurve.transformed_param(c.pcurve_range.hi, &m, tol);
                c.pcurve = curve;
                if mirror {
                    let hi = c.pcurve.reversed_param(c.pcurve_range.lo);
                    c.pcurve_range.lo = c.pcurve.reversed_param(c.pcurve_range.hi);
                    c.pcurve_range.hi = hi;
                    c.pcurve = c.pcurve.reversed();
                    std::mem::swap(&mut c.next, &mut c.prev);
                    if c.edge.is_some() {
                        c.reversed = !c.reversed;
                    }
                }
            }
            // Bring periodic parameters back to start within the first period.
            let (pu, pv) = periods(&surface);
            d.faces[i].surface = surface;
            let mut low = DVec2::INFINITY;
            for &c in &coedges {
                let c = &d.coedges[c.index()];
                let b = c.pcurve.bounding_box(c.pcurve_range).map_err(geom)?;
                low = low.min(b.min);
            }
            let back =
                |x: f64, p: Option<f64>| p.map_or(0.0, |p| -((x + tol.angular) / p).floor() * p);
            let shift = DVec2::new(back(low.x, pu), back(low.y, pv));
            if shift != DVec2::ZERO {
                let m = DAffine2::from_translation(shift);
                for &c in &coedges {
                    let c = &mut d.coedges[c.index()];
                    c.pcurve = c.pcurve.transformed(&m, tol).map_err(geom)?;
                }
            }
        }
        let out = Body::try_from(d)?;
        let defects = out.check(tol);
        if defects.is_empty() {
            Ok(out)
        } else {
            Err(TopoError::Invalid(defects))
        }
    }
}

/// The reflection in the plane through `point` with normal `normal`.
///
/// # Errors
/// The normal gives no direction.
pub fn reflection(point: DVec3, normal: DVec3, tol: &Tol) -> Result<Transform, TopoError> {
    let n = normal.try_normalize().ok_or(TopoError::NotSimilarity)?;
    // I - 2 n n^T, about `point`.
    let image = |axis: DVec3, along: f64| axis - n * (2.0 * along);
    let linear = DMat3::from_cols(
        image(DVec3::X, n.x),
        image(DVec3::Y, n.y),
        image(DVec3::Z, n.z),
    );
    let mut m = DMat4::from_mat3(linear);
    m.w_axis = (n * (2.0 * n.dot(point))).extend(1.0);
    Transform::from_mat4(m, tol).map_err(|_| TopoError::NotSimilarity)
}
