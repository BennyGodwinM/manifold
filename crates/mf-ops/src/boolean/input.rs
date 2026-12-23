//! The two operands flattened into one list of vertices, edges and faces.

use std::collections::BTreeMap;

use mf_geom::{Curve2, Curve3, ParamCurve, ParamSurface, Surface};
use mf_math::{Aabb3, DVec2, DVec3, Interval};
use mf_topo::{Body, FaceId, FaceName};

use super::Cx;
use crate::error::OpsError;

/// Vertices merged within the tolerance, on a grid so that the order of
/// insertion alone decides which point represents a cluster.
pub(crate) struct Pool {
    pub points: Vec<DVec3>,
    grid: BTreeMap<[i64; 3], Vec<usize>>,
    cell: f64,
    tol: f64,
}

impl Pool {
    fn new(tol: f64) -> Self {
        Pool {
            points: Vec::new(),
            grid: BTreeMap::new(),
            cell: 64.0 * tol,
            tol,
        }
    }

    fn key(&self, p: DVec3) -> [i64; 3] {
        (p / self.cell).floor().to_array().map(|x| x as i64)
    }

    /// The vertex within tolerance of `p`, adding `p` if there is none.
    pub fn add(&mut self, p: DVec3) -> usize {
        let k = self.key(p);
        let mut best: Option<(f64, usize)> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let near = [
                        k[0].saturating_add(dx),
                        k[1].saturating_add(dy),
                        k[2].saturating_add(dz),
                    ];
                    for &i in self.grid.get(&near).into_iter().flatten() {
                        let d = self.points[i].distance(p);
                        if d <= 2.0 * self.tol && best.is_none_or(|b| d < b.0) {
                            best = Some((d, i));
                        }
                    }
                }
            }
        }
        if let Some((_, i)) = best {
            return i;
        }
        self.points.push(p);
        self.grid.entry(k).or_default().push(self.points.len() - 1);
        self.points.len() - 1
    }
}

/// An edge of an operand.
pub(crate) struct EdgeIn {
    pub curve: Curve3,
    pub range: Interval,
    pub ends: [usize; 2],
    pub bounds: Aabb3,
}

/// One coedge of an input loop.
pub(crate) struct Use {
    /// Index into [`Model::edges`], or `None` for a degenerate coedge.
    pub edge: Option<usize>,
    /// Pool vertex of a degenerate coedge.
    pub vertex: usize,
    pub reversed: bool,
    pub pcurve: Curve2,
    pub range: Interval,
    /// Whole periods that make the loop continuous.
    pub shift: DVec2,
}

/// A face of an operand.
pub(crate) struct FaceIn {
    /// 0 for the first operand, 1 for the second.
    pub body: usize,
    pub id: FaceId,
    pub surface: Surface,
    pub reversed: bool,
    pub name: Option<FaceName>,
    /// Parameter rectangle of the outer loop.
    pub window: (Interval, Interval),
    pub bounds: Aabb3,
    pub loops: Vec<Vec<Use>>,
}

impl FaceIn {
    /// Edges bounding the face and whether each is a seam (used twice by it).
    pub fn edges(&self) -> BTreeMap<usize, bool> {
        let mut out = BTreeMap::new();
        for e in self.loops.iter().flatten().filter_map(|u| u.edge) {
            out.entry(e)
                .and_modify(|seam| *seam = true)
                .or_insert(false);
        }
        out
    }

    pub fn describe(&self) -> String {
        let body = if self.body == 0 { "first" } else { "second" };
        format!("face {} of the {body} body", self.id)
    }

    /// The window widened a little in non-periodic directions, so that a curve
    /// is never cut exactly where it meets the boundary.
    pub fn wide_window(&self, linear: f64) -> (Interval, Interval) {
        let (du, dv) = self.surface.domain();
        let widen = |r: Interval, d: Interval, period: Option<f64>| {
            let margin = 1e-3 * r.length() + 10.0 * linear;
            let mut out = Interval {
                lo: r.lo - margin,
                hi: r.hi + margin,
            };
            match period {
                Some(p) if out.length() > p => r,
                Some(_) => out,
                None => {
                    out = out.intersect(&d);
                    out
                }
            }
        };
        (
            widen(self.window.0, du, self.surface.period_u()),
            widen(self.window.1, dv, self.surface.period_v()),
        )
    }
}

pub(crate) struct Model {
    pub pool: Pool,
    pub edges: Vec<EdgeIn>,
    /// Faces of the first operand, then of the second.
    pub faces: Vec<FaceIn>,
}

fn broken(cx: &Cx) -> OpsError {
    OpsError::InvalidInput {
        operation: cx.op,
        reason: "an input body is inconsistent".to_owned(),
    }
}

impl Model {
    pub fn new(cx: &Cx, a: &Body, b: &Body) -> Result<Self, OpsError> {
        let mut m = Model {
            pool: Pool::new(cx.tol.linear),
            edges: Vec::new(),
            faces: Vec::new(),
        };
        for (index, body) in [a, b].into_iter().enumerate() {
            m.add(cx, index, body)?;
        }
        Ok(m)
    }

    fn add(&mut self, cx: &Cx, index: usize, body: &Body) -> Result<(), OpsError> {
        let data = body.data();
        let vertices: Vec<usize> = data
            .vertices
            .iter()
            .map(|v| self.pool.add(v.point))
            .collect();
        let first_edge = self.edges.len();
        for e in &data.edges {
            let bounds = e
                .curve
                .bounding_box(e.range)
                .map_err(|_| broken(cx))?
                .inflate(4.0 * cx.tol.linear);
            self.edges.push(EdgeIn {
                curve: e.curve.clone(),
                range: e.range,
                ends: [vertices[e.start.index()], vertices[e.end.index()]],
                bounds,
            });
        }
        for id in body.face_ids() {
            let face = &data.faces[id.index()];
            let mut loops = Vec::with_capacity(face.loops.len());
            let mut window = None;
            let mut bounds = Aabb3::EMPTY;
            for &l in &face.loops {
                let (mut u, mut v) = (Interval::EMPTY, Interval::EMPTY);
                let mut uses = Vec::new();
                for (c, shift) in body.loop_uv(l).0 {
                    let co = &data.coedges[c.index()];
                    let b = co
                        .pcurve
                        .bounding_box(co.pcurve_range)
                        .map_err(|_| broken(cx))?;
                    u = u.union(&Interval::new(b.min.x + shift.x, b.max.x + shift.x));
                    v = v.union(&Interval::new(b.min.y + shift.y, b.max.y + shift.y));
                    let edge = co.edge.map(|e| first_edge + e.index());
                    if let Some(e) = edge {
                        bounds = bounds.union(&self.edges[e].bounds);
                    }
                    uses.push(Use {
                        edge,
                        vertex: co.vertex.map_or(0, |v| vertices[v.index()]),
                        reversed: co.reversed,
                        pcurve: co.pcurve.clone(),
                        range: co.pcurve_range,
                        shift,
                    });
                }
                window.get_or_insert((u, v));
                loops.push(uses);
            }
            let window = window.ok_or_else(|| broken(cx))?;
            if !matches!(face.surface, Surface::Plane(_)) {
                let b = face
                    .surface
                    .bounding_box(window.0, window.1)
                    .map_err(|_| broken(cx))?;
                bounds = bounds.union(&b);
            }
            self.faces.push(FaceIn {
                body: index,
                id,
                surface: face.surface.clone(),
                reversed: face.reversed,
                name: face.name,
                window,
                bounds: bounds.inflate(4.0 * cx.tol.linear),
                loops,
            });
        }
        Ok(())
    }
}
