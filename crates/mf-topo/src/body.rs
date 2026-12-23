//! The body container: structure validation and queries.

use mf_geom::{ParamCurve, ParamSurface, Surface};
use mf_math::{Aabb3, DVec2, Interval, Tol};
use serde::{Deserialize, Serialize};

use crate::entity::{BodyKind, Coedge, Edge, Face, Loop, Shell, Vertex};
use crate::error::TopoError;
use crate::ids::{CoedgeId, EdgeId, Entity, FaceId, LoopId, ShellId, VertexId};

/// The plain contents of a body: the serialised form. Turning it into a
/// [`Body`] validates every index and cross-reference, but not the geometry;
/// run [`Body::check`] for that.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BodyData {
    /// Solid or sheet.
    pub kind: BodyKind,
    /// Vertex arena.
    pub vertices: Vec<Vertex>,
    /// Edge arena.
    pub edges: Vec<Edge>,
    /// Coedge arena.
    pub coedges: Vec<Coedge>,
    /// Loop arena.
    pub loops: Vec<Loop>,
    /// Face arena.
    pub faces: Vec<Face>,
    /// Shell arena.
    pub shells: Vec<Shell>,
}

/// An immutable boundary-representation body. Every id stored inside it is
/// valid and every loop is a closed `next`/`prev` cycle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "BodyData", into = "BodyData")]
pub struct Body {
    pub(crate) data: BodyData,
}

impl From<Body> for BodyData {
    fn from(b: Body) -> Self {
        b.data
    }
}

impl TryFrom<BodyData> for Body {
    type Error = TopoError;
    fn try_from(data: BodyData) -> Result<Self, TopoError> {
        validate(&data)?;
        Ok(Body { data })
    }
}

fn fail<T>(entity: Entity, reason: &'static str) -> Result<T, TopoError> {
    Err(TopoError::Structure { entity, reason })
}

fn need(ok: bool, entity: Entity, reason: &'static str) -> Result<(), TopoError> {
    if ok { Ok(()) } else { fail(entity, reason) }
}

/// A finite range that does not exceed one period of its curve.
fn range_ok<C: ParamCurve>(curve: &C, r: Interval) -> bool {
    let finite = r.lo.is_finite() && r.hi.is_finite() && r.lo <= r.hi;
    finite
        && curve
            .period()
            .is_none_or(|p| r.hi - r.lo <= p + Tol::default().angular)
}

