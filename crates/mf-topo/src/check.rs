//! The validity checker.

use std::fmt;

use mf_geom::{Curve2, ParamCurve, ParamSurface, Surface};
use mf_math::{Aabb3, DVec2, DVec3, Interval, Tol};

use crate::body::Body;
use crate::check_loops::{LoopFault, face_loops, split_vertices};
use crate::entity::{BodyKind, Coedge, Face};
use crate::error::TopoError;
use crate::ids::{CoedgeId, EdgeId, Entity, FaceId, LoopId, ShellId, VertexId};
use crate::integrate::{SHELL_ACCURACY, bounded, integrate_face};

/// Samples per pcurve when comparing it with its edge.
const SAMPLES: usize = 8;

/// The rule a defect breaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefectKind {
    /// A coedge does not end at the vertex where the next starts.
    LoopNotConnected,
    /// Consecutive pcurves do not meet, or the loop winds round a period.
    LoopOpenInParameterSpace,
    /// An edge has the wrong number of uses.
    EdgeUseCount,
    /// A mate is missing, one-sided or on another edge.
    MateMismatch,
    /// The two uses of an edge run the same way.
    MateSameSense,
    /// A vertex is not at the end of its edge curve.
    VertexOffCurve,
    /// An edge has no length.
    DegenerateEdge,
    /// A pcurve on its surface does not follow its edge or singular vertex.
    PcurveMismatch,
    /// A pcurve leaves the surface's parameter domain.
    OutsideDomain,
    /// A loop winds the wrong way for its role.
    LoopOrientation,
    /// A shell is not edge-connected.
    ShellNotConnected,
    /// The Euler-Poincare relation cannot hold.
    EulerPoincare,
    /// A shell's normals point the wrong way, or a void is not enclosed.
    ShellOrientation,
    /// A vertex or edge is not used.
    Unused,
    /// The body has no faces.
    Empty,
    /// Geometry could not be integrated.
    Integration,
    /// An inner loop does not lie inside its face's outer loop.
    InnerLoopOutside,
    /// Two loops of one face cross or touch away from a shared vertex.
    LoopCrossing,
    /// A loop crosses or touches itself away from a shared vertex.
    LoopSelfIntersection,
    /// The faces round a vertex of a solid do not form a single fan.
    NonManifoldVertex,
    /// Two faces have the same name.
    DuplicateName,
}

/// One broken rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Defect {
    /// Which entity.
    pub entity: Entity,
    /// Which rule.
    pub kind: DefectKind,
    /// Human-readable detail.
    pub reason: String,
}

impl fmt::Display for Defect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {:?}: {}", self.entity, self.kind, self.reason)
    }
}

struct Checker<'a> {
    body: &'a Body,
    tol: &'a Tol,
    out: Vec<Defect>,
    /// Faces known to pass the checks of a face on its own, and their edges.
    /// Empty when nothing is known.
    faces: &'a [bool],
    edges: Vec<bool>,
    /// Loops of other faces known to pass the checks of a loop on its own, and
    /// of two such together.
    loops: &'a [bool],
}

