//! Assembling the new body from the old one and the plan.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;

use mf_geom::{Curve3, ParamCurve, Surface};
use mf_math::{DVec2, Interval};
use mf_topo::{Body, BodyBuilder, BodyKind, CoedgeSpec, EdgeId, FaceId, TopoError, VertexId};

use super::Cx;
use super::pcurve::{Pcurve, pcurve, reversed, shifted};
use super::plan::Plan;
use super::strip::Strip;
use super::sweep::Sweep;
use crate::error::OpsError;
use crate::primitives::{degenerate, use_edge};

/// An edge of the new body with its geometry.
#[derive(Clone)]
pub(super) struct New {
    pub(super) id: EdgeId,
    pub(super) curve: Curve3,
    pub(super) range: Interval,
    /// Start and end vertex.
    pub(super) ends: [VertexId; 2],
}

/// A coedge of a loop being assembled.
struct Use {
    spec: CoedgeSpec,
    end: VertexId,
    /// The old vertex it ended at.
    old_end: Option<VertexId>,
}

pub(super) struct Build<'a> {
    pub(super) cx: &'a Cx<'a>,
    body: &'a Body,
    pub(super) strips: &'a [Strip],
    pub(super) plan: &'a Plan,
    pub(super) b: BodyBuilder,
    vertices: BTreeMap<VertexId, VertexId>,
    points: Vec<VertexId>,
    kept: BTreeMap<EdgeId, New>,
    pub(super) rails: Vec<[New; 2]>,
    pub(super) curves: Vec<New>,
}

