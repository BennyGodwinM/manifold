//! The two surfaces of the general method and Newton correction onto both.
//!
//! Unknowns are a space point for two analytic surfaces (no parametric
//! singularities), the parameters of the NURBS surface for NURBS against
//! analytic, and both parameter pairs for two NURBS surfaces.

use mf_math::{DVec2, DVec3, Tol};

use super::newton::{ROWS, Residual, Vector, root};
use super::side::Side;

/// Smallest ratio of the metric determinant to its diagonal product at which
/// the surface's tangent directions can be told apart (rounding noise).
const METRIC_RANK: f64 = 1e-20;
/// Residual asked of the root finder, as a share of the model scale: a few
/// thousand rounding units, the best `f64` delivers.
const ROOT_GOAL: f64 = 1e-12;
/// Sine of the angle between two unit normals below which their cross product
/// holds no direction.
const NO_DIRECTION: f64 = 1e-9;

/// Residual accepted after correction, as a fraction of the tolerance.
const ACCEPT: f64 = 0.02;
/// Sine of the largest angle between the normals along a tangent curve.
pub(crate) const ALIGNED: f64 = 1e-5;

pub(crate) struct Pair {
    /// The first is at least as complex as the second.
    pub sides: [Side; 2],
    pub tol: Tol,
    pub max_iterations: usize,
    pub max_nodes: usize,
    /// Size of the region where the surfaces can meet.
    pub scale: f64,
    /// Longest step.
    pub step: f64,
    /// Unknowns that are NURBS parameters with knot lines where the surface
    /// has a crease: `(index, value)`.
    pub creases: Vec<(usize, f64)>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Point {
    pub x: Vector,
    pub p: DVec3,
    pub uv: [DVec2; 2],
    pub n: [DVec3; 2],
}

/// How a curve is followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    /// The surfaces cross: the tangent is along `n0 x n1`.
    Crossing,
    /// The surfaces are tangent along the curve.
    Touching,
}

impl Pair {
    pub fn unknowns(&self) -> usize {
        match (self.sides[0].is_nurbs(), self.sides[1].is_nurbs()) {
            (false, _) => 3,
            (true, false) => 2,
            (true, true) => 4,
        }
    }

    pub fn unknown_scale(&self) -> Vector {
        let mut out = [self.scale; 4];
        let mut i = 0;
        for side in &self.sides {
            if side.is_nurbs() {
                out[i] = side.u.length();
                out[i + 1] = side.v.length();
                i += 2;
            }
        }
        out
    }

    pub fn space(&self, x: Vector) -> DVec3 {
        if self.sides[0].is_nurbs() {
            self.sides[0].extended(DVec2::new(x[0], x[1])).0
        } else {
            DVec3::new(x[0], x[1], x[2])
        }
    }

    pub fn normals(&self, x: Vector) -> [DVec3; 2] {
        let p = self.space(x);
        let normal = |i: usize| {
            let side = &self.sides[i];
            match side.field(p) {
                Some(f) => f.grad.normalize_or_zero(),
                None => side.normal(DVec2::new(x[2 * i], x[2 * i + 1])),
            }
        };
        [normal(0), normal(1)]
    }

    /// Residual of "on both surfaces"; returns the number of rows.
    pub fn on_both(&self, x: Vector, r: &mut Residual) -> usize {
        match (self.sides[0].is_nurbs(), self.sides[1].is_nurbs()) {
            (false, _) => {
                let p = DVec3::new(x[0], x[1], x[2]);
                for i in 0..2 {
                    r[i] = self.sides[i].field(p).map_or(0.0, |f| f.g);
                }
                2
            }
            (true, false) => {
                r[0] = self.sides[1].field(self.space(x)).map_or(0.0, |f| f.g);
                1
            }
            (true, true) => {
                let d = self.space(x) - self.sides[1].extended(DVec2::new(x[2], x[3])).0;
                r[..3].copy_from_slice(&d.to_array());
                3
            }
        }
    }

    /// Distance between the surfaces at an unknown vector.
    pub fn gap(&self, x: Vector) -> f64 {
        let mut r = [0.0; ROWS];
        let n = self.on_both(x, &mut r);
        r[..n].iter().map(|v| v * v).sum::<f64>().sqrt()
    }

    /// The point at `x`, with analytic parameters continued from `near`.
    pub fn point(&self, x: Vector, near: Option<[DVec2; 2]>) -> Point {
        let p = self.space(x);
        let uv = |i: usize| {
            let side = &self.sides[i];
            let raw = if side.is_nurbs() {
                DVec2::new(x[2 * i], x[2 * i + 1])
            } else {
                side.params(p)
            };
            match near {
                Some(n) => side.unwrap(raw, n[i]),
                None => side.place(raw).unwrap_or(raw),
            }
        };
        Point {
            x,
            p,
            uv: [uv(0), uv(1)],
            n: self.normals(x),
        }
    }