impl Checker<'_> {
    fn add(&mut self, entity: Entity, kind: DefectKind, reason: impl Into<String>) {
        self.out.push(Defect {
            entity,
            kind,
            reason: reason.into(),
        });
    }

    fn edges(&mut self) {
        let d = &self.body.data;
        for (i, e) in d.edges.iter().enumerate() {
            if self.edges.get(i) == Some(&true) {
                continue;
            }
            let at = Entity::Edge(EdgeId::from_index(i));
            for (v, t) in [(e.start, e.range.lo), (e.end, e.range.hi)] {
                let gap = e.curve.eval(t).distance(d.vertices[v.index()].point);
                if gap.is_nan() || gap > self.tol.linear {
                    self.add(
                        Entity::Vertex(v),
                        DefectKind::VertexOffCurve,
                        format!("{gap:e} from the end of edge {i}"),
                    );
                }
            }
            // A closed edge has coincident ends, so measure through the middle.
            let extent = e.curve.eval(e.range.mid()) - e.curve.eval(e.range.lo);
            if e.range.length() <= 0.0 || extent.length() <= self.tol.linear {
                self.add(at, DefectKind::DegenerateEdge, "edge has no length");
            }
        }
    }

    fn mates(&mut self) {
        let d = &self.body.data;
        // Uses of each edge running forward and backward.
        let mut senses = vec![[0usize; 2]; d.edges.len()];
        let mut vertex_used = vec![false; d.vertices.len()];
        for c in &d.coedges {
            if let Some(e) = c.edge {
                senses[e.index()][usize::from(c.reversed)] += 1;
            }
            if let Some(v) = c.vertex {
                vertex_used[v.index()] = true;
            }
        }
        for e in &d.edges {
            vertex_used[e.start.index()] = true;
            vertex_used[e.end.index()] = true;
        }
        for (i, used) in vertex_used.iter().enumerate() {
            if !used {
                let at = Entity::Vertex(VertexId::from_index(i));
                self.add(at, DefectKind::Unused, "vertex is not used");
            }
        }
        for (i, &[forward, backward]) in senses.iter().enumerate() {
            let n = forward + backward;
            let at = Entity::Edge(EdgeId::from_index(i));
            let ok = match d.kind {
                BodyKind::Solid => n == 2,
                BodyKind::Sheet => n == 1 || n == 2,
            };
            if !ok {
                let kind = if n == 0 {
                    DefectKind::Unused
                } else {
                    DefectKind::EdgeUseCount
                };
                self.add(at, kind, format!("edge is used {n} times"));
            }
        }
        for (i, c) in d.coedges.iter().enumerate() {
            let id = CoedgeId::from_index(i);
            let at = Entity::Coedge(id);
            let Some(e) = c.edge else {
                if c.mate.is_some() {
                    self.add(at, DefectKind::MateMismatch, "degenerate coedge has a mate");
                }
                continue;
            };
            let Some(m) = c.mate else {
                let [forward, backward] = senses[e.index()];
                if forward + backward == 2 {
                    let same = forward != backward;
                    let (kind, why) = if same {
                        (
                            DefectKind::MateSameSense,
                            "both uses of the edge run the same way",
                        )
                    } else {
                        (DefectKind::MateMismatch, "mate is missing")
                    };
                    self.add(at, kind, why);
                }
                continue;
            };
            let other = &d.coedges[m.index()];
            if m == id || other.mate != Some(id) || other.edge != c.edge {
                self.add(
                    at,
                    DefectKind::MateMismatch,
                    format!("mate {m} is not the other use of edge {e}"),
                );
            } else if other.reversed == c.reversed {
                self.add(
                    at,
                    DefectKind::MateSameSense,
                    "mates run the same way along the edge",
                );
            }
        }
    }

    fn face(&mut self, id: FaceId) {
        let face = &self.body.data.faces[id.index()];
        let at = Entity::Face(id);
        let Some((u, v)) = self.body.face_param_bounds(id) else {
            self.add(
                at,
                DefectKind::OutsideDomain,
                "pcurve bounds cannot be found",
            );
            return;
        };
        if !bounded(&face.surface, u, v) {
            self.add(
                at,
                DefectKind::OutsideDomain,
                "pcurves span too many periods",
            );
            return;
        }
        for (rank, &l) in face.loops.iter().enumerate() {
            if self.loops.get(l.index()) != Some(&true) {
                self.loop_(face, l, rank);
            }
        }
        self.placement(face, (u, v));
    }

    /// How the loops of a face lie in parameter space.
    fn placement(&mut self, face: &Face, bounds: (Interval, Interval)) {
        for fault in face_loops(self.body, face, bounds, self.tol.linear, self.loops) {
            let (id, kind, reason) = match fault {
                LoopFault::SelfIntersection(l, x) => (
                    l,
                    DefectKind::LoopSelfIntersection,
                    format!("loop meets itself at ({}, {})", x.x, x.y),
                ),
                LoopFault::Crossing(l, other, x) => (
                    l,
                    DefectKind::LoopCrossing,
                    format!("loop meets loop {other} at ({}, {})", x.x, x.y),
                ),
                LoopFault::Outside(l) => (
                    l,
                    DefectKind::InnerLoopOutside,
                    "inner loop is not inside the outer loop".to_owned(),
                ),
            };
            self.add(Entity::Loop(id), kind, reason);
        }
    }

    fn names(&mut self) {
        let faces = self.body.data.faces.iter().enumerate();
        let mut named: Vec<_> = faces.filter_map(|(i, f)| f.name.map(|n| (n, i))).collect();
        named.sort_unstable();
        // Every holder of a name but its first.
        let mut taken: Vec<_> = named
            .windows(2)
            .filter(|w| w[0].0 == w[1].0)
            .map(|w| (w[1].1, w[1].0))
            .collect();
        taken.sort_unstable();
        for (i, n) in taken {
            let at = Entity::Face(FaceId::from_index(i));
            self.add(
                at,
                DefectKind::DuplicateName,
                format!("name {n:?} is taken"),
            );
        }
    }

    /// Looks at the vertices marked in `only`, or at all of them.
    fn vertices(&mut self, only: Option<&[bool]>) {
        for (v, fans) in split_vertices(self.body, only) {
            self.add(
                Entity::Vertex(v),
                DefectKind::NonManifoldVertex,
                format!("faces form {fans} separate fans round the vertex"),
            );
        }
    }

    fn loop_(&mut self, face: &Face, id: LoopId, rank: usize) {
        let body = self.body;
        let (coedges, winding) = body.loop_uv(id);
        let at = Entity::Loop(id);
        if winding != DVec2::ZERO {
            self.add(
                at,
                DefectKind::LoopOpenInParameterSpace,
                "loop winds round a periodic direction without a seam",
            );
        }
        let n = coedges.len();
        for k in 0..n {
            let (c, shift) = coedges[k];
            let (next, next_shift) = coedges[(k + 1) % n];
            let ends = (body.coedge_vertices(c), body.coedge_vertices(next));
            if let (Some((_, end)), Some((start, _))) = ends
                && end != start
            {
                self.add(
                    Entity::Coedge(c),
                    DefectKind::LoopNotConnected,
                    format!("ends at vertex {end}, next starts at vertex {start}"),
                );
            }
            let a = &body.data.coedges[c.index()];
            let b = &body.data.coedges[next.index()];
            let end = a.pcurve.eval(a.pcurve_range.hi) + shift;
            // The last join closes the loop: compare with the first coedge
            // after its own winding shift.
            let mut start = b.pcurve.eval(b.pcurve_range.lo) + next_shift;
            if k + 1 == n {
                start += winding;
            }
            let d = face.surface.derivs(end.x, end.y);
            let gap = (end - start).length() * d.du.length().max(d.dv.length());
            if gap.is_nan() || gap > self.tol.linear {
                self.add(
                    Entity::Coedge(c),
                    DefectKind::LoopOpenInParameterSpace,
                    format!("pcurve end is {gap:e} from the next pcurve"),
                );
            }
        }
        for &(c, _) in &coedges {
            self.pcurve(face, c);
        }
        // Signed area in parameter space, by the integral of u dv.
        let mut area = 0.0;
        for &(c, shift) in &coedges {
            let co = &body.data.coedges[c.index()];
            for w in co.pcurve.breaks(co.pcurve_range).windows(2) {
                let part = mf_math::quad::gauss_legendre(
                    |s| {
                        let d = co.pcurve.derivs(s);
                        (d[0].x + shift.x) * d[1].y
                    },
                    w[0],
                    w[1],
                    12,
                );
                area += part.unwrap_or(f64::NAN);
            }
        }
        let outward = if face.reversed { -area } else { area };
        let wanted = if rank == 0 { 1.0 } else { -1.0 };
        // NaN fails too.
        if outward.is_nan() || outward * wanted <= 0.0 {
            let role = if rank == 0 { "outer" } else { "inner" };
            self.add(
                at,
                DefectKind::LoopOrientation,
                format!("{role} loop has signed area {outward:e} about the face normal"),
            );
        }
    }

    fn pcurve(&mut self, face: &Face, id: CoedgeId) {
        let d = &self.body.data;
        let c: &Coedge = &d.coedges[id.index()];
        let r = c.pcurve_range;
        let mut mismatch: f64 = 0.0;
        let mut outside: f64 = 0.0;
        for k in 0..=SAMPLES {
            let f = k as f64 / SAMPLES as f64;
            let uv = c.pcurve.eval(r.lerp(f));
            outside = outside.max(domain_excess(&face.surface, uv));
            let p = face.surface.eval(uv.x, uv.y);
            let target = match (c.edge, c.vertex) {
                (Some(e), _) => {
                    let e = &d.edges[e.index()];
                    let g = if c.reversed { 1.0 - f } else { f };
                    e.curve.eval(e.range.lerp(g))
                }
                (None, Some(v)) => d.vertices[v.index()].point,
                (None, None) => continue,
            };
            let gap = p.distance(target);
            // NaN must count as a mismatch.
            mismatch = if gap.is_nan() {
                f64::INFINITY
            } else {
                mismatch.max(gap)
            };
        }
        if mismatch > self.tol.linear {
            self.add(
                Entity::Coedge(id),
                DefectKind::PcurveMismatch,
                format!("surface point is {mismatch:e} from the edge or vertex"),
            );
        }
        if outside > self.tol.linear {
            self.add(
                Entity::Coedge(id),
                DefectKind::OutsideDomain,
                format!("pcurve is {outside:e} outside the surface domain"),
            );
        }
    }

    fn shells(&mut self) {
        let body = self.body;
        let d = &body.data;
        // The last shell to have met each face, vertex and edge.
        let mut seen = vec![0u32; d.faces.len()];
        let mut vertex = vec![0u32; d.vertices.len()];
        let mut edge = vec![0u32; d.edges.len()];
        let mut stack = Vec::new();
        for s in body.shell_ids() {
            let stamp = s.index() as u32 + 1;
            let faces = body.faces_of_shell(s);
            seen[faces[0].index()] = stamp;
            stack.push(faces[0]);
            let mut reached = 1;
            while let Some(f) = stack.pop() {
                for &l in body.loops_of_face(f) {
                    for c in body.coedges_of_loop(l) {
                        let mate = d.coedges[c.index()].mate;
                        if let Some(g) = mate.and_then(|m| body.face_of_coedge(m))
                            && seen[g.index()] != stamp
                        {
                            seen[g.index()] = stamp;
                            reached += 1;
                            stack.push(g);
                        }
                    }
                }
            }
            let at = Entity::Shell(s);
            if reached != faces.len() || faces.iter().any(|f| seen[f.index()] != stamp) {
                self.add(
                    at,
                    DefectKind::ShellNotConnected,
                    "faces are not edge-connected",
                );
            }
            if body.kind() != BodyKind::Solid {
                continue;
            }
            // V - E + 2F - L, counting each vertex and edge once.
            let mut euler = 2 * faces.len() as i64;
            for &f in faces {
                for &l in body.loops_of_face(f) {
                    euler -= 1;
                    for c in body.coedges_of_loop(l) {
                        if let Some((a, b)) = body.coedge_vertices(c) {
                            for v in [a, b] {
                                if vertex[v.index()] != stamp {
                                    vertex[v.index()] = stamp;
                                    euler += 1;
                                }
                            }
                        }
                        if let Some(e) = d.coedges[c.index()].edge
                            && edge[e.index()] != stamp
                        {
                            edge[e.index()] = stamp;
                            euler -= 1;
                        }
                    }
                }
            }
            if euler > 2 || euler % 2 != 0 {
                self.add(
                    at,
                    DefectKind::EulerPoincare,
                    format!("V - E + 2F - L = {euler} is not 2 - 2 * genus"),
                );
            }
        }
    }

    fn orientation(&mut self) {
        let body = self.body;
        let boxes: Vec<(ShellId, Aabb3)> = body
            .shell_ids()
            .map(|s| (s, body.shell_bounding_box(s)))
            .collect();
        for &(s, b) in &boxes {
            let at = Entity::Shell(s);
            let void = body.data.shells[s.index()].void;
            // Only the sign matters; the sum of the faces' integrals will do
            // where it is clear of nothing.
            let quick = (!self.faces.is_empty())
                .then(|| body.summed_shell_volume(s))
                .flatten();
            match quick.map_or_else(|| signed_volume(body, s), Ok) {
                Err(e) => self.add(at, DefectKind::Integration, e.to_string()),
                Ok(v) if (void && v < 0.0) || (!void && v > 0.0) => {}
                Ok(v) => self.add(
                    at,
                    DefectKind::ShellOrientation,
                    format!("signed volume {v:e} contradicts void = {void}"),
                ),
            }
            let enclosed = || {
                boxes.iter().any(|&(o, outer)| {
                    !body.data.shells[o.index()].void
                        && outer.inflate(self.tol.linear).contains(b.min)
                        && outer.inflate(self.tol.linear).contains(b.max)
                })
            };
            if void && !enclosed() {
                self.add(
                    at,
                    DefectKind::ShellOrientation,
                    "void is not inside an outer shell",
                );
            }
        }
    }
}

