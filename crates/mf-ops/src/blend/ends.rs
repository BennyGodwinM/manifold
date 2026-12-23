//! Deciding what happens at each end of each blend.

use mf_geom::{ParamCurve, Surface};
use mf_math::DVec3;
use mf_topo::{Body, EdgeId, FaceId, VertexId};

use super::Cx;
use super::meet::{Arc, rail_surface, surface_arc};
use super::plan::{End, Plan, neighbour};
use super::strip::{Strip, smooth, uses};
use super::sweep::Sweep;
use crate::error::OpsError;

pub(super) struct Ends<'a> {
    pub(super) cx: &'a Cx<'a>,
    pub(super) body: &'a Body,
    pub(super) strips: &'a [Strip],
    pub(super) plan: Plan,
}

pub(crate) fn plan(cx: &Cx, body: &Body, strips: &[Strip]) -> Result<Plan, OpsError> {
    let mut e = Ends {
        cx,
        body,
        strips,
        plan: Plan {
            ends: vec![[None; 2]; strips.len()],
            ..Plan::default()
        },
    };
    for s in 0..strips.len() {
        if strips[s].closed(body) {
            e.closed(s)?;
            continue;
        }
        for k in 0..2 {
            if e.plan.ends[s][k].is_none() {
                e.open(s, k)?;
            }
        }
    }
    Ok(e.plan)
}

/// Unit tangent of an edge leaving `vertex`.
pub(crate) fn leaving(body: &Body, edge: EdgeId, vertex: VertexId) -> Option<DVec3> {
    let e = body.edge(edge)?;
    Some(if e.start == vertex {
        e.curve.tangent(e.range.lo)
    } else {
        -e.curve.tangent(e.range.hi)
    })
}

