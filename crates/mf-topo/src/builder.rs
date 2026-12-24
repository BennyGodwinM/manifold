//! Construction of bodies.

use std::collections::BTreeSet;

use mf_geom::{Curve2, Curve3, Surface};
use mf_math::{DVec3, Interval, Tol};

use crate::body::{Body, BodyData};
use crate::carry::{Carried, same_face, same_loops};
use crate::entity::{BodyKind, Coedge, Edge, Face, Loop, Shell, Vertex};
use crate::error::TopoError;
use crate::ids::{CoedgeId, EdgeId, Entity, FaceId, LoopId, ShellId, VertexId};
use crate::name::{FaceName, Origin, assign};
use crate::reason::Reason;
use crate::splice::Kept;

/// One coedge of a loop being added; see the crate conventions.
#[derive(Debug, Clone)]
pub enum CoedgeSpec {
    /// A use of an edge.
    Edge {
        /// The edge.
        edge: EdgeId,
        /// Whether the loop runs against the edge.
        reversed: bool,
        /// Parameter-space curve in the loop direction.
        pcurve: Curve2,
        /// Range on the pcurve.
        range: Interval,
    },
    /// A side of the parameter rectangle collapsed to a vertex.
    Degenerate {
        /// The singular vertex.
        vertex: VertexId,
        /// Parameter-space curve in the loop direction.
        pcurve: Curve2,
        /// Range on the pcurve.
        range: Interval,
    },
}

/// Collects entities and turns them into a checked [`Body`].
#[derive(Debug, Clone)]
pub struct BodyBuilder {
    data: BodyData,
    /// First bad reference, reported by `build`.
    error: Option<TopoError>,
}

impl BodyBuilder {
    /// An empty builder.
    pub fn new(kind: BodyKind) -> Self {
        BodyBuilder {
            data: BodyData {
                kind,
                vertices: Vec::new(),
                edges: Vec::new(),
                coedges: Vec::new(),
                loops: Vec::new(),
                faces: Vec::new(),
                shells: Vec::new(),
            },
            error: None,
        }
    }

    /// Room for a body about the size of `like`.
    pub(crate) fn reserve(&mut self, like: &BodyData) {
        let room = |n: usize| n + n / 16 + 64;
        self.data.vertices.reserve(room(like.vertices.len()));
        self.data.edges.reserve(room(like.edges.len()));
        self.data.coedges.reserve(room(like.coedges.len()));
        self.data.loops.reserve(room(like.loops.len()));
        self.data.faces.reserve(room(like.faces.len()));
    }

    pub(crate) fn data_mut(&mut self) -> &mut BodyData {
        &mut self.data
    }

    /// Adds a vertex.
    pub fn vertex(&mut self, point: DVec3) -> VertexId {
        self.data.vertices.push(Vertex { point });
        VertexId::from_index(self.data.vertices.len() - 1)
    }

    /// Adds an edge over `range` of `curve`.
    pub fn edge(
        &mut self,
        curve: Curve3,
        range: Interval,
        start: VertexId,
        end: VertexId,
    ) -> EdgeId {
        self.data.edges.push(Edge {
            curve,
            range,
            start,
            end,
        });
        EdgeId::from_index(self.data.edges.len() - 1)
    }

    /// Adds a face without loops; give it its outer loop first.
    pub fn face(&mut self, surface: Surface, reversed: bool, name: Option<FaceName>) -> FaceId {
        self.data.faces.push(Face {
            surface,
            reversed,
            loops: Vec::new(),
            shell: ShellId(0),
            name,
        });
        FaceId::from_index(self.data.faces.len() - 1)
    }

    /// Adds a loop of coedges, in order, to a face.
    pub fn add_loop(&mut self, face: FaceId, coedges: Vec<CoedgeSpec>) -> LoopId {
        let id = LoopId::from_index(self.data.loops.len());
        let n = coedges.len();
        if face.index() >= self.data.faces.len() || n == 0 {
            self.broken(Entity::Face(face), Reason::UnknownFaceOrEmptyLoop);
            return id;
        }
        let base = self.data.coedges.len();
        for (i, spec) in coedges.into_iter().enumerate() {
            let (edge, vertex, reversed, pcurve, pcurve_range) = match spec {
                CoedgeSpec::Edge {
                    edge,
                    reversed,
                    pcurve,
                    range,
                } => (Some(edge), None, reversed, pcurve, range),
                CoedgeSpec::Degenerate {
                    vertex,
                    pcurve,
                    range,
                } => (None, Some(vertex), false, pcurve, range),
            };
            self.data.coedges.push(Coedge {
                edge,
                vertex,
                reversed,
                pcurve,
                pcurve_range,
                loop_: id,
                next: CoedgeId::from_index(base + (i + 1) % n),
                prev: CoedgeId::from_index(base + (i + n - 1) % n),
                mate: None,
            });
        }
        self.data.loops.push(Loop {
            face,
            first_coedge: CoedgeId::from_index(base),
        });
        self.data.faces[face.index()].loops.push(id);
        id
    }