/// [`shell_volume`], with flat straight-sided faces done in closed form: only
/// the sign matters here, and quadrature would dominate the whole check.
fn signed_volume(body: &Body, shell: ShellId) -> Result<f64, TopoError> {
    let b = body.shell_bounding_box(shell);
    let centre = b.center();
    let size = b.diagonal().length().max(f64::MIN_POSITIVE);
    let noise = 64.0 * f64::EPSILON * (1.0 + centre.length() / size);
    let mut volume = 0.0;
    for &f in body.faces_of_shell(shell) {
        let flux = match flat_flux(body, f, centre) {
            Some(flux) => flux,
            None => {
                let [flux] = integrate_face(
                    body,
                    f,
                    SHELL_ACCURACY.max(noise),
                    [size * size * size],
                    &|d| [(d.p - centre).dot(d.du.cross(d.dv)) / 3.0],
                )?;
                flux
            }
        };
        let reversed = body.face(f).is_some_and(|f| f.reversed);
        volume += if reversed { -flux } else { flux };
    }
    Ok(volume)
}

/// The same flux for a plane bounded by straight pcurves, where the integrand
/// is constant and the area is a polygon's. `None` for any other face.
fn flat_flux(body: &Body, id: FaceId, centre: DVec3) -> Option<f64> {
    let face = body.face(id)?;
    let Surface::Plane(_) = face.surface else {
        return None;
    };
    let origin = face.surface.derivs(0.0, 0.0);
    let height = (origin.p - centre).dot(origin.du.cross(origin.dv));
    // Twice the signed area, about the first point to stay well conditioned.
    let mut twice = 0.0;
    let mut base = None;
    for &l in &face.loops {
        for c in body.coedges_of_loop(l) {
            let c = body.coedge(c)?;
            if !matches!(c.pcurve, Curve2::Line(_)) {
                return None;
            }
            let a = c.pcurve.eval(c.pcurve_range.lo);
            let z = c.pcurve.eval(c.pcurve_range.hi);
            let base = *base.get_or_insert(a);
            twice += (a - base).perp_dot(z - base);
        }
    }
    // Loops of a reversed face run clockwise in parameter space.
    let sense = if face.reversed { -1.0 } else { 1.0 };
    Some(sense * height * twice / 6.0)
}

