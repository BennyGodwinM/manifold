//! Mass properties summed from per-face integrals that are kept with the
//! faces. A face an operation carries over unchanged shares its cached
//! geometry between the two solids, and its integrals are found again by that,
//! so measuring after a change integrates only the faces the change made.
//!
//! Each face is integrated about its own centre; the moments about any other
//! point follow exactly from the monomials kept, so the sum over a shell is
//! what integrating the whole shell about its centre gives.

mod flat;

use std::collections::HashMap;
use std::sync::Arc;

use mf_geom::SurfaceDerivs;
use mf_math::{Aabb3, DMat3, DVec3};
use mf_topo::integrate::integrate_face;
use mf_topo::{Body, BodyKind, FaceGeometry, FaceId};
use rayon::prelude::*;

/// Integrals kept per face: the vector area (3), `p_i n_j` (9), `p_i^2 n_i`
/// (3), `p_i p_j n_i` and `p_i p_j n_j` (6), `p_i^3 n_i` (3), `p_i^2 p_j n_i`
/// and `p_i p_j^2 n_j` (6), with `j` the axis after `i`, and the area.
const TERMS: usize = 31;
/// Faces remembered before all are forgotten.
const MAX_FACES: usize = 500_000;

/// What [`Faces::properties`] finds of a solid of unit density.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Props {
    pub volume: f64,
    pub area: f64,
    pub centroid: DVec3,
    /// About the centroid, in world axes.
    pub inertia: DMat3,
}

#[derive(Debug, Clone, Copy)]
struct Terms {
    centre: DVec3,
    /// Not yet signed by the sense of the face.
    value: [f64; TERMS],
}

/// The integrals of faces met so far.
#[derive(Debug, Default)]
pub(crate) struct Faces {
    /// By the address of the face's cached geometry, which the entry holds so
    /// that the address stays its own.
    kept: HashMap<usize, (Arc<FaceGeometry>, u64, Terms)>,
}

fn size_and_noise(b: Aabb3) -> (DVec3, f64, f64) {
    let centre = b.center();
    let size = b.diagonal().length().max(f64::MIN_POSITIVE);
    (
        centre,
        size,
        64.0 * f64::EPSILON * (1.0 + centre.length() / size),
    )
}

fn integrand(d: &SurfaceDerivs, centre: DVec3) -> [f64; TERMS] {
    let p = (d.p - centre).to_array();
    let cross = d.du.cross(d.dv);
    let n = cross.to_array();
    let mut out = [0.0; TERMS];
    for i in 0..3 {
        let j = (i + 1) % 3;
        out[i] = n[i];
        for k in 0..3 {
            out[3 + 3 * i + k] = p[i] * n[k];
        }
        let square = p[i] * p[i];
        out[12 + i] = square * n[i];
        out[15 + i] = p[i] * p[j] * n[i];
        out[18 + i] = p[i] * p[j] * n[j];
        out[21 + i] = square * p[i] * n[i];
        out[24 + i] = square * p[j] * n[i];
        out[27 + i] = p[i] * p[j] * p[j] * n[j];
    }
    out[30] = cross.length();
    out
}

fn integrate(body: &Body, face: FaceId, bounds: Aabb3, accuracy: f64) -> Option<Terms> {
    let (centre, l, noise) = size_and_noise(bounds);
    let (l2, l3) = (l * l, l * l * l);
    let (l4, l5) = (l3 * l, l3 * l2);
    let scale: [f64; TERMS] = std::array::from_fn(|i| match i {
        0..3 | 30 => l2,
        3..12 => l3,
        12..21 => l4,
        _ => l5,
    });
    let f = |d: &SurfaceDerivs| integrand(d, centre);
    let value = match flat::integrate(body, face, &f) {
        Some(value) => value,
        None => integrate_face(body, face, accuracy.max(noise), scale, &f).ok()?,
    };
    Some(Terms { centre, value })
}