fn validate(d: &BodyData) -> Result<(), TopoError> {
    let counts = [
        d.vertices.len(),
        d.edges.len(),
        d.coedges.len(),
        d.loops.len(),
        d.faces.len(),
        d.shells.len(),
    ];
    need(
        counts.iter().all(|&n| u32::try_from(n).is_ok()),
        Entity::Body,
        "too many entities",
    )?;
    let [nv, ne, nc, nl, nf, ns] = counts;
    for (i, v) in d.vertices.iter().enumerate() {
        let at = Entity::Vertex(VertexId::from_index(i));
        need(v.point.is_finite(), at, "point is not finite")?;
    }
    for (i, e) in d.edges.iter().enumerate() {
        let at = Entity::Edge(EdgeId::from_index(i));
        need(
            e.start.index() < nv && e.end.index() < nv,
            at,
            "vertex id out of range",
        )?;
        need(range_ok(&e.curve, e.range), at, "bad parameter range")?;
    }
    for (i, c) in d.coedges.iter().enumerate() {
        let at = Entity::Coedge(CoedgeId::from_index(i));
        need(
            c.edge.is_none_or(|e| e.index() < ne),
            at,
            "edge id out of range",
        )?;
        need(
            c.vertex.is_none_or(|v| v.index() < nv),
            at,
            "vertex id out of range",
        )?;
        need(
            c.edge.is_some() != c.vertex.is_some(),
            at,
            "needs exactly one of an edge and a vertex",
        )?;
        need(c.loop_.index() < nl, at, "loop id out of range")?;
        need(
            c.next.index() < nc && c.prev.index() < nc,
            at,
            "coedge id out of range",
        )?;
        need(
            c.mate.is_none_or(|m| m.index() < nc),
            at,
            "mate id out of range",
        )?;
        need(
            range_ok(&c.pcurve, c.pcurve_range),
            at,
            "bad pcurve parameter range",
        )?;
    }
    for (i, c) in d.coedges.iter().enumerate() {
        let at = Entity::Coedge(CoedgeId::from_index(i));
        let next = &d.coedges[c.next.index()];
        need(next.prev.index() == i, at, "next/prev are not inverse")?;
        need(next.loop_ == c.loop_, at, "next is in another loop")?;
    }
    // `next` is now a permutation, so every walk returns to its start.
    let mut walked = 0;
    for (i, l) in d.loops.iter().enumerate() {
        let at = Entity::Loop(LoopId::from_index(i));
        need(l.face.index() < nf, at, "face id out of range")?;
        need(l.first_coedge.index() < nc, at, "coedge id out of range")?;
        need(
            d.coedges[l.first_coedge.index()].loop_.index() == i,
            at,
            "first coedge belongs to another loop",
        )?;
        let mut c = l.first_coedge;
        loop {
            walked += 1;
            c = d.coedges[c.index()].next;
            if c == l.first_coedge || walked > nc {
                break;
            }
        }
    }
    need(walked == nc, Entity::Body, "coedges outside their loop")?;
    let mut loop_used = vec![false; nl];
    for (i, f) in d.faces.iter().enumerate() {
        let at = Entity::Face(FaceId::from_index(i));
        need(f.shell.index() < ns, at, "shell id out of range")?;
        need(!f.loops.is_empty(), at, "face has no loop")?;
        for &l in &f.loops {
            need(l.index() < nl, at, "loop id out of range")?;
            need(
                d.loops[l.index()].face.index() == i,
                at,
                "loop belongs to another face",
            )?;
            need(!loop_used[l.index()], at, "loop listed twice")?;
            loop_used[l.index()] = true;
        }
    }
    need(loop_used.iter().all(|&u| u), Entity::Body, "orphan loop")?;
    let mut face_used = vec![false; nf];
    for (i, s) in d.shells.iter().enumerate() {
        let at = Entity::Shell(ShellId::from_index(i));
        need(!s.faces.is_empty(), at, "shell has no face")?;
        for &f in &s.faces {
            need(f.index() < nf, at, "face id out of range")?;
            need(
                d.faces[f.index()].shell.index() == i,
                at,
                "face belongs to another shell",
            )?;
            need(!face_used[f.index()], at, "face listed twice")?;
            face_used[f.index()] = true;
        }
    }
    need(face_used.iter().all(|&u| u), Entity::Body, "orphan face")
}

macro_rules! arena {
    ($get:ident, $ids:ident, $field:ident, $ty:ty, $id:ident, $what:literal) => {
        #[doc = concat!("The ", $what, " with this id, if any.")]
        pub fn $get(&self, id: $id) -> Option<&$ty> {
            self.data.$field.get(id.index())
        }

        #[doc = concat!("All ", $what, " ids in order.")]
        pub fn $ids(&self) -> impl ExactSizeIterator<Item = $id> + Clone + use<> {
            (0..self.data.$field.len() as u32).map($id)
        }
    };
}

impl Body {
    /// Solid or sheet.
    pub fn kind(&self) -> BodyKind {
        self.data.kind
    }

    /// The plain contents.
    pub fn data(&self) -> &BodyData {
        &self.data
    }

    arena!(vertex, vertex_ids, vertices, Vertex, VertexId, "vertex");
    arena!(edge, edge_ids, edges, Edge, EdgeId, "edge");
    arena!(coedge, coedge_ids, coedges, Coedge, CoedgeId, "coedge");
    arena!(loop_, loop_ids, loops, Loop, LoopId, "loop");
    arena!(face, face_ids, faces, Face, FaceId, "face");
    arena!(shell, shell_ids, shells, Shell, ShellId, "shell");

    /// Faces of a shell (empty for an unknown id).
    pub fn faces_of_shell(&self, id: ShellId) -> &[FaceId] {
        self.shell(id).map_or(&[], |s| &s.faces)
    }

    /// Loops of a face, outer first (empty for an unknown id).
    pub fn loops_of_face(&self, id: FaceId) -> &[LoopId] {
        self.face(id).map_or(&[], |f| &f.loops)
    }