impl Build<'_> {
    fn add(&mut self, curve: Curve3, range: Interval, ends: [VertexId; 2]) -> New {
        let id = self.b.edge(curve.clone(), range, ends[0], ends[1]);
        New {
            id,
            curve,
            range,
            ends,
        }
    }

    fn vertex(&self, v: VertexId) -> Result<VertexId, OpsError> {
        self.vertices.get(&v).copied().ok_or_else(|| {
            self.cx
                .unsupported(format!("vertex {v} is used by something the blend removes"))
        })
    }

    fn too_large(&self, what: String) -> OpsError {
        self.cx.invalid(format!(
            "the radius or setback is too large for the adjacent faces: {what}"
        ))
    }

    fn fit(&self, surface: &Surface, curve: &Curve3, range: Interval) -> Result<Pcurve, OpsError> {
        pcurve(surface, curve, range, self.cx.tol).ok_or_else(|| {
            self.cx.unsupported(
                "a trim curve cannot be followed in a face's parameter space to the tolerance"
                    .into(),
            )
        })
    }

    fn old_edges(&mut self) -> Result<(), OpsError> {
        let chosen: BTreeSet<EdgeId> = self.strips.iter().map(|s| s.edge).collect();
        for id in self.body.edge_ids() {
            if chosen.contains(&id) {
                continue;
            }
            let e = self
                .body
                .edge(id)
                .ok_or_else(|| self.cx.no_edge(id))?
                .clone();
            let mut ends = [e.start, e.end];
            let mut range = [e.range.lo, e.range.hi];
            let mut new = [VertexId(0); 2];
            for k in 0..2 {
                if let Some(&p) = self.plan.moved.get(&(id, k)) {
                    let at = self.plan.points[p].1;
                    let mut t = e.curve.closest_point(at, self.cx.tol).t;
                    if let Some(period) = e.curve.period() {
                        t += ((range[k] - t) / period).round() * period;
                    }
                    range[k] = t;
                    new[k] = self.points[p];
                    ends[k] = VertexId(u32::MAX);
                } else {
                    new[k] = self.vertex(ends[k])?;
                }
            }
            // Not `Interval::new`, which would reorder crossed ends.
            let range = Interval {
                lo: range[0],
                hi: range[1],
            };
            let length = e
                .curve
                .length(range, self.cx.tol)
                .ok()
                .filter(|_| range.hi > range.lo);
            if length.is_none_or(|l| l <= 2.0 * self.cx.tol.linear) {
                return Err(self.too_large(format!("edge {id} is used up")));
            }
            let made = self.add(e.curve.clone(), range, new);
            self.kept.insert(id, made);
        }
        Ok(())
    }

    fn rails(&mut self) -> Result<(), OpsError> {
        for (s, strip) in self.strips.iter().enumerate() {
            let closed = strip.closed(self.body);
            let ends = self.plan.ends[s];
            let [Some(e0), Some(e1)] = ends else {
                return Err(self
                    .cx
                    .invalid(format!("edge {}: an end was not resolved", strip.edge)));
            };
            let mut made = Vec::with_capacity(2);
            for i in 0..2 {
                let (p, q) = (e0.points[i], e1.points[i]);
                let range = if closed {
                    Interval::new(strip.t.lo, strip.t.lo + TAU)
                } else {
                    let a = strip.sweep.coords(self.plan.points[p].1, strip.t.lo).0;
                    let z = strip.sweep.coords(self.plan.points[q].1, strip.t.hi).0;
                    Interval { lo: a, hi: z }
                };
                let scale = match strip.sweep {
                    Sweep::Linear(_) => 1.0,
                    Sweep::Revolved(_) => strip.section.ends[i].x,
                };
                if (range.hi - range.lo) * scale <= 2.0 * self.cx.tol.linear {
                    return Err(self.too_large(format!(
                        "a trim line of edge {} has no length left",
                        strip.edge
                    )));
                }
                let ends = [self.points[p], self.points[q]];
                made.push(self.add(strip.rails[i].clone(), range, ends));
            }
            if let [a, b] = &made[..] {
                self.rails.push([a.clone(), b.clone()]);
            }
        }
        for c in &self.plan.curves {
            let ends = [self.points[c.from], self.points[c.to]];
            let made = self.add(c.curve.clone(), c.range, ends);
            self.curves.push(made);
        }
        Ok(())
    }

    /// The coedge of a new edge run forwards or backwards on `surface`.
    pub(super) fn coedge(
        &self,
        surface: &Surface,
        e: &New,
        back: bool,
        near: Option<(f64, DVec2)>,
    ) -> Result<(CoedgeSpec, Pcurve), OpsError> {
        let mut pc = self.fit(surface, &e.curve, e.range)?;
        if back {
            pc = reversed(&pc);
        }
        if let Some((f, to)) = near {
            pc = shifted(surface, pc, f, to, self.cx.tol)
                .ok_or_else(|| self.cx.invalid("cannot move a pcurve by a period".into()))?;
        }
        Ok((use_edge(e.id, back, pc.clone()), pc))
    }

    fn old_faces(&mut self) -> Result<(), OpsError> {
        for fid in self.body.face_ids() {
            let face = self
                .body
                .face(fid)
                .ok_or_else(|| self.cx.invalid("missing face".into()))?
                .clone();
            let new = self.b.face(face.surface.clone(), face.reversed, face.name);
            for &l in &face.loops {
                let mut chain = Vec::new();
                for c in self.body.coedges_of_loop(l) {
                    chain.push(self.old_use(&face.surface, c)?);
                }
                self.close_trims(fid, &face.surface, &mut chain)?;
                self.b
                    .add_loop(new, chain.into_iter().map(|u| u.spec).collect());
            }
        }
        Ok(())
    }

    fn old_use(&self, surface: &Surface, id: mf_topo::CoedgeId) -> Result<Use, OpsError> {
        let c = self
            .body
            .coedge(id)
            .ok_or_else(|| self.cx.invalid("missing coedge".into()))?;
        let old_end = self.body.coedge_vertices(id).map(|v| v.1);
        let Some(edge) = c.edge else {
            let v = self.vertex(c.vertex.unwrap_or(VertexId(u32::MAX)))?;
            return Ok(Use {
                spec: degenerate(v, (c.pcurve.clone(), c.pcurve_range)),
                end: v,
                old_end,
            });
        };
        if let Some(s) = self.strips.iter().position(|s| s.edge == edge) {
            let i = usize::from(self.strips[s].coedges[0] != id);
            let rail = &self.rails[s][i];
            let near = c.pcurve.eval(c.pcurve_range.mid());
            let (spec, _) = self.coedge(surface, rail, c.reversed, Some((0.5, near)))?;
            return Ok(Use {
                spec,
                end: rail.ends[usize::from(!c.reversed)],
                old_end,
            });
        }
        let e = self.kept.get(&edge).ok_or_else(|| self.cx.no_edge(edge))?;
        let old = self.body.edge(edge).ok_or_else(|| self.cx.no_edge(edge))?;
        // Parameters correspond by fraction, so a shortened edge needs only the
        // matching part of its pcurve.
        let at = |t: f64| (t - old.range.lo) / old.range.length();
        let (mut f0, mut f1) = (at(e.range.lo), at(e.range.hi));
        if c.reversed {
            (f0, f1) = (1.0 - f1, 1.0 - f0);
        }
        let pc = if e.range == old.range {
            (c.pcurve.clone(), c.pcurve_range)
        } else if f0 >= -1e-9 && f1 <= 1.0 + 1e-9 {
            let r = c.pcurve_range;
            (c.pcurve.clone(), Interval::new(r.lerp(f0), r.lerp(f1)))
        } else {
            let near = c.pcurve.eval(c.pcurve_range.mid());
            let (spec, _) = self.coedge(surface, e, c.reversed, Some((0.5, near)))?;
            return Ok(Use {
                spec,
                end: e.ends[usize::from(!c.reversed)],
                old_end,
            });
        };
        Ok(Use {
            spec: use_edge(e.id, c.reversed, pc),
            end: e.ends[usize::from(!c.reversed)],
            old_end,
        })
    }

    /// Puts the end curves across the corners this loop had.
    fn close_trims(
        &self,
        face: FaceId,
        surface: &Surface,
        chain: &mut Vec<Use>,
    ) -> Result<(), OpsError> {
        for &(f, v, curve) in &self.plan.trims {
            if f != face {
                continue;
            }
            let Some(at) = chain.iter().position(|u| u.old_end == Some(v)) else {
                continue;
            };
            let e = &self.curves[curve];
            let back = chain[at].end != e.ends[0];
            let (from, to) = (usize::from(back), usize::from(!back));
            if chain[at].end != e.ends[from] {
                return Err(self
                    .cx
                    .unsupported(format!("the face at vertex {v} does not close up")));
            }
            let (spec, _) = self.coedge(surface, e, back, None)?;
            let added = Use {
                spec,
                end: e.ends[to],
                old_end: None,
            };
            chain.insert(at + 1, added);
        }
        Ok(())
    }
}