impl Ends<'_> {
    pub(super) fn vertex(&self, s: usize, k: usize) -> Result<(VertexId, DVec3), OpsError> {
        let edge = self.strips[s].edge;
        let e = self.body.edge(edge).ok_or_else(|| self.cx.no_edge(edge))?;
        let v = if k == 0 { e.start } else { e.end };
        let p = self.body.vertex(v).ok_or_else(|| self.cx.no_edge(edge))?;
        Ok((v, p.point))
    }

    pub(super) fn nominal(&self, s: usize, k: usize) -> f64 {
        let t = self.strips[s].t;
        if k == 0 { t.lo } else { t.hi }
    }

    /// The end of strip `s` at `vertex`.
    pub(super) fn which_end(&self, s: usize, vertex: VertexId) -> Result<usize, OpsError> {
        Ok(if self.vertex(s, 0)?.0 == vertex { 0 } else { 1 })
    }

    fn strip_of(&self, edge: EdgeId) -> Option<usize> {
        self.strips.iter().position(|s| s.edge == edge)
    }

    /// The edge beside side `i` of strip `s` at end `k`.
    fn beside(&self, s: usize, k: usize, i: usize) -> Result<EdgeId, OpsError> {
        neighbour(self.body, &self.strips[s], k, i)
            .and_then(|c| self.body.coedge(c))
            .and_then(|c| c.edge)
            .ok_or_else(|| {
                self.cx.unsupported(format!(
                    "edge {} ends at a singular point of a face",
                    self.strips[s].edge
                ))
            })
    }

    pub(super) fn faces(&self, edge: EdgeId) -> Result<[FaceId; 2], OpsError> {
        uses(self.body, edge)
            .map(|u| u.0)
            .ok_or_else(|| self.cx.no_edge(edge))
    }

    pub(super) fn other_face(&self, edge: EdgeId, face: FaceId) -> Result<FaceId, OpsError> {
        let [a, b] = self.faces(edge)?;
        Ok(if a == face { b } else { a })
    }

    pub(super) fn valence(&self, v: VertexId, expected: usize) -> Result<(), OpsError> {
        let n = self.body.edges_at_vertex(v).len();
        if n == expected {
            Ok(())
        } else {
            Err(self.cx.unsupported(format!(
                "{n} edges meet at vertex {v}; only {expected} can be handled there"
            )))
        }
    }

    pub(super) fn surface(&self, face: FaceId) -> Result<Surface, OpsError> {
        self.body
            .face(face)
            .map(|f| f.surface.clone())
            .ok_or_else(|| self.cx.invalid("the body refers to a missing face".into()))
    }

    pub(super) fn fail(&self, s: usize, reason: String) -> OpsError {
        let strip = &self.strips[s];
        self.cx.invalid(format!(
            "edge {} between {} and {}: {reason}",
            strip.edge,
            self.cx.describe(self.body, strip.faces[0]),
            self.cx.describe(self.body, strip.faces[1])
        ))
    }

    pub(super) fn mixed(&self, members: &[usize], v: VertexId) -> Result<(), OpsError> {
        let first = self.strips[members[0]].convex;
        if members.iter().all(|&m| self.strips[m].convex == first) {
            Ok(())
        } else {
            Err(self.cx.unsupported(format!(
                "mixed convexity at vertex {v}: convex and concave edges meet there"
            )))
        }
    }

    pub(super) fn section_arc(&self, s: usize, t: f64) -> Result<Arc, OpsError> {
        let strip = &self.strips[s];
        let (curve, range) = strip
            .sweep
            .section(&strip.section, t)
            .map_err(|e| self.fail(s, e))?;
        Ok(Arc {
            curve,
            range,
            from_a: true,
        })
    }

    /// The middle of the section of strip `s` at end `k`.
    pub(super) fn hint(&self, s: usize, k: usize) -> Result<DVec3, OpsError> {
        let a = self.section_arc(s, self.nominal(s, k))?;
        Ok(a.curve.eval(a.range.mid()))
    }

    fn closed(&mut self, s: usize) -> Result<(), OpsError> {
        let (v, _) = self.vertex(s, 0)?;
        let t = self.nominal(s, 0);
        let strip = &self.strips[s];
        let mut points = [0; 2];
        let mut seams = 0;
        for i in 0..2 {
            let beside = self.beside(s, 0, i)?;
            let nominal = strip.sweep.point(strip.section.ends[i], t);
            let p = if beside == strip.edge {
                nominal
            } else {
                if self.faces(beside)? != [strip.faces[i]; 2] || self.strip_of(beside).is_some() {
                    return Err(self.cx.unsupported(format!(
                        "closed edge {} shares its vertex with edge {beside}",
                        strip.edge
                    )));
                }
                seams += 1;
                let e = self
                    .body
                    .edge(beside)
                    .ok_or_else(|| self.cx.no_edge(beside))?;
                // The seam must cross the trim line where the section does.
                if e.curve.closest_point(nominal, self.cx.tol).distance > self.cx.tol.linear {
                    return Err(self.cx.unsupported(format!(
                        "the seam of {} does not cross the trim line of edge {} squarely, \
                         or the radius is too large for the face",
                        self.cx.describe(self.body, strip.faces[i]),
                        strip.edge
                    )));
                }
                nominal
            };
            points[i] = self.plan.point(self.cx, v, p);
            if beside != strip.edge {
                self.plan
                    .shorten(self.cx, self.body, beside, v, points[i])?;
            }
        }
        // The closed edge counts once in the list of edges at its vertex.
        self.valence(v, 1 + seams)?;
        let arc = self.section_arc(s, t)?;
        let curve = self.plan.curve(arc, points[0], points[1]);
        self.plan.ends[s] = [Some(End {
            curve,
            more: None,
            points,
        }); 2];
        Ok(())
    }

    fn open(&mut self, s: usize, k: usize) -> Result<(), OpsError> {
        let (v, _) = self.vertex(s, k)?;
        let beside = [self.beside(s, k, 0)?, self.beside(s, k, 1)?];
        let chosen = [self.strip_of(beside[0]), self.strip_of(beside[1])];
        match chosen {
            [None, None] => self.trim(s, k, beside),
            [Some(g), Some(h)] if g == h => {
                self.valence(v, 2)?;
                if self.tangent(s, self.strips[g].edge, v)? {
                    self.join(s, k, g, None)
                } else {
                    Err(self
                        .cx
                        .unsupported(format!("two edges cross sharply at vertex {v}")))
                }
            }
            [Some(g), Some(h)] => self.corner(s, k, [g, h]),
            [Some(g), None] => self.pair(s, k, 0, g, beside[1]),
            [None, Some(g)] => self.pair(s, k, 1, g, beside[0]),
        }
    }

    pub(super) fn tangent(&self, s: usize, edge: EdgeId, v: VertexId) -> Result<bool, OpsError> {
        let a = leaving(self.body, self.strips[s].edge, v);
        let b = leaving(self.body, edge, v);
        let (Some(a), Some(b)) = (a, b) else {
            return Err(self.cx.no_edge(edge));
        };
        Ok(a.cross(b).length() <= self.cx.angle && a.dot(b) < 0.0)
    }

    /// An edge that carries on tangentially but was not selected.
    pub(super) fn refuse_continuation(
        &self,
        s: usize,
        edge: EdgeId,
        v: VertexId,
    ) -> Result<(), OpsError> {
        if self.tangent(s, edge, v)? && !smooth(self.body, edge, self.cx.angle) {
            return Err(self.cx.unsupported(format!(
                "edge {} continues tangentially into edge {edge}: select the whole chain \
                 or turn tangency propagation on",
                self.strips[s].edge
            )));
        }
        Ok(())
    }

    /// Neither neighbour is blended: the blend runs into a third face.
    fn trim(&mut self, s: usize, k: usize, beside: [EdgeId; 2]) -> Result<(), OpsError> {
        let (v, at) = self.vertex(s, k)?;
        let faces = self.strips[s].faces;
        if beside[0] == beside[1] {
            return Err(self.cx.unsupported(format!(
                "the edge is split at vertex {v} between the same two faces"
            )));
        }
        let end = self.other_face(beside[0], faces[0])?;
        let second = self.other_face(beside[1], faces[1])?;
        if faces.contains(&end) || faces.contains(&second) {
            return Err(self.cx.unsupported(format!(
                "several faces close edge {} at vertex {v}",
                self.strips[s].edge
            )));
        }
        let divider = if end == second {
            self.valence(v, 3)?;
            None
        } else {
            Some(self.divider(s, v, beside, [end, second])?)
        };
        for &n in &beside {
            self.refuse_continuation(s, n, v)?;
        }
        let surface = self.surface(end)?;
        let t = self.nominal(s, k);
        let mut hits = [DVec3::ZERO; 2];
        let mut points = [0; 2];
        for i in 0..2 {
            hits[i] = rail_surface(self.cx, &self.strips[s], i, &surface, t, at)
                .map_err(|e| self.fail(s, e))?;
            points[i] = self.plan.point(self.cx, v, hits[i]);
            self.plan
                .shorten(self.cx, self.body, beside[i], v, points[i])?;
        }
        let strip = &self.strips[s];
        let ta = strip.sweep.coords(hits[0], t).0;
        let tb = strip.sweep.coords(hits[1], t).0;
        let square = match (&surface, strip.sweep) {
            (Surface::Plane(p), Sweep::Linear(f)) => p.frame().z.cross(f.z).length() <= 1e-9,
            (Surface::Plane(p), Sweep::Revolved(f)) => {
                let n = p.frame().z;
                n.dot(f.z).abs() <= 1e-9
                    && (f.origin - p.frame().origin).dot(n).abs() <= self.cx.tol.linear
            }
            _ => false,
        };
        let arc = if square
            && (hits[0] - strip.sweep.point(strip.section.ends[0], ta)).length()
                <= self.cx.tol.linear
            && (hits[1] - strip.sweep.point(strip.section.ends[1], ta)).length()
                <= self.cx.tol.linear
        {
            self.section_arc(s, 0.5 * (ta + tb))?
        } else {
            let hint = self.hint(s, k)?;
            surface_arc(self.cx, &strip.surface, &surface, hits[0], hits[1], hint)
                .map_err(|e| self.fail(s, e))?
        };
        let end = if let Some(divider) = divider {
            self.run_out(s, v, [end, second], points, arc, divider)?
        } else {
            let curve = self.plan.curve(arc, points[0], points[1]);
            self.plan.trims.push((end, v, curve));
            End {
                curve,
                more: None,
                points,
            }
        };
        self.plan.ends[s][k] = Some(end);
        Ok(())
    }

    /// Side `i` of strip `s` meets blended edge `g`; the other neighbour is not
    /// blended.
    fn pair(
        &mut self,
        s: usize,
        k: usize,
        i: usize,
        g: usize,
        other: EdgeId,
    ) -> Result<(), OpsError> {
        let (v, _) = self.vertex(s, k)?;
        self.valence(v, 3)?;
        let shared = self.strips[s].faces[i];
        let far = self.other_face(self.strips[g].edge, shared)?;
        let mine = self.strips[s].faces[1 - i];
        let mut between = self.faces(other)?;
        between.sort_unstable();
        let mut wanted = [mine, far];
        wanted.sort_unstable();
        if between != wanted {
            return Err(self.cx.unsupported(format!(
                "the faces round vertex {v} do not close up as expected"
            )));
        }
        if self.tangent(s, self.strips[g].edge, v)? {
            self.join(s, k, g, Some((other, 1 - i)))
        } else {
            self.refuse_continuation(s, other, v)?;
            self.mitre(s, k, i, g, other)
        }
    }
}