    pub(crate) fn broken(&mut self, entity: Entity, reason: Reason) {
        self.error
            .get_or_insert(TopoError::Structure { entity, reason });
    }

    /// Links mates, groups faces into shells, finds which shells are voids,
    /// numbers the pieces of face names canonically (replacing the pieces
    /// given to [`face`](Self::face)) and checks the result.
    pub fn build(self, tol: &Tol) -> Result<Body, TopoError> {
        finish(self, tol, None)
    }

    /// [`build`](Self::build), spending on the faces carried over from
    /// `sources` only what comparing them with their originals takes. A claim
    /// counts only if that source passed the checks at `tol` or tighter and
    /// the two faces are the same in everything the face checks read; the
    /// checks of the whole (edge uses, shells, names, vertex fans, shell
    /// orientation) always run. Shell volumes come from integrals kept per
    /// face.
    pub fn build_carrying(
        self,
        tol: &Tol,
        sources: &[&Body],
        carried: &[Carried],
    ) -> Result<Body, TopoError> {
        finish(
            self,
            tol,
            Some(Known {
                sources,
                claims: carried,
                kept: None,
            }),
        )
    }
}

/// What is known of a body being built from others.
pub(crate) struct Known<'a> {
    pub sources: &'a [&'a Body],
    pub claims: &'a [Carried],
    /// What was copied from a base body as it was.
    pub kept: Option<&'a Kept<'a>>,
}

pub(crate) fn finish(
    mut builder: BodyBuilder,
    tol: &Tol,
    known: Option<Known>,
) -> Result<Body, TopoError> {
    if let Some(e) = builder.error.take() {
        return Err(e);
    }
    let t = crate::timing::scope("build a shells");
    link(&mut builder.data);
    let mut body = Body::try_from(builder.data)?;
    drop(t);
    let t = crate::timing::scope("build a2 carry");
    let mut trusted = Vec::new();
    let mut kept_loops = Vec::new();
    if let Some(known) = &known {
        trusted = vec![false; body.data.faces.len()];
        kept_loops = vec![false; body.data.loops.len()];
        if let Some(kept) = known.kept.filter(|k| k.base.is_checked(tol)) {
            for l in &kept.loops {
                kept_loops[l.index()] = true;
            }
        }
        let mut compare = |face: FaceId, source: &Body, from: FaceId| {
            if same_face(&body, face, source, from) {
                body.inherit(face, source, from);
                if source.is_checked(tol) {
                    trusted[face.index()] = true;
                }
            } else if source.is_checked(tol) {
                for l in same_loops(&body, face, source, from, &kept_loops) {
                    kept_loops[l.index()] = true;
                }
            }
        };
        for c in known.claims {
            if let Some(source) = known.sources.get(c.source) {
                compare(c.face, source, c.from);
            }
        }
        if let Some(kept) = known.kept {
            let sound = kept.base.is_checked(tol);
            let mut rewritten = kept.rewritten.iter().peekable();
            // Kept faces come in the order of the base.
            for (from, &to) in kept.faces.iter().enumerate() {
                if to == u32::MAX {
                    continue;
                }
                let (face, from) = (FaceId(to), FaceId::from_index(from));
                if rewritten.next_if_eq(&&face).is_some() {
                    compare(face, kept.base, from);
                }
            }
            let mut rewritten = kept.rewritten.iter().peekable();
            for (from, &to) in kept.faces.iter().enumerate() {
                if to == u32::MAX || rewritten.next_if_eq(&&FaceId(to)).is_some() {
                    continue;
                }
                body.inherit(FaceId(to), kept.base, FaceId::from_index(from));
                trusted[to as usize] = sound;
            }
        }
    }
    drop(t);
    let t = crate::timing::scope("build b voids");
    let voids: Vec<bool> = body
        .shell_ids()
        .map(|s| {
            let summed = known.as_ref().and_then(|_| body.summed_shell_volume(s));
            body.data.kind == BodyKind::Solid
                && summed
                    .map_or_else(|| crate::integrate::shell_volume(&body, s).ok(), Some)
                    .is_some_and(|v| v < 0.0)
        })
        .collect();
    for (shell, void) in body.data.shells.iter_mut().zip(voids) {
        shell.void = void;
    }
    drop(t);
    let t = crate::timing::scope("build c names");
    let kept = known.as_ref().and_then(|k| k.kept);
    match kept.filter(|k| k.base.is_canonical(tol)) {
        Some(kept) => {
            let dirty = dirty_origins(&body, kept);
            assign(&mut body, tol, Some(&dirty));
        }
        None => assign(&mut body, tol, None),
    }
    drop(t);
    let t = crate::timing::scope("build d check");
    let defects = match &known {
        Some(known) => {
            // Faces round a vertex can only have changed where a face that is
            // not as it was touches it.
            let fans = known
                .kept
                .filter(|k| k.base.is_checked(tol))
                .map(|_| vertices_of(&body, |f| !trusted[f]));
            body.check_trusting(tol, &trusted, &kept_loops, fans.as_deref())
        }
        None => body.check(tol),
    };
    drop(t);
    if !defects.is_empty() {
        return Err(TopoError::Invalid(defects));
    }
    body.set_checked(tol);
    body.set_canonical(tol);
    if let Some(kept) = kept {
        let _t = crate::timing::scope("build e apart");
        body.inherit_separated(kept.base, &kept.new_vertices, &kept.new_edges);
    }
    Ok(body)
}

