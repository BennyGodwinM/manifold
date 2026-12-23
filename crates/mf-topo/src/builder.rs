//! Construction of bodies.

use mf_geom::{Curve2, Curve3, Surface};
use mf_math::{DVec3, Interval, Tol};

use crate::body::{Body, BodyData};
use crate::entity::{BodyKind, Coedge, Edge, Face, Loop, Shell, Tag, Vertex};
use crate::error::TopoError;
use crate::ids::{CoedgeId, EdgeId, Entity, FaceId, LoopId, ShellId, VertexId};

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
            tag: None,
        });
        EdgeId::from_index(self.data.edges.len() - 1)
    }

    /// Labels an edge.
    pub fn tag_edge(&mut self, edge: EdgeId, tag: Tag) {
        match self.data.edges.get_mut(edge.index()) {
            Some(e) => e.tag = Some(tag),
            None => self.broken(Entity::Edge(edge), "unknown edge"),
        }
    }

    /// Adds a face without loops; give it its outer loop first.
    pub fn face(&mut self, surface: Surface, reversed: bool, tag: Option<Tag>) -> FaceId {
        self.data.faces.push(Face {
            surface,
            reversed,
            loops: Vec::new(),
            shell: ShellId(0),
            tag,
        });
        FaceId::from_index(self.data.faces.len() - 1)
    }

    /// Adds a loop of coedges, in order, to a face.
    pub fn add_loop(&mut self, face: FaceId, coedges: Vec<CoedgeSpec>) -> LoopId {
        let id = LoopId::from_index(self.data.loops.len());
        let n = coedges.len();
        if face.index() >= self.data.faces.len() || n == 0 {
            self.broken(Entity::Face(face), "unknown face or empty loop");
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

    fn broken(&mut self, entity: Entity, reason: &'static str) {
        self.error
            .get_or_insert(TopoError::Structure { entity, reason });
    }

    /// Links mates, groups faces into shells, finds which shells are voids and
    /// checks the result.
    pub fn build(mut self, tol: &Tol) -> Result<Body, TopoError> {
        if let Some(e) = self.error {
            return Err(e);
        }
        let uses = edge_uses(&self.data);
        for u in &uses {
            if let &[a, b] = u.as_slice()
                && self.data.coedges[a].reversed != self.data.coedges[b].reversed
            {
                self.data.coedges[a].mate = Some(CoedgeId::from_index(b));
                self.data.coedges[b].mate = Some(CoedgeId::from_index(a));
            }
        }
        group_shells(&mut self.data, &uses);
        let mut body = Body::try_from(self.data)?;
        let voids: Vec<bool> = body
            .shell_ids()
            .map(|s| {
                body.data.kind == BodyKind::Solid
                    && crate::integrate::shell_volume(&body, s).is_ok_and(|v| v < 0.0)
            })
            .collect();
        for (shell, void) in body.data.shells.iter_mut().zip(voids) {
            shell.void = void;
        }
        let defects = body.check(tol);
        if defects.is_empty() {
            Ok(body)
        } else {
            Err(TopoError::Invalid(defects))
        }
    }
}

/// Coedge positions using each edge (out-of-range edges are ignored here and
/// rejected by validation).
fn edge_uses(data: &BodyData) -> Vec<Vec<usize>> {
    let mut uses = vec![Vec::new(); data.edges.len()];
    for (i, c) in data.coedges.iter().enumerate() {
        if let Some(u) = c.edge.and_then(|e| uses.get_mut(e.index())) {
            u.push(i);
        }
    }
    uses
}

/// Shells are the edge-connected sets of faces, ordered by their first face.
fn group_shells(data: &mut BodyData, uses: &[Vec<usize>]) {
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut parent: Vec<usize> = (0..data.faces.len()).collect();
    let face_of = |c: usize| data.loops[data.coedges[c].loop_.index()].face.index();
    for u in uses {
        for pair in u.windows(2) {
            let a = root(&mut parent, face_of(pair[0]));
            let b = root(&mut parent, face_of(pair[1]));
            parent[a.max(b)] = a.min(b);
        }
    }
    let mut shell_of_root = vec![None; data.faces.len()];
    data.shells.clear();
    for i in 0..data.faces.len() {
        let r = root(&mut parent, i);
        let s = *shell_of_root[r].get_or_insert_with(|| {
            data.shells.push(Shell {
                faces: Vec::new(),
                void: false,
            });
            data.shells.len() - 1
        });
        data.shells[s].faces.push(FaceId::from_index(i));
        data.faces[i].shell = ShellId::from_index(s);
    }
}
