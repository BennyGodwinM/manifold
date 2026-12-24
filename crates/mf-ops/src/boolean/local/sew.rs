//! The result spliced into the first body, with ids in the order the whole
//! operation gives them.

use mf_geom::Surface;
use mf_topo::timing::scope;
use mf_topo::{Body, Carried, CoedgeSpec, EdgeId, FaceId, Splice, VertexId};

use super::super::Cx;
use super::super::arrange::{Half, degenerate_side};
use super::super::assemble::{Kept, Slot};
use super::super::input::{Model, Partial};
use super::super::region::param_step;
use super::super::split::Graph;
use super::{Maps, NONE, Refused};

pub(super) struct Parts<'a> {
    pub a: &'a Body,
    pub b: &'a Body,
    pub model: &'a Model,
    pub graph: &'a Graph,
    pub maps: &'a Maps,
    pub partial: &'a Partial,
    pub keeps: bool,
}

/// Takes vertices and graph edges into the splice, giving ids in the order the
/// whole operation gives them.
struct Sewing<'a, 'b> {
    p: &'a Parts<'a>,
    out: Splice<'b>,
    vertices: Vec<u32>,
    edges: Vec<u32>,
}

impl Sewing<'_, '_> {
    fn vertex(&mut self, v: usize) -> VertexId {
        if let Some(base) = self.p.maps.base_vertex(v) {
            return self.out.keep_vertex(base);
        }
        if self.vertices[v] == NONE {
            self.vertices[v] = self.out.vertex(self.p.model.pool.points[v]).index() as u32;
        }
        VertexId::from_index(self.vertices[v] as usize)
    }

    /// Graph edge `e`; `from` is the edge of the first body it is a piece of.
    fn edge(&mut self, e: usize, from: Option<usize>) {
        if self.edges[e] != NONE {
            return;
        }
        let ge = &self.p.graph.edges[e];
        let unchanged = from.is_some_and(|i| {
            let old = &self.p.a.data().edges[i];
            let ends = ge.ends.map(|v| self.p.maps.base_vertex(v));
            old.range == ge.range
                && ends == [Some(old.start), Some(old.end)]
                && old.curve == ge.curve
        });
        let id = match from {
            Some(i) if unchanged => self.out.keep_edge(EdgeId::from_index(i)),
            _ => {
                let start = self.vertex(ge.ends[0]);
                let end = self.vertex(ge.ends[1]);
                self.out.edge(ge.curve.clone(), ge.range, start, end)
            }
        };
        self.edges[e] = id.index() as u32;
    }
}

