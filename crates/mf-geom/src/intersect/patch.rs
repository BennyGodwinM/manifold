//! Bezier patches of a NURBS surface with their bounds.

use mf_math::{Aabb3, DVec3, Interval, Tol};

use super::piece::halve;
use super::solve::{Eval, minimise};
use crate::nurbs::ops::Hom;
use crate::surface::{NurbsSurface, ParamSurface};

/// A gap this small a share of the linear tolerance is as good as touching:
/// further starting points cannot change the answer.
const SETTLED_GAP: f64 = 1e-3;

#[derive(Clone)]
pub(crate) struct Patch {
    pub u: Interval,
    pub v: Interval,
    /// Counts of control points; `net` has `u` outer.
    nu: usize,
    nv: usize,
    net: Vec<Hom<DVec3>>,
    pub points: Vec<DVec3>,
    pub bounds: Aabb3,
    /// Unit mean normal, zero if none can be found.
    pub normal: DVec3,
    /// Largest angle between a control-net cell normal and `normal`.
    pub spread: f64,
    /// Thickness of the control points measured along `normal`.
    pub thickness: f64,
}

impl Patch {
    fn new(u: Interval, v: Interval, (nu, nv): (usize, usize), net: Vec<Hom<DVec3>>) -> Self {
        let points: Vec<DVec3> = net.iter().map(|h| h.point()).collect();
        let at = |i: usize, j: usize| points[i * nv + j];
        let mut cells = Vec::new();
        for i in 0..nu - 1 {
            for j in 0..nv - 1 {
                let n = (at(i + 1, j + 1) - at(i, j)).cross(at(i, j + 1) - at(i + 1, j));
                if let Some(n) = n.try_normalize() {
                    cells.push(n);
                }
            }
        }
        let normal = cells.iter().sum::<DVec3>().normalize_or_zero();
        let spread = if normal == DVec3::ZERO {
            std::f64::consts::PI
        } else {
            cells
                .iter()
                .map(|n| n.cross(normal).length().atan2(n.dot(normal)))
                .fold(0.0, f64::max)
        };
        let (lo, hi) = extent(&points, normal);
        Patch {
            u,
            v,
            nu,
            nv,
            bounds: Aabb3::from_points(points.iter().copied()),
            net,
            points,
            normal,
            spread,
            thickness: hi - lo,
        }
    }

    pub fn size(&self) -> f64 {
        self.bounds.diagonal().length()
    }

    /// Halves across the direction with the longer control polygons.
    pub fn split(&self) -> [Patch; 2] {
        let (nu, nv) = (self.nu, self.nv);
        let at = |i: usize, j: usize| self.points[i * nv + j];
        let long_u = (0..nv)
            .map(|j| (1..nu).map(|i| at(i, j).distance(at(i - 1, j))).sum())
            .fold(0.0, f64::max);
        let long_v: f64 = (0..nu)
            .map(|i| (1..nv).map(|j| at(i, j).distance(at(i, j - 1))).sum())
            .fold(0.0, f64::max);
        let in_u = long_u >= long_v;
        let (mut low, mut high) = (self.net.clone(), self.net.clone());
        let (lanes, len) = if in_u { (nv, nu) } else { (nu, nv) };
        for lane in 0..lanes {
            let index = |k: usize| if in_u { k * nv + lane } else { lane * nv + k };
            let row: Vec<_> = (0..len).map(|k| self.net[index(k)]).collect();
            let (a, b) = halve(&row);
            for k in 0..len {
                low[index(k)] = a[k];
                high[index(k)] = b[k];
            }
        }
        let cut = |i: Interval| {
            (
                Interval {
                    lo: i.lo,
                    hi: i.mid(),
                },
                Interval {
                    lo: i.mid(),
                    hi: i.hi,
                },
            )
        };
        if in_u {
            let (a, b) = cut(self.u);
            [
                Patch::new(a, self.v, (nu, nv), low),
                Patch::new(b, self.v, (nu, nv), high),
            ]
        } else {
            let (a, b) = cut(self.v);
            [
                Patch::new(self.u, a, (nu, nv), low),
                Patch::new(self.u, b, (nu, nv), high),
            ]
        }
    }
}

/// Range of the points along a direction.
pub(crate) fn extent(points: &[DVec3], axis: DVec3) -> (f64, f64) {
    points
        .iter()
        .map(|p| p.dot(axis))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x), hi.max(x))
        })
}

pub(crate) fn patches(surface: &NurbsSurface) -> Vec<Patch> {
    surface
        .bezier_patches()
        .iter()
        .map(|s| {
            let (u, v) = s.domain();
            let net = s
                .points()
                .iter()
                .enumerate()
                .map(|(i, &p)| Hom::new(p, s.weights().map_or(1.0, |w| w[i])))
                .collect();
            Patch::new(u, v, s.counts(), net)
        })
        .collect()
}

/// Closest `(u, v)` and distance to `p`, looking only in patches whose hull
/// comes within `reach` of it; `None` if there are none.
pub(crate) fn project(
    surface: &NurbsSurface,
    patches: &[Patch],
    p: DVec3,
    tol: &Tol,
    max_iter: usize,
) -> Option<((f64, f64), f64)> {
    let (du, dv) = surface.domain();
    let f = |x: [f64; 3]| {
        let s = surface.derivs(x[0], x[1]);
        let mut e = Eval::new(s.p - p);
        e.j[0] = s.du;
        e.j[1] = s.dv;
        e.k[0][0] = s.duu;
        e.k[0][1] = s.duv;
        e.k[1][1] = s.dvv;
        e
    };
    let mut best: Option<((f64, f64), f64)> = None;
    for q in patches {
        if !q.bounds.inflate(tol.linear).contains(p) {
            continue;
        }
        for (a, b) in [
            (1, 1),
            (0, 0),
            (0, 2),
            (2, 0),
            (2, 2),
            (0, 1),
            (2, 1),
            (1, 0),
            (1, 2),
        ] {
            let start = [
                q.u.lerp(0.5 * f64::from(a)),
                q.v.lerp(0.5 * f64::from(b)),
                0.0,
            ];
            let lo = [du.lo, dv.lo, 0.0];
            let hi = [du.hi, dv.hi, 0.0];
            let s = minimise(2, f, start, lo, hi, tol, max_iter);
            if best.is_none_or(|b| s.gap < b.1) {
                best = Some(((s.x[0], s.x[1]), s.gap));
            }
            if best.is_some_and(|b| b.1 <= SETTLED_GAP * tol.linear) {
                return best;
            }
        }
    }
    best
}