pub(crate) fn build(
    cx: &Cx,
    body: &Body,
    strips: &[Strip],
    plan: &Plan,
    blend_names: &[mf_topo::FaceName],
    corner_names: &[mf_topo::FaceName],
) -> Result<Body, OpsError> {
    let mut x = Build {
        cx,
        body,
        strips,
        plan,
        b: BodyBuilder::new(BodyKind::Solid),
        vertices: BTreeMap::new(),
        points: Vec::new(),
        kept: BTreeMap::new(),
        rails: Vec::new(),
        curves: Vec::new(),
    };
    let removed: BTreeSet<VertexId> = strips
        .iter()
        .filter_map(|s| body.edge(s.edge))
        .flat_map(|e| [e.start, e.end])
        .collect();
    for v in body.vertex_ids() {
        if !removed.contains(&v)
            && let Some(p) = body.vertex(v)
        {
            let new = x.b.vertex(p.point);
            x.vertices.insert(v, new);
        }
    }
    x.points = plan.points.iter().map(|&(_, p)| x.b.vertex(p)).collect();
    x.old_edges()?;
    x.rails()?;
    x.old_faces()?;
    x.blend_faces(blend_names)?;
    x.corner_faces(corner_names)?;
    x.b.build(cx.tol).map_err(|source| match source {
        TopoError::Invalid(defects) => invalid_result(cx, &defects),
        source => OpsError::Topology {
            operation: cx.op,
            source,
        },
    })
}

fn invalid_result(cx: &Cx, defects: &[mf_topo::Defect]) -> OpsError {
    cx.invalid(format!(
        "the radius or setback is too large for the adjacent faces, or a trim line runs into \
         another feature: the result would be invalid ({})",
        defects.first().map(ToString::to_string).unwrap_or_default()
    ))
}