    /// Coedges of a loop in order, starting at its first.
    pub fn coedges_of_loop(&self, id: LoopId) -> impl Iterator<Item = CoedgeId> + '_ {
        let first = self.loop_(id).map(|l| l.first_coedge);
        std::iter::successors(first, move |&c| {
            let n = self.data.coedges[c.index()].next;
            (Some(n) != first).then_some(n)
        })
    }

    /// Distinct edges bounding a face, in loop order.
    pub fn edges_of_face(&self, id: FaceId) -> Vec<EdgeId> {
        let mut out = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for &l in self.loops_of_face(id) {
            for c in self.coedges_of_loop(l) {
                if let Some(e) = self.data.coedges[c.index()].edge
                    && seen.insert(e)
                {
                    out.push(e);
                }
            }
        }
        out
    }

    /// Face that owns a coedge.
    pub fn face_of_coedge(&self, id: CoedgeId) -> Option<FaceId> {
        let c = self.coedge(id)?;
        self.loop_(c.loop_).map(|l| l.face)
    }

    /// Faces using an edge, one entry per use (a seam lists its face twice).
    pub fn faces_of_edge(&self, id: EdgeId) -> Vec<FaceId> {
        self.data
            .coedges
            .iter()
            .filter(|c| c.edge == Some(id))
            .map(|c| self.data.loops[c.loop_.index()].face)
            .collect()
    }

    /// Edges starting or ending at a vertex.
    pub fn edges_at_vertex(&self, id: VertexId) -> Vec<EdgeId> {
        self.edge_ids()
            .filter(|e| {
                let e = &self.data.edges[e.index()];
                e.start == id || e.end == id
            })
            .collect()
    }

    /// Distinct faces touching a vertex, in id order.
    pub fn faces_at_vertex(&self, id: VertexId) -> Vec<FaceId> {
        let touches = |c: &Coedge| {
            c.vertex == Some(id)
                || c.edge.is_some_and(|e| {
                    let e = &self.data.edges[e.index()];
                    e.start == id || e.end == id
                })
        };
        let mut out: Vec<FaceId> = self
            .data
            .coedges
            .iter()
            .filter(|c| touches(c))
            .map(|c| self.data.loops[c.loop_.index()].face)
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Start and end vertex of a coedge, in the coedge direction.
    pub fn coedge_vertices(&self, id: CoedgeId) -> Option<(VertexId, VertexId)> {
        let c = self.coedge(id)?;
        match (c.edge, c.vertex) {
            (Some(e), _) => {
                let e = self.edge(e)?;
                Some(if c.reversed {
                    (e.end, e.start)
                } else {
                    (e.start, e.end)
                })
            }
            (None, Some(v)) => Some((v, v)),
            (None, None) => None,
        }
    }

    /// The coedges of a loop with the parameter-space shift (whole periods) that
    /// makes their pcurves continuous: `point = pcurve(s) + shift`. The second
    /// value is the winding left over on return to the first coedge, non-zero
    /// only for a loop that goes round a periodic direction (which is invalid).
    pub fn loop_uv(&self, id: LoopId) -> (Vec<(CoedgeId, DVec2)>, DVec2) {
        let Some(l) = self.loop_(id) else {
            return (Vec::new(), DVec2::ZERO);
        };
        let periods = self
            .face(l.face)
            .map_or((None, None), |f| periods(&f.surface));
        let wrap = |gap: f64, p: Option<f64>| p.map_or(0.0, |p| (gap / p).round() * p);
        let jump = |end: DVec2, start: DVec2| {
            DVec2::new(
                wrap(end.x - start.x, periods.0),
                wrap(end.y - start.y, periods.1),
            )
        };
        let mut out = Vec::new();
        let mut shift = DVec2::ZERO;
        let mut end: Option<DVec2> = None;
        let mut first_start = DVec2::ZERO;
        for c in self.coedges_of_loop(id) {
            let co = &self.data.coedges[c.index()];
            let start = co.pcurve.eval(co.pcurve_range.lo);
            match end {
                Some(e) => shift = jump(e, start),
                None => first_start = start,
            }
            out.push((c, shift));
            end = Some(co.pcurve.eval(co.pcurve_range.hi) + shift);
        }
        let winding = end.map_or(DVec2::ZERO, |e| jump(e, first_start));
        (out, winding)
    }

    /// Parameter rectangle `(u, v)` covered by the pcurves of a face.
    pub fn face_param_bounds(&self, id: FaceId) -> Option<(Interval, Interval)> {
        let mut u = Interval::EMPTY;
        let mut v = Interval::EMPTY;
        for &l in self.loops_of_face(id) {
            for (c, shift) in self.loop_uv(l).0 {
                let c = &self.data.coedges[c.index()];
                let b = c.pcurve.bounding_box(c.pcurve_range).ok()?;
                u = u.union(&Interval::new(b.min.x + shift.x, b.max.x + shift.x));
                v = v.union(&Interval::new(b.min.y + shift.y, b.max.y + shift.y));
            }
        }
        (!u.is_empty() && !v.is_empty()).then_some((u, v))
    }

    /// Box holding the body. Exact for edges and planar faces; for a trimmed
    /// curved face the box of its whole parameter rectangle is used.
    pub fn bounding_box(&self) -> Aabb3 {
        let mut b = Aabb3::from_points(self.data.vertices.iter().map(|v| v.point));
        for e in &self.data.edges {
            if let Ok(eb) = e.curve.bounding_box(e.range) {
                b = b.union(&eb);
            }
        }
        for f in self.face_ids() {
            let surface = &self.data.faces[f.index()].surface;
            if matches!(surface, Surface::Plane(_)) {
                continue;
            }
            if let Some((u, v)) = self.face_param_bounds(f)
                && let Ok(fb) = surface.bounding_box(u, v)
            {
                b = b.union(&fb);
            }
        }
        b
    }

    /// Box holding one shell, as [`bounding_box`](Self::bounding_box) does for
    /// the body (empty for an unknown id).
    pub fn shell_bounding_box(&self, id: ShellId) -> Aabb3 {
        let mut b = Aabb3::EMPTY;
        for &f in self.faces_of_shell(id) {
            for e in self.edges_of_face(f) {
                let e = &self.data.edges[e.index()];
                if let Ok(eb) = e.curve.bounding_box(e.range) {
                    b = b.union(&eb);
                }
            }
            let surface = &self.data.faces[f.index()].surface;
            if !matches!(surface, Surface::Plane(_))
                && let Some((u, v)) = self.face_param_bounds(f)
                && let Ok(fb) = surface.bounding_box(u, v)
            {
                b = b.union(&fb);
            }
        }
        b
    }

    /// `(V, E, F, L)` of a shell; `E` excludes degenerate coedges.
    pub fn shell_counts(&self, id: ShellId) -> (usize, usize, usize, usize) {
        let mut vertices = Vec::new();
        let mut edges = Vec::new();
        let mut loops = 0;
        let faces = self.faces_of_shell(id);
        for &f in faces {
            for &l in self.loops_of_face(f) {
                loops += 1;
                for c in self.coedges_of_loop(l) {
                    if let Some((a, b)) = self.coedge_vertices(c) {
                        vertices.extend([a, b]);
                    }
                    edges.extend(self.data.coedges[c.index()].edge);
                }
            }
        }
        vertices.sort_unstable();
        vertices.dedup();
        edges.sort_unstable();
        edges.dedup();
        (vertices.len(), edges.len(), faces.len(), loops)
    }

    /// Euler characteristic `V - E + 2F - L` of a shell.
    pub fn shell_euler(&self, id: ShellId) -> i64 {
        let (v, e, f, l) = self.shell_counts(id);
        v as i64 - e as i64 + 2 * f as i64 - l as i64
    }

    /// Genus of a closed shell, if its Euler characteristic allows one.
    pub fn shell_genus(&self, id: ShellId) -> Option<u32> {
        let chi = self.shell_euler(id);
        (chi <= 2 && chi % 2 == 0)
            .then(|| u32::try_from((2 - chi) / 2).ok())
            .flatten()
    }
}

/// Periods of a surface in `u` and `v`.
pub(crate) fn periods(s: &Surface) -> (Option<f64>, Option<f64>) {
    (s.period_u(), s.period_v())
}
