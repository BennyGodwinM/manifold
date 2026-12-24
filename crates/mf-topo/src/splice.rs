//! A body made from a base body by replacing some of its faces.
//!
//! What is kept of the base is copied arena to arena with its ids renumbered,
//! and needs no comparison to be known unchanged: its cached geometry, its
//! checks and, where no neighbour changed, its piece numbers go with it. The
//! result passes through the same checks as a body built from nothing, the
//! per-face ones on the new faces only.

use mf_geom::Curve2;
use mf_math::{DVec2, DVec3, Interval, Tol};

use crate::body::Body;
use crate::builder::{BodyBuilder, CoedgeSpec, Known, finish};
use crate::carry::Carried;
use crate::entity::{BodyKind, Coedge, Face, Loop};
use crate::error::TopoError;
use crate::ids::{CoedgeId, EdgeId, Entity, FaceId, LoopId, ShellId, VertexId};
use crate::name::FaceName;

const NONE: u32 = u32::MAX;

/// Another pcurve for a coedge, from the coedge and the shift of its loop.
pub type Rewrite<'r> = dyn Fn(&Coedge, DVec2) -> Option<(Curve2, Interval)> + 'r;

/// What the splice knows of the finished arenas, for [`finish`].
#[derive(Debug)]
pub(crate) struct Kept<'a> {
    pub base: &'a Body,
    /// For each base face, its id in the result if it was kept.
    pub faces: Vec<u32>,
    /// Kept faces whose coedges were rewritten on the way.
    pub rewritten: Vec<FaceId>,
    /// Loops of new faces copied from a face on the same surface in the same
    /// sense.
    pub loops: Vec<LoopId>,
    /// Vertices and edges not taken from the base.
    pub new_vertices: Vec<VertexId>,
    pub new_edges: Vec<EdgeId>,
}

/// Builds a body from parts of `base` and new entities. Ids are given in the
/// order of the calls, as by [`BodyBuilder`].
#[derive(Debug)]
pub struct Splice<'a> {
    builder: BodyBuilder,
    /// For each base vertex and edge, its id here once taken.
    vertices: Vec<u32>,
    edges: Vec<u32>,
    kept: Kept<'a>,
}

impl<'a> Splice<'a> {
    /// Nothing yet taken from `base`.
    pub fn new(base: &'a Body) -> Self {
        let d = base.data();
        let mut builder = BodyBuilder::new(BodyKind::Solid);
        builder.reserve(d);
        Splice {
            builder,
            vertices: vec![NONE; d.vertices.len()],
            edges: vec![NONE; d.edges.len()],
            kept: Kept {
                base,
                faces: vec![NONE; d.faces.len()],
                rewritten: Vec::new(),
                loops: Vec::new(),
                new_vertices: Vec::new(),
                new_edges: Vec::new(),
            },
        }
    }

    /// The base vertex `id` here, taken at its first use.
    pub fn keep_vertex(&mut self, id: VertexId) -> VertexId {
        let slot = self.vertices[id.index()];
        if slot != NONE {
            return VertexId(slot);
        }
        let new = self
            .builder
            .vertex(self.kept.base.data.vertices[id.index()].point);
        self.vertices[id.index()] = new.0;
        new
    }

    /// A new vertex.
    pub fn vertex(&mut self, point: DVec3) -> VertexId {
        let id = self.builder.vertex(point);
        self.kept.new_vertices.push(id);
        id
    }

    /// The base edge `id` here, unchanged, and its vertices with it.
    pub fn keep_edge(&mut self, id: EdgeId) -> EdgeId {
        let slot = self.edges[id.index()];
        if slot != NONE {
            return EdgeId(slot);
        }
        let base = self.kept.base;
        let e = &base.data.edges[id.index()];
        let start = self.keep_vertex(e.start);
        let end = self.keep_vertex(e.end);
        let new = self.builder.edge(e.curve.clone(), e.range, start, end);
        self.edges[id.index()] = new.0;
        new
    }

    /// A new edge.
    pub fn edge(
        &mut self,
        curve: mf_geom::Curve3,
        range: Interval,
        start: VertexId,
        end: VertexId,
    ) -> EdgeId {
        let id = self.builder.edge(curve, range, start, end);
        self.kept.new_edges.push(id);
        id
    }

    /// A new face; see [`BodyBuilder::face`].
    pub fn face(
        &mut self,
        surface: mf_geom::Surface,
        reversed: bool,
        name: Option<FaceName>,
    ) -> FaceId {
        self.builder.face(surface, reversed, name)
    }

    /// A loop of a new face; see [`BodyBuilder::add_loop`].
    pub fn add_loop(&mut self, face: FaceId, coedges: Vec<CoedgeSpec>) -> LoopId {
        self.builder.add_loop(face, coedges)
    }