pub(super) fn splice(cx: &Cx, p: &Parts, faces: &[Kept]) -> Result<Body, Refused> {
    let (g, d) = (p.graph, p.a.data());
    // Uses of each graph edge: forward and backward.
    let mut uses = vec![[0u32; 2]; g.edges.len()];
    for f in faces {
        for h in f.loops.iter().flatten() {
            if let Some(e) = h.edge {
                uses[e][usize::from(h.reversed)] += 1;
            }
        }
    }
    if p.keeps {
        for c in &d.coedges {
            let face = d.loops[c.loop_.index()].face.index();
            if p.partial.active[face] {
                continue;
            }
            if let Some(e) = c.edge
                && p.partial.frozen[e.index()]
            {
                let k = p.maps.edge_at[e.index()] as usize;
                uses[g.pieces[k][0].edge][usize::from(c.reversed)] += 1;
            }
        }
    }
    if uses.iter().any(|&u| u != [0, 0] && u != [1, 1]) {
        return Err("the result would not be manifold");
    }
    let copying = scope("bool 8a copy");
    let mut s = Sewing {
        p,
        out: Splice::new(p.a),
        vertices: vec![NONE; p.model.pool.points.len()],
        edges: vec![NONE; g.edges.len()],
    };
    // Loops left out bring their edges along where their face is in the result.
    // Edges of the first body in its order, then the rest of the graph's.
    let mut left = vec![false; d.edges.len()];
    for &(f, rank) in faces.iter().flat_map(|f| &f.left_out) {
        let id = p.model.faces[f].id;
        let l =
            p.a.face(id)
                .and_then(|x| x.loops.get(rank as usize).copied());
        let l = l.ok_or("a missing loop")?;
        for c in p.a.coedges_of_loop(l) {
            if let Some(e) = p.a.coedge(c).and_then(|c| c.edge) {
                left[e.index()] = true;
            }
        }
    }
    for i in 0..d.edges.len() {
        let k = p.maps.edge_at[i];
        if k == NONE {
            if p.keeps || left[i] {
                s.out.keep_edge(EdgeId::from_index(i));
            }
            continue;
        }
        for piece in &g.pieces[k as usize] {
            if uses[piece.edge] != [0, 0] {
                s.edge(piece.edge, Some(i));
            }
        }
    }
    for (e, u) in uses.iter().enumerate() {
        if *u != [0, 0] {
            s.edge(e, None);
        }
    }
    // Faces in the order of the first body, those of the second after.
    let mut claims = Vec::with_capacity(faces.len());
    let mut rest = faces.iter().peekable();
    let mut add = |s: &mut Sewing, f: &Kept| {
        let face = s.out.face(f.surface.clone(), f.reversed, f.name);
        let from = &p.model.faces[f.face];
        claims.push(Carried {
            face,
            source: from.body,
            from: from.id,
        });
        let plain: Vec<Slot> = (0..f.loops.len()).map(Slot::Loop).collect();
        let order = if f.order.is_empty() { &plain } else { &f.order };
        for &slot in order {
            match slot {
                Slot::Loop(i) => {
                    let coedges = f.loops[i].iter().map(|h| coedge(s, h)).collect();
                    s.out.add_loop(face, coedges);
                }
                Slot::LeftOut(from, rank) => {
                    let id = p.model.faces[from].id;
                    s.out.keep_loop(face, id, rank as usize);
                }
            }
        }
    };
    for i in 0..d.faces.len() {
        let at = p.maps.faces[i];
        if at == NONE {
            if p.keeps {
                keep(cx, &mut s, FaceId::from_index(i))?;
            }
            continue;
        }
        while let Some(f) = rest.next_if(|f| f.at <= at as usize) {
            add(&mut s, f);
        }
    }
    for f in rest {
        add(&mut s, f);
    }
    drop(copying);
    s.out
        .build(cx.tol, &[p.a, p.b], &claims)
        .map_err(|_| "the spliced body does not pass")
}

fn coedge(s: &mut Sewing, h: &Half) -> CoedgeSpec {
    match h.edge {
        Some(e) => CoedgeSpec::Edge {
            edge: EdgeId::from_index(s.edges[e] as usize),
            reversed: h.reversed,
            pcurve: h.pcurve.clone(),
            range: h.range,
        },
        None => CoedgeSpec::Degenerate {
            vertex: s.vertex(h.ends[0]),
            pcurve: h.pcurve.clone(),
            range: h.range,
        },
    }
}

/// A carried face, with its singular sides written as the whole operation
/// writes them.
fn keep(cx: &Cx, s: &mut Sewing, id: FaceId) -> Result<(), Refused> {
    let face = s.p.a.face(id).ok_or("a missing face")?;
    let geometry = s.p.a.face_geometry(id).ok_or("a face without geometry")?;
    let window = geometry.window.ok_or("a face without a window")?;
    let surface: &Surface = &face.surface;
    let eps = std::cell::OnceCell::new();
    s.out.keep_face(id, &|c, shift| {
        let eps = eps.get_or_init(|| param_step(surface, window, cx.tol.linear));
        degenerate_side(&c.pcurve, c.pcurve_range, shift, *eps)
    });
    Ok(())
}