/// How far (in length) a parameter pair lies outside the non-periodic domain.
fn domain_excess(surface: &Surface, uv: DVec2) -> f64 {
    let (u, v) = surface.domain();
    let over = |x: f64, r: Interval, periodic: bool| {
        if periodic {
            0.0
        } else {
            (r.lo - x).max(x - r.hi).max(0.0)
        }
    };
    let du = over(uv.x, u, surface.is_periodic_u());
    let dv = over(uv.y, v, surface.is_periodic_v());
    if du == 0.0 && dv == 0.0 {
        return 0.0;
    }
    let d = surface.derivs(uv.x, uv.y);
    (du + dv) * d.du.length().max(d.dv.length())
}

impl Body {
    /// Every broken rule of topology and geometry; empty for a valid body.
    /// Self-intersection between faces is not examined.
    pub fn check(&self, tol: &Tol) -> Vec<Defect> {
        let out = self.check_trusting(tol, &[], &[], None);
        if out.is_empty() {
            self.set_checked(tol);
        }
        out
    }

    /// [`check`](Self::check), taking the faces marked in `faces` (unchanged
    /// from a checked body, see [`crate::carry`]) to pass the checks of a face
    /// and its edges on their own. With no marks this is the whole check.
    pub(crate) fn check_trusting(
        &self,
        tol: &Tol,
        faces: &[bool],
        loops: &[bool],
        fans: Option<&[bool]>,
    ) -> Vec<Defect> {
        let mut edges = vec![false; self.data.edges.len()];
        for (f, _) in faces.iter().enumerate().filter(|f| *f.1) {
            for &l in &self.data.faces[f].loops {
                for c in self.coedges_of_loop(l) {
                    if let Some(e) = self.data.coedges[c.index()].edge {
                        edges[e.index()] = true;
                    }
                }
            }
        }
        for (l, _) in loops.iter().enumerate().filter(|l| *l.1) {
            for c in self.coedges_of_loop(LoopId::from_index(l)) {
                if let Some(e) = self.data.coedges[c.index()].edge {
                    edges[e.index()] = true;
                }
            }
        }
        let mut c = Checker {
            body: self,
            tol,
            out: Vec::new(),
            faces,
            edges,
            loops,
        };
        if self.data.faces.is_empty() {
            c.add(Entity::Body, DefectKind::Empty, "body has no faces");
        }
        let t = crate::timing::scope("check a edges");
        c.edges();
        c.mates();
        c.names();
        drop(t);
        let t = crate::timing::scope("check b faces");
        for f in self.face_ids() {
            if c.faces.get(f.index()) != Some(&true) {
                c.face(f);
            }
        }
        drop(t);
        let t = crate::timing::scope("check c shells");
        c.shells();
        drop(t);
        if self.kind() == BodyKind::Solid {
            let t = crate::timing::scope("check d vertices");
            c.vertices(fans);
            drop(t);
            // Volumes mean nothing unless the boundary itself is sound.
            if c.out.is_empty() {
                let _t = crate::timing::scope("check e orientation");
                c.orientation();
            }
            if !self.data.faces.is_empty() && self.data.shells.iter().all(|s| s.void) {
                c.add(
                    Entity::Body,
                    DefectKind::ShellOrientation,
                    "solid has no outer shell (inside out)",
                );
            }
        }
        c.out
    }
}