    /// The base face `id` with its loops as they are. Its edges must have been
    /// taken already. `rewrite` may give a degenerate coedge another pcurve,
    /// from the coedge and the shift of its loop (see [`Body::loop_uv`]);
    /// an answer equal to what is there changes nothing.
    pub fn keep_face(&mut self, id: FaceId, rewrite: &Rewrite<'_>) -> FaceId {
        let base = self.kept.base;
        let face = &base.data.faces[id.index()];
        let data = self.builder.data_mut();
        let new = FaceId::from_index(data.faces.len());
        data.faces.push(Face {
            surface: face.surface.clone(),
            reversed: face.reversed,
            loops: Vec::with_capacity(face.loops.len()),
            shell: ShellId(0),
            name: face.name,
        });
        let mut rewritten = false;
        for rank in 0..face.loops.len() {
            rewritten |= self.copy_loop(new, id, rank, rewrite);
        }
        self.kept.faces[id.index()] = new.0;
        if rewritten {
            self.kept.rewritten.push(new);
        }
        new
    }

    /// Gives the new face `to` loop `rank` of the base face `from`, which has
    /// no singular side. Its edges must have been taken already.
    pub fn keep_loop(&mut self, to: FaceId, from: FaceId, rank: usize) {
        let id = LoopId::from_index(self.builder.data_mut().loops.len());
        self.copy_loop(to, from, rank, &|_, _| None);
        let face = &self.kept.base.data.faces[from.index()];
        let same = self
            .builder
            .data_mut()
            .faces
            .get(to.index())
            .is_some_and(|f| f.reversed == face.reversed && f.surface == face.surface);
        if same {
            self.kept.loops.push(id);
        }
    }

    /// Copies one loop, saying whether a coedge was rewritten.
    fn copy_loop(&mut self, to: FaceId, from: FaceId, rank: usize, rewrite: &Rewrite<'_>) -> bool {
        let base = self.kept.base;
        let d = &base.data;
        let Some(&l) = d.faces[from.index()].loops.get(rank) else {
            self.builder.broken(Entity::Face(from), "no such loop");
            return false;
        };
        let data = self.builder.data_mut();
        let loop_id = LoopId::from_index(data.loops.len());
        let first = data.coedges.len();
        let start = d.loops[l.index()].first_coedge;
        let mut c = start;
        let mut rewritten = false;
        loop {
            let data = self.builder.data_mut();
            let old = &d.coedges[c.index()];
            let mut out = old.clone();
            match out.edge {
                Some(e) => {
                    let taken = self.edges[e.index()];
                    if taken == NONE {
                        self.builder
                            .broken(Entity::Edge(e), "edge not taken before its face");
                        return false;
                    }
                    out.edge = Some(EdgeId(taken));
                }
                None => {
                    let at = data.coedges.len() - first;
                    let shift = base
                        .face_geometry(from)
                        .and_then(|g| g.shifts.get(rank)?.get(at).copied())
                        .unwrap_or(DVec2::ZERO);
                    if let Some((pcurve, range)) = rewrite(old, shift)
                        && (pcurve != old.pcurve || range != old.pcurve_range)
                    {
                        out.pcurve = pcurve;
                        out.pcurve_range = range;
                        rewritten = true;
                    }
                    if let Some(v) = out.vertex {
                        let slot = self.vertices[v.index()];
                        let kept = if slot == NONE {
                            let n = data.vertices.len() as u32;
                            data.vertices.push(d.vertices[v.index()]);
                            self.vertices[v.index()] = n;
                            n
                        } else {
                            slot
                        };
                        out.vertex = Some(VertexId(kept));
                    }
                }
            }
            let data = self.builder.data_mut();
            let here = data.coedges.len();
            out.loop_ = loop_id;
            out.next = CoedgeId::from_index(here + 1);
            out.prev = CoedgeId::from_index(here.saturating_sub(1));
            out.mate = None;
            data.coedges.push(out);
            c = old.next;
            if c == start {
                break;
            }
        }
        let data = self.builder.data_mut();
        let last = data.coedges.len() - 1;
        data.coedges[first].prev = CoedgeId::from_index(last);
        data.coedges[last].next = CoedgeId::from_index(first);
        data.loops.push(Loop {
            face: to,
            first_coedge: CoedgeId::from_index(first),
        });
        if let Some(face) = data.faces.get_mut(to.index()) {
            face.loops.push(loop_id);
        }
        rewritten
    }

    /// Finishes the body as [`BodyBuilder::build_carrying`] does, `claims`
    /// naming the new faces that may equal a face of one of `sources`.
    ///
    /// # Errors
    /// As [`BodyBuilder::build`].
    pub fn build(
        self,
        tol: &Tol,
        sources: &[&Body],
        claims: &[Carried],
    ) -> Result<Body, TopoError> {
        finish(
            self.builder,
            tol,
            Some(Known {
                sources,
                claims,
                kept: Some(&self.kept),
            }),
        )
    }
}
