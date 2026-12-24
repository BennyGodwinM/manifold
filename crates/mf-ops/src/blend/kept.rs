//! The faces of the old body in the new one: their loops along the shortened
//! edges, the trim lines and the end curves.

use mf_geom::{ParamCurve, Surface};
use mf_math::Interval;
use mf_topo::{Carried, CoedgeSpec, EdgeId, FaceId, VertexId};

use super::build::{Build, New, Sink};
use crate::error::OpsError;
use crate::primitives::{degenerate, use_edge};

use crate::limits::ROUNDING;

use crate::reason::Reason;

/// A coedge of a loop being assembled.
struct Use {
    /// `None` for an edge that has vanished.
    spec: Option<CoedgeSpec>,
    edge: Option<EdgeId>,
    end: VertexId,
    /// The old vertex it ended at.
    old_end: Option<VertexId>,
}

impl Build<'_> {
    /// The faces the blend changes: those with an edge that goes or is
    /// shortened, a vertex that goes, or a curve put across a corner.
    fn touched(&self) -> Vec<bool> {
        let d = self.body.data();
        let mut edges = vec![false; d.edges.len()];
        let chosen = self.strips.iter().map(|s| s.edge);
        let moved = self.plan.moved.keys().map(|k| k.0);
        for e in chosen.chain(moved) {
            edges[e.index()] = true;
        }
        let mut faces = vec![false; d.faces.len()];
        for c in &d.coedges {
            if c.edge.is_some_and(|e| edges[e.index()])
                || c.vertex.is_some_and(|v| self.removed.contains(&v))
                // There and back along one edge: a face that counts as used up.
                || (c.next == c.prev && d.coedges[c.next.index()].edge == c.edge)
            {
                faces[d.loops[c.loop_.index()].face.index()] = true;
            }
        }
        for &(f, _, _) in &self.plan.trims {
            faces[f.index()] = true;
        }
        faces
    }

    pub(super) fn old_faces(&mut self) -> Result<(), OpsError> {
        let touched = match self.b {
            Sink::Whole(_) => Vec::new(),
            Sink::Local(_) => self.touched(),
        };
        for fid in self.body.face_ids() {
            if let Sink::Local(s) = &mut self.b
                && !touched[fid.index()]
            {
                // Its edges are kept as they are and taken already.
                s.keep_face(fid, &|_, _| None);
                continue;
            }
            let face = self
                .body
                .face(fid)
                .ok_or_else(|| self.cx.invalid(Reason::MissingFace))?
                .clone();
            let mut loops = Vec::with_capacity(face.loops.len());
            for &l in &face.loops {
                let mut chain = Vec::new();
                for c in self.body.coedges_of_loop(l) {
                    chain.push(self.old_use(&face.surface, c)?);
                }
                self.close_trims(fid, &face.surface, &mut chain)?;
                chain.retain(|u| u.spec.is_some());
                loops.push(chain);
            }
            // A face used up is left with no edges, or with one edge run there
            // and back.
            let used_up = self.collapse
                && matches!(&loops[..], [l] if l.is_empty()
                    || matches!(&l[..], [a, b] if a.edge == b.edge));
            if used_up {
                continue;
            }
            let new = self.b.face(face.surface.clone(), face.reversed, face.name);
            self.carried.push(Carried {
                face: new,
                source: 0,
                from: fid,
            });
            for chain in loops {
                self.b
                    .add_loop(new, chain.into_iter().filter_map(|u| u.spec).collect());
            }
        }
        Ok(())
    }

    fn old_use(&mut self, surface: &Surface, id: mf_topo::CoedgeId) -> Result<Use, OpsError> {
        let c = self
            .body
            .coedge(id)
            .ok_or_else(|| self.cx.invalid(Reason::MissingCoedge))?;
        let old_end = self.body.coedge_vertices(id).map(|v| v.1);
        let Some(edge) = c.edge else {
            let v = self.vertex(c.vertex.unwrap_or(VertexId(u32::MAX)))?;
            return Ok(Use {
                spec: Some(degenerate(v, (c.pcurve.clone(), c.pcurve_range))),
                edge: None,
                end: v,
                old_end,
            });
        };
        if let Some(s) = self.strips.iter().position(|s| s.edge == edge) {
            let i = usize::from(self.strips[s].coedges[0] != id);
            let Some((rail, flipped)) = &self.rails[s][i] else {
                return Ok(Use {
                    spec: None,
                    edge: None,
                    end: self.points[self.plan.ends[s][0].map_or(0, |e| e.points[i])],
                    old_end,
                });
            };
            let back = c.reversed != *flipped;
            let near = c.pcurve.eval(c.pcurve_range.mid());
            let (spec, _) = self.coedge(surface, rail, back, Some((0.5, near)))?;
            return Ok(Use {
                spec: Some(spec),
                edge: Some(rail.id),
                end: rail.ends[usize::from(!back)],
                old_end,
            });
        }
        if let Some(&v) = self.gone.get(&edge) {
            return Ok(Use {
                spec: None,
                edge: None,
                end: v,
                old_end,
            });
        }
        let old = self.body.edge(edge).ok_or_else(|| self.cx.no_edge(edge))?;
        let e = match self.kept.get(&edge) {
            Some(e) => e.clone(),
            // In a splice, an edge that does not move is taken as it is.
            None => {
                let Sink::Local(s) = &mut self.b else {
                    return Err(self.cx.no_edge(edge));
                };
                let ends = [s.keep_vertex(old.start), s.keep_vertex(old.end)];
                New {
                    id: s.keep_edge(edge),
                    curve: old.curve.clone(),
                    range: old.range,
                    ends,
                }
            }
        };
        let e = &e;
        // Parameters correspond by fraction, so a shortened edge needs only the
        // matching part of its pcurve.
        let at = |t: f64| (t - old.range.lo) / old.range.length();
        let (mut f0, mut f1) = (at(e.range.lo), at(e.range.hi));
        if c.reversed {
            (f0, f1) = (1.0 - f1, 1.0 - f0);
        }
        let pc = if e.range == old.range {
            (c.pcurve.clone(), c.pcurve_range)
        } else if f0 >= -ROUNDING && f1 <= 1.0 + ROUNDING {
            let r = c.pcurve_range;
            (c.pcurve.clone(), Interval::new(r.lerp(f0), r.lerp(f1)))
        } else {
            let near = c.pcurve.eval(c.pcurve_range.mid());
            let (spec, _) = self.coedge(surface, e, c.reversed, Some((0.5, near)))?;
            return Ok(Use {
                spec: Some(spec),
                edge: Some(e.id),
                end: e.ends[usize::from(!c.reversed)],
                old_end,
            });
        };
        Ok(Use {
            spec: Some(use_edge(e.id, c.reversed, pc)),
            edge: Some(e.id),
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
                return Err(self.cx.unsupported(Reason::FaceAtVertexOpen { vertex: v }));
            }
            let (spec, _) = self.coedge(surface, e, back, None)?;
            let added = Use {
                spec: Some(spec),
                edge: Some(e.id),
                end: e.ends[to],
                old_end: None,
            };
            chain.insert(at + 1, added);
        }
        Ok(())
    }
}