/// Signed volume, first and second moments (xx yy zz xy yz zx) of a face about
/// `r`, as the flux of the fields whose sum over a closed shell gives them.
fn about(t: &Terms, r: DVec3) -> [f64; 10] {
    let v = &t.value;
    let d = (t.centre - r).to_array();
    let p = |i: usize, k: usize| v[3 + 3 * i + k];
    let mut out = [0.0; 10];
    for i in 0..3 {
        let j = (i + 1) % 3;
        let (n, a, b) = (v[i], d[i], d[j]);
        out[0] += (p(i, i) + a * n) / 3.0;
        out[1 + i] = (v[12 + i] + 2.0 * a * p(i, i) + a * a * n) / 2.0;
        out[4 + i] =
            (v[21 + i] + 3.0 * a * v[12 + i] + 3.0 * a * a * p(i, i) + a * a * a * n) / 3.0;
        // (x+a)^2 (y+b) n_x and (x+a) (y+b)^2 n_y.
        let first = v[24 + i]
            + b * v[12 + i]
            + 2.0 * a * v[15 + i]
            + 2.0 * a * b * p(i, i)
            + a * a * p(j, i)
            + a * a * b * n;
        let nj = v[j];
        let second = v[27 + i]
            + a * v[12 + j]
            + 2.0 * b * v[18 + i]
            + 2.0 * a * b * p(j, j)
            + b * b * p(i, j)
            + a * b * b * nj;
        out[7 + i] = (first + second) / 4.0;
    }
    out
}

impl Faces {
    /// Volume, area, centroid and inertia of a solid, each to about the
    /// relative `accuracy`; `None` for a sheet or where it cannot be found.
    pub(crate) fn properties(&mut self, body: &Body, accuracy: f64) -> Option<Props> {
        if body.kind() != BodyKind::Solid || !(accuracy > 0.0 && accuracy < 1.0) {
            return None;
        }
        if self.kept.len() > MAX_FACES {
            self.kept.clear();
        }
        let asked = accuracy.to_bits();
        let faces: Vec<(FaceId, Arc<FaceGeometry>)> = body
            .face_ids()
            .map(|f| Some((f, body.shared_face_geometry(f)?)))
            .collect::<Option<_>>()?;
        let address = |g: &Arc<FaceGeometry>| Arc::as_ptr(g) as usize;
        let missing: Vec<&(FaceId, Arc<FaceGeometry>)> = faces
            .iter()
            .filter(|(_, g)| self.kept.get(&address(g)).is_none_or(|k| k.1 != asked))
            .collect();
        let made: Vec<Option<Terms>> = missing
            .par_iter()
            .map(|(f, g)| integrate(body, *f, g.bounds(), accuracy))
            .collect();
        for ((_, g), terms) in missing.into_iter().zip(made) {
            self.kept.insert(address(g), (Arc::clone(g), asked, terms?));
        }
        let terms = |f: FaceId| {
            let g = &faces.get(f.index())?.1;
            Some(self.kept.get(&address(g))?.2)
        };
        sum(body, &terms)
    }
}

/// Shell by shell, each about its own centre, so that lumps far apart do not
/// loosen each other's accuracy.
fn sum(body: &Body, terms: &dyn Fn(FaceId) -> Option<Terms>) -> Option<Props> {
    let r = body.bounding_box().center();
    let mut total = [0.0; 10];
    let mut area = 0.0;
    for shell in body.shell_ids() {
        let centre = body.shell_bounding_box(shell).center();
        let mut m = [0.0; 10];
        for &face in body.faces_of_shell(shell) {
            let t = terms(face)?;
            // The face normal is opposite to du x dv on a reversed face.
            let sign = if body.face(face)?.reversed { -1.0 } else { 1.0 };
            for (to, x) in m.iter_mut().zip(about(&t, centre)) {
                *to += sign * x;
            }
            area += t.value[30];
        }
        let d = centre - r;
        let v = m[0];
        total[0] += v;
        for i in 0..3 {
            let j = (i + 1) % 3;
            total[1 + i] += m[1 + i] + v * d[i];
            total[4 + i] += m[4 + i] + 2.0 * d[i] * m[1 + i] + v * d[i] * d[i];
            total[7 + i] += m[7 + i] + d[i] * m[1 + j] + d[j] * m[1 + i] + v * d[i] * d[j];
        }
    }
    let volume = total[0];
    if !(volume > 0.0 && volume.is_finite()) {
        return None;
    }
    let c = DVec3::new(total[1], total[2], total[3]) / volume;
    // Second moments about the centroid.
    let xx = total[4] - volume * c.x * c.x;
    let yy = total[5] - volume * c.y * c.y;
    let zz = total[6] - volume * c.z * c.z;
    let xy = total[7] - volume * c.x * c.y;
    let yz = total[8] - volume * c.y * c.z;
    let zx = total[9] - volume * c.z * c.x;
    Some(Props {
        volume,
        area,
        centroid: r + c,
        inertia: DMat3::from_cols(
            DVec3::new(yy + zz, -xy, -zx),
            DVec3::new(-xy, zz + xx, -yz),
            DVec3::new(-zx, -yz, xx + yy),
        ),
    })
}