/// The vertices of the faces `changed` accepts.
fn vertices_of(body: &Body, changed: impl Fn(usize) -> bool) -> Vec<bool> {
    let d = &body.data;
    let mut out = vec![false; d.vertices.len()];
    for (i, f) in d.faces.iter().enumerate() {
        if !changed(i) {
            continue;
        }
        for &l in &f.loops {
            for c in body.coedges_of_loop(l) {
                let c = &d.coedges[c.index()];
                if let Some(e) = c.edge {
                    out[d.edges[e.index()].start.index()] = true;
                    out[d.edges[e.index()].end.index()] = true;
                }
                if let Some(v) = c.vertex {
                    out[v.index()] = true;
                }
            }
        }
    }
    out
}

/// The origins whose pieces may differ from those in the base: of faces that
/// are new or gone, and of kept faces beside one that is new.
fn dirty_origins(body: &Body, kept: &Kept) -> BTreeSet<Origin> {
    let d = &body.data;
    let mut same = vec![false; d.faces.len()];
    let mut out = BTreeSet::new();
    let mut add = |name: Option<FaceName>| {
        if let Some(n) = name {
            out.insert(n.origin);
        }
    };
    for (from, &to) in kept.faces.iter().enumerate() {
        if to == u32::MAX {
            add(kept.base.data.faces[from].name);
        } else {
            same[to as usize] = true;
        }
    }
    for &f in &kept.rewritten {
        same[f.index()] = false;
    }
    let face_of = |c: CoedgeId| d.loops[d.coedges[c.index()].loop_.index()].face;
    for (i, f) in d.faces.iter().enumerate() {
        if same[i] {
            continue;
        }
        add(f.name);
        for &l in &f.loops {
            for c in body.coedges_of_loop(l) {
                if let Some(m) = d.coedges[c.index()].mate {
                    add(d.faces[face_of(m).index()].name);
                }
            }
        }
    }
    out
}

/// Links the mates and groups the faces into shells: the edge-connected sets,
/// ordered by their first face.
fn link(data: &mut BodyData) {
    const NONE: u32 = u32::MAX;
    fn root(parent: &mut [u32], mut i: u32) -> u32 {
        while parent[i as usize] != i {
            parent[i as usize] = parent[parent[i as usize] as usize];
            i = parent[i as usize];
        }
        i
    }
    // The first two uses of each edge and whether there are more.
    let mut uses = vec![[NONE; 2]; data.edges.len()];
    let mut more = vec![false; data.edges.len()];
    let mut parent: Vec<u32> = (0..data.faces.len() as u32).collect();
    let (loops, faces) = (&data.loops, data.faces.len());
    let coedges = &data.coedges;
    let face_of = |c: usize| {
        let l = loops.get(coedges[c].loop_.index());
        l.map(|l| l.face.index()).filter(|&f| f < faces)
    };
    for (i, c) in coedges.iter().enumerate() {
        let Some(e) = c.edge.map(|e| e.index()).filter(|&e| e < uses.len()) else {
            continue;
        };
        let first = uses[e][0];
        if first == NONE {
            uses[e][0] = i as u32;
            continue;
        }
        if uses[e][1] == NONE {
            uses[e][1] = i as u32;
        } else {
            more[e] = true;
        }
        if let (Some(a), Some(b)) = (face_of(first as usize), face_of(i)) {
            let a = root(&mut parent, a as u32);
            let b = root(&mut parent, b as u32);
            parent[a.max(b) as usize] = a.min(b);
        }
    }
    for (e, &[a, b]) in uses.iter().enumerate() {
        if b != NONE && !more[e] {
            let (a, b) = (a as usize, b as usize);
            if data.coedges[a].reversed != data.coedges[b].reversed {
                data.coedges[a].mate = Some(CoedgeId::from_index(b));
                data.coedges[b].mate = Some(CoedgeId::from_index(a));
            }
        }
    }
    let mut shell_of_root = vec![NONE; data.faces.len()];
    data.shells.clear();
    for i in 0..data.faces.len() {
        let r = root(&mut parent, i as u32) as usize;
        if shell_of_root[r] == NONE {
            shell_of_root[r] = data.shells.len() as u32;
            data.shells.push(Shell {
                faces: Vec::new(),
                void: false,
            });
        }
        let s = shell_of_root[r] as usize;
        data.shells[s].faces.push(FaceId::from_index(i));
        data.faces[i].shell = ShellId::from_index(s);
    }
}
