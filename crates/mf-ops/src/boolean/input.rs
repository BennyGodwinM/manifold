//! The two operands flattened into one list of vertices, edges and faces.

use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use mf_geom::{Curve2, Curve3, ParamSurface, Surface};
use mf_math::{Aabb2, Aabb3, DVec2, DVec3, Interval};
use mf_topo::bvh::Bvh;
use mf_topo::{Body, EdgeId, FaceGeometry, FaceId, FaceName, LoopId, VertexId};

use super::Cx;
use super::local::Maps;
use crate::error::OpsError;

use crate::limits::{MEET, MISSED};

use crate::reason::{Face, Reason};

/// Cells of the point grid are this many tolerances wide, so that a lookup
/// visits at most the eight cells round a point.
const CELL: f64 = 64.0;
/// Share of an edge's length by which its range is widened for the search.
const RANGE_SHARE: f64 = 1e-3;

/// Vertices merged within the tolerance, on a grid so that the order of
/// insertion alone decides which point represents a cluster.
pub(crate) struct Pool {
    pub points: Vec<DVec3>,
    /// Only looked up by key, never walked, so its order shows nowhere.
    grid: HashMap<[i64; 3], Vec<usize>>,
    cell: f64,
    tol: f64,
    /// A tree of the first points added, for finding those in a box.
    tree: Bvh,
}

/// Points added since the tree was built that are still looked through one by
/// one.
const LOOSE: usize = 128;

impl Pool {
    fn new(tol: f64) -> Self {
        Pool {
            points: Vec::new(),
            grid: HashMap::new(),
            cell: CELL * tol,
            tol,
            tree: Bvh::default(),
        }
    }

    /// Brings the tree up to date where many points have joined since.
    pub fn index(&mut self) {
        if self.points.len() > self.tree.len() + LOOSE {
            let boxes = self.points.iter().map(|&p| Aabb3 { min: p, max: p });
            self.tree = Bvh::new(boxes.collect());
        }
    }

    /// The points inside `b`, in order of addition.
    pub fn within(&self, b: &Aabb3) -> Vec<usize> {
        let mut out = Vec::new();
        self.tree.visit(|x| x.intersects(b), &mut out);
        out.retain(|&i| b.contains(self.points[i]));
        out.extend((self.tree.len()..self.points.len()).filter(|&i| b.contains(self.points[i])));
        out
    }

    /// The first point within `near` of `p`.
    pub fn first_near(&self, p: DVec3, near: f64) -> Option<usize> {
        let b = Aabb3 { min: p, max: p }.inflate(2.0 * near);
        let mut found = self.within(&b).into_iter();
        found.find(|&i| self.points[i].distance(p) <= near)
    }

    fn key(&self, p: DVec3) -> [i64; 3] {
        (p / self.cell).floor().to_array().map(|x| x as i64)
    }