    /// Unknowns near `from` moved by `delta` in space.
    pub fn predict(&self, from: &Point, delta: DVec3) -> Vector {
        let mut x = from.x;
        if !self.sides[0].is_nurbs() {
            let p = from.p + delta;
            (x[0], x[1], x[2]) = (p.x, p.y, p.z);
            return x;
        }
        for i in 0..2 {
            let side = &self.sides[i];
            if !side.is_nurbs() {
                continue;
            }
            let (_, du, dv) = side.extended(from.uv[i]);
            let (a, b, c) = (du.dot(du), du.dot(dv), dv.dot(dv));
            let det = a * c - b * b;
            if det > METRIC_RANK * a * c {
                let (g, h) = (delta.dot(du), delta.dot(dv));
                x[2 * i] += (c * g - b * h) / det;
                x[2 * i + 1] += (a * h - b * g) / det;
            }
        }
        x
    }

    /// The point at parameters of the given unknowns.
    pub fn unknowns_at(&self, p: DVec3, uv: [DVec2; 2]) -> Vector {
        let mut x = [0.0; 4];
        if !self.sides[0].is_nurbs() {
            (x[0], x[1], x[2]) = (p.x, p.y, p.z);
        }
        for i in 0..2 {
            if self.sides[i].is_nurbs() {
                (x[2 * i], x[2 * i + 1]) = (uv[i].x, uv[i].y);
            }
        }
        x
    }

    /// Newton correction onto both surfaces, optionally onto the plane through
    /// `plane.0` with normal `plane.1`.
    pub fn correct(
        &self,
        x0: Vector,
        mode: Mode,
        plane: Option<(DVec3, DVec3)>,
        near: Option<[DVec2; 2]>,
    ) -> Option<Point> {
        let f = |x: Vector| {
            let mut r = [0.0; ROWS];
            let mut n = self.on_both(x, &mut r);
            if mode == Mode::Touching {
                let [a, b] = self.normals(x);
                r[n..n + 3].copy_from_slice(&(a.cross(b) * self.scale).to_array());
                n += 3;
            }
            if let Some((origin, normal)) = plane {
                r[n] = (self.space(x) - origin).dot(normal);
            }
            r
        };
        let goal = ROOT_GOAL * self.scale.max(1.0);
        let found = root(
            self.unknowns(),
            f,
            x0,
            self.unknown_scale(),
            goal,
            self.max_iterations,
        );
        let on_plane =
            plane.is_none_or(|(o, n)| (self.space(found.x) - o).dot(n).abs() <= self.tol.linear);
        let limit = match mode {
            Mode::Crossing => ACCEPT * self.tol.linear,
            Mode::Touching => self.tol.linear,
        };
        if !(self.gap(found.x) <= limit && on_plane) {
            return None;
        }
        let point = self.point(found.x, near);
        if mode == Mode::Touching && point.n[0].cross(point.n[1]).length() > ALIGNED {
            return None;
        }
        Some(point)
    }

    /// Newton correction onto both surfaces with one unknown held.
    pub fn correct_held(&self, mut x0: Vector, (index, value): (usize, f64)) -> Option<Vector> {
        x0[index] = value;
        let scale = self.unknown_scale();
        let f = |x: Vector| {
            let mut r = [0.0; ROWS];
            let n = self.on_both(x, &mut r);
            r[n] = (x[index] - value) * self.scale / scale[index];
            r
        };
        let goal = ROOT_GOAL * self.scale.max(1.0);
        let found = root(self.unknowns(), f, x0, scale, goal, self.max_iterations);
        let mut x = found.x;
        x[index] = value;
        (self.gap(x) <= ACCEPT * self.tol.linear).then_some(x)
    }

    /// Crossing direction at a point, along `like`; `None` if tangent.
    pub fn tangent(&self, at: &Point, like: DVec3) -> Option<DVec3> {
        let c = at.n[0].cross(at.n[1]);
        if c.length() <= NO_DIRECTION {
            return None;
        }
        let d = c.normalize();
        Some(if d.dot(like) < 0.0 { -d } else { d })
    }

    /// Whether the point lies inside both rectangles.
    pub fn inside(&self, at: &Point) -> bool {
        (0..2).all(|i| self.sides[i].shift_into(at.uv[i]).is_some())
    }

    /// Point of the curve between two, at fraction `t` of the chord.
    pub fn between(&self, a: &Point, b: &Point, t: f64, mode: Mode) -> Option<Point> {
        let chord = b.p - a.p;
        let normal = chord.try_normalize()?;
        let pred = a.p + chord * t;
        let near = [a.uv[0].lerp(b.uv[0], t), a.uv[1].lerp(b.uv[1], t)];
        let x0 = self.predict(a, chord * t);
        self.correct(x0, mode, Some((pred, normal)), Some(near))
    }
}