    /// The vertex within tolerance of `p`, adding `p` if there is none.
    pub fn add(&mut self, p: DVec3) -> usize {
        let k = self.key(p);
        let mut best: Option<(f64, usize)> = None;
        // Neighbouring cells that a point within twice the tolerance could be
        // in; a cell is many tolerances wide.
        let reach = MEET * self.tol + MEET * f64::EPSILON * p.abs().max_element();
        let span = |x: f64, k: i64| {
            let low = k as f64 * self.cell;
            let from = if x - low <= reach { -1 } else { 0 };
            let to = if low + self.cell - x <= reach { 1 } else { 0 };
            from..=to
        };
        for dx in span(p.x, k[0]) {
            for dy in span(p.y, k[1]) {
                for dz in span(p.z, k[2]) {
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
    /// Edges bounding the face, in order, and whether each is a seam (used
    /// twice by it).
    pub edges: Vec<(usize, bool)>,
    /// Box of each loop in the parameter plane, found when first needed.
    pub loop_boxes: OnceCell<Vec<Option<Aabb2>>>,
    /// What is kept with the face in its body.
    pub geometry: Arc<FaceGeometry>,
    /// Places among the face's loops of those left out of the model.
    pub left_out: Vec<u32>,
}

fn edge_in(cx: &Cx, body: &Body, id: EdgeId, ends: [usize; 2]) -> Result<EdgeIn, OpsError> {
    let e = body.edge(id).ok_or_else(|| broken(cx))?;
    let bounds = body.edge_bounds(id).ok_or_else(|| broken(cx))?;
    Ok(EdgeIn {
        curve: e.curve.clone(),
        range: e.range,
        ends,
        bounds: bounds.inflate(MEET * cx.tol.linear),
    })
}

fn edges_of(loops: &[Vec<Use>]) -> Vec<(usize, bool)> {
    let mut out = BTreeMap::new();
    for e in loops.iter().flatten().filter_map(|u| u.edge) {
        out.entry(e)
            .and_modify(|seam| *seam = true)
            .or_insert(false);
    }
    out.into_iter().collect()
}

impl FaceIn {
    pub fn describe(&self) -> Face {
        let id = self.id.0;
        if self.body == 0 {
            Face::OfFirst { id }
        } else {
            Face::OfSecond { id }
        }
    }

    /// The window widened a little in non-periodic directions, so that a curve
    /// is never cut exactly where it meets the boundary.
    pub fn wide_window(&self, linear: f64) -> (Interval, Interval) {
        let (du, dv) = self.surface.domain();
        let widen = |r: Interval, d: Interval, period: Option<f64>| {
            let margin = RANGE_SHARE * r.length() + MISSED * linear;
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
    /// Index in [`Model::faces`] of the first face of each operand.
    pub first: [usize; 2],
    /// The tree of each operand's face boxes, built when first asked.
    trees: [OnceCell<Bvh>; 2],
    /// Where edges can be cut at all, where not everything is modelled: a
    /// point on an edge comes from the other operand.
    pub reach: Option<Aabb3>,
}

/// Which part of the first operand is modelled.
pub(crate) struct Partial {
    /// Per face of the first operand.
    pub active: Vec<bool>,
    /// Per edge of it: between a modelled face and one that is not.
    pub frozen: Vec<bool>,
    /// Per vertex of it: on a loop that is not modelled.
    pub outer: Vec<bool>,
    /// Per loop of it: an inner loop of a modelled face that nothing comes
    /// near, left out of the model.
    pub left_out: Vec<bool>,
    /// The box of all its faces.
    pub bounds: Aabb3,
    /// The box of the second operand, widened.
    pub reach: Aabb3,
}

const NONE: u32 = u32::MAX;

impl Model {
    /// The tree of the boxes of the faces of operand `body`, before they are
    /// widened by a few tolerances; items are face indices within the operand.
    pub fn face_tree(&self, body: usize) -> &Bvh {
        self.trees[body].get_or_init(|| {
            let end = if body == 0 {
                self.first[1]
            } else {
                self.faces.len()
            };
            let faces = &self.faces[self.first[body]..end];
            Bvh::new(faces.iter().map(|f| f.geometry.bounds()).collect())
        })
    }
}

fn broken(cx: &Cx) -> OpsError {
    OpsError::InvalidInput {
        operation: cx.op,
        reason: Reason::Inconsistent,
    }
}

impl Model {
    pub fn new(cx: &Cx, a: &Body, b: &Body) -> Result<Self, OpsError> {
        let mut m = Model::empty(cx);
        m.add(cx, 0, a, None, &[])?;
        m.add(cx, 1, b, None, &[])?;
        Ok(m)
    }

    fn empty(cx: &Cx) -> Self {
        Model {
            pool: Pool::new(cx.tol.linear),
            edges: Vec::new(),
            faces: Vec::new(),
            first: [0, 0],
            trees: [OnceCell::new(), OnceCell::new()],
            reach: None,
        }
    }

    /// One face of a body with its edges, to place points on. The cost is
    /// that of the face alone; there are no vertices.
    pub fn lone(cx: &Cx, body: &Body, face: FaceId) -> Result<Self, OpsError> {
        let data = body.data();
        let mut m = Model::empty(cx);
        let mut at = BTreeMap::new();
        for &l in body.loops_of_face(face) {
            for c in body.coedges_of_loop(l) {
                let Some(e) = data.coedges[c.index()].edge else {
                    continue;
                };
                if let std::collections::btree_map::Entry::Vacant(slot) = at.entry(e) {
                    slot.insert(m.edges.len());
                    m.edges.push(edge_in(cx, body, e, [0, 0])?);
                }
            }
        }
        let face = m.face_in(cx, 0, body, face, &|e| at.get(&e).copied(), &|_| 0, &[])?;
        m.faces.push(face);
        Ok(m)
    }

    /// A face of `body` over edges already in the model, which `edge` finds.
    #[allow(clippy::too_many_arguments)]
    fn face_in(
        &self,
        cx: &Cx,
        index: usize,
        body: &Body,
        id: FaceId,
        edge: &dyn Fn(EdgeId) -> Option<usize>,
        vertex: &dyn Fn(VertexId) -> usize,
        left_out: &[bool],
    ) -> Result<FaceIn, OpsError> {
        let data = body.data();
        let face = &data.faces[id.index()];
        let kept = body.shared_face_geometry(id).ok_or_else(|| broken(cx))?;
        if kept.failed {
            return Err(broken(cx));
        }
        let mut loops = Vec::with_capacity(face.loops.len());
        let mut bounds = Aabb3::EMPTY;
        let mut left = Vec::new();
        for (rank, (&l, shifts)) in face.loops.iter().zip(&kept.shifts).enumerate() {
            if left_out.get(l.index()) == Some(&true) {
                left.push(rank as u32);
                continue;
            }
            let mut uses = Vec::with_capacity(shifts.len());
            for (c, &shift) in body.coedges_of_loop(l).zip(shifts) {
                let co = &data.coedges[c.index()];
                let edge = match co.edge {
                    Some(e) => Some(edge(e).ok_or_else(|| broken(cx))?),
                    None => None,
                };
                if let Some(e) = edge {
                    bounds = bounds.union(&self.edges[e].bounds);
                }
                uses.push(Use {
                    edge,
                    vertex: co.vertex.map_or(0, vertex),
                    reversed: co.reversed,
                    pcurve: co.pcurve.clone(),
                    range: co.pcurve_range,
                    shift,
                });
            }
            loops.push(uses);
        }
        let window = kept.window.ok_or_else(|| broken(cx))?;
        if let Some(b) = kept.surface {
            bounds = bounds.union(&b);
        }
        Ok(FaceIn {
            body: index,
            id,
            surface: face.surface.clone(),
            reversed: face.reversed,
            name: face.name,
            window,
            bounds: bounds.inflate(MEET * cx.tol.linear),
            edges: edges_of(&loops),
            loop_boxes: OnceCell::new(),
            loops,
            geometry: kept,
            left_out: left,
        })
    }

    /// The marked faces of the first operand and all of the second.
    pub fn partial(
        cx: &Cx,
        a: &Body,
        b: &Body,
        partial: &Partial,
    ) -> Result<(Self, Maps), OpsError> {
        let mut m = Model::empty(cx);
        let mut maps = m.add(cx, 0, a, Some(&partial.active), &partial.left_out)?;
        let first = m.pool.points.len();
        maps.shared_vertices = m.add(cx, 1, b, None, &[])?.shared_vertices;
        maps.shared_vertices.retain(|&v| v < first);
        m.reach = Some(partial.reach);
        Ok((m, maps))
    }

    /// Adds the faces of `body` marked in `only`, or all of them, with what
    /// bounds them; says where each went. `shared_vertices` lists the pool
    /// vertices that were there already.
    fn add(
        &mut self,
        cx: &Cx,
        index: usize,
        body: &Body,
        only: Option<&[bool]>,
        left_out: &[bool],
    ) -> Result<Maps, OpsError> {
        let data = body.data();
        let wanted = |f: usize| only.is_none_or(|o| o[f]);
        let skipped = |l: LoopId| left_out.get(l.index()) == Some(&true);
        // What the wanted faces use.
        let mut used_edge = vec![only.is_none(); data.edges.len()];
        let mut used_vertex = vec![only.is_none(); data.vertices.len()];
        if only.is_some() {
            for (f, face) in data.faces.iter().enumerate() {
                if !wanted(f) {
                    continue;
                }
                for &l in face.loops.iter().filter(|&&l| !skipped(l)) {
                    for c in body.coedges_of_loop(l) {
                        let co = &data.coedges[c.index()];
                        if let Some(e) = co.edge {
                            used_edge[e.index()] = true;
                            let e = &data.edges[e.index()];
                            used_vertex[e.start.index()] = true;
                            used_vertex[e.end.index()] = true;
                        }
                        if let Some(v) = co.vertex {
                            used_vertex[v.index()] = true;
                        }
                    }
                }
            }
        }
        let mut maps = Maps {
            faces: vec![NONE; data.faces.len()],
            edges: Vec::new(),
            vertices: Vec::new(),
            edge_at: vec![NONE; data.edges.len()],
            shared_vertices: Vec::new(),
        };
        let mut vertices = vec![0usize; data.vertices.len()];
        for (i, v) in data.vertices.iter().enumerate() {
            if !used_vertex[i] {
                continue;
            }
            let before = self.pool.points.len();
            vertices[i] = self.pool.add(v.point);
            if vertices[i] < before {
                maps.shared_vertices.push(vertices[i]);
            } else {
                maps.vertices.push(i as u32);
            }
        }
        for (i, e) in data.edges.iter().enumerate() {
            if !used_edge[i] {
                continue;
            }
            maps.edge_at[i] = self.edges.len() as u32;
            maps.edges.push(i as u32);
            let ends = [vertices[e.start.index()], vertices[e.end.index()]];
            self.edges
                .push(edge_in(cx, body, EdgeId::from_index(i), ends)?);
        }
        if index == 1 {
            self.first[1] = self.faces.len();
        }
        for id in body.face_ids() {
            if !wanted(id.index()) {
                continue;
            }
            let at = |e: EdgeId| Some(maps.edge_at[e.index()]).filter(|&x| x != NONE);
            let face = self.face_in(
                cx,
                index,
                body,
                id,
                &|e| at(e).map(|x| x as usize),
                &|v| vertices[v.index()],
                left_out,
            )?;
            maps.faces[id.index()] = self.faces.len() as u32;
            self.faces.push(face);
        }
        Ok(maps)
    }
}
