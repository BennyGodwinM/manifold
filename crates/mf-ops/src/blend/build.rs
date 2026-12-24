//! Assembling the new body from the old one and the plan.
//!
//! Chamfers may use a face up exactly. The trim lines then left without length
//! and the edges between them vanish, two trim lines on top of each other
//! become one edge, and the face bounded by nothing else is left out.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;

use mf_geom::{Curve3, ParamCurve, Surface};
use mf_math::{DVec2, DVec3, Interval};
use mf_topo::{
    Body, BodyBuilder, BodyKind, Carried, CoedgeSpec, EdgeId, FaceId, FaceName, Splice, TopoError,
    VertexId,
};

use super::Cx;
use super::pcurve::{Pcurve, pcurve, reversed, shifted};
use super::plan::Plan;
use super::strip::Strip;
use super::sweep::Sweep;
use crate::error::OpsError;
use crate::primitives::use_edge;

/// An edge of the new body with its geometry.
#[derive(Clone)]
pub(super) struct New {
    pub(super) id: EdgeId,
    pub(super) curve: Curve3,
    pub(super) range: Interval,
    /// Start and end vertex.
    pub(super) ends: [VertexId; 2],
}

/// Where the new body is put together: from nothing, or from the old one by
/// replacing what the blend touches. Both number what they are given alike.
pub(super) enum Sink<'a> {
    Whole(BodyBuilder),
    Local(Box<Splice<'a>>),
}

impl Sink<'_> {
    fn vertex(&mut self, point: DVec3) -> VertexId {
        match self {
            Sink::Whole(b) => b.vertex(point),
            Sink::Local(s) => s.vertex(point),
        }
    }

    fn edge(&mut self, curve: Curve3, range: Interval, ends: [VertexId; 2]) -> EdgeId {
        match self {
            Sink::Whole(b) => b.edge(curve, range, ends[0], ends[1]),
            Sink::Local(s) => s.edge(curve, range, ends[0], ends[1]),
        }
    }

    pub(super) fn face(
        &mut self,
        surface: Surface,
        reversed: bool,
        name: Option<FaceName>,
    ) -> FaceId {
        match self {
            Sink::Whole(b) => b.face(surface, reversed, name),
            Sink::Local(s) => s.face(surface, reversed, name),
        }
    }

    pub(super) fn add_loop(&mut self, face: FaceId, coedges: Vec<CoedgeSpec>) {
        match self {
            Sink::Whole(b) => {
                b.add_loop(face, coedges);
            }
            Sink::Local(s) => {
                s.add_loop(face, coedges);
            }
        }
    }
}

pub(super) struct Build<'a> {
    pub(super) cx: &'a Cx<'a>,
    pub(super) body: &'a Body,
    pub(super) strips: &'a [Strip],
    pub(super) plan: &'a Plan,
    pub(super) b: Sink<'a>,
    /// Old vertices that the blend removes.
    pub(super) removed: BTreeSet<VertexId>,
    /// Old vertices here, when built from nothing.
    pub(super) vertices: BTreeMap<VertexId, VertexId>,
    pub(super) points: Vec<VertexId>,
    pub(super) kept: BTreeMap<EdgeId, New>,
    /// The trim lines of each strip: none where they have no length, and
    /// whether the edge runs against the strip.
    pub(super) rails: Vec<[Option<(New, bool)>; 2]>,
    /// Old edges that have vanished, with the vertex left of each.
    pub(super) gone: BTreeMap<EdgeId, VertexId>,
    /// Whether faces may be used up: chamfers, not fillets.
    pub(super) collapse: bool,
    pub(super) curves: Vec<New>,
    /// Faces of the old body and where they went, changed or not.
    pub(super) carried: Vec<Carried>,
}

impl Build<'_> {
    fn add(&mut self, curve: Curve3, range: Interval, ends: [VertexId; 2]) -> New {
        let id = self.b.edge(curve.clone(), range, ends);
        New {
            id,
            curve,
            range,
            ends,
        }
    }

    pub(super) fn vertex(&mut self, v: VertexId) -> Result<VertexId, OpsError> {
        let found = match &mut self.b {
            Sink::Whole(_) => self.vertices.get(&v).copied(),
            Sink::Local(s) => (!self.removed.contains(&v) && self.body.vertex(v).is_some())
                .then(|| s.keep_vertex(v)),
        };
        found.ok_or_else(|| {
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
            let moves = (0..2).any(|k| self.plan.moved.contains_key(&(id, k)));
            if let Sink::Local(s) = &mut self.b
                && !moves
            {
                s.keep_edge(id);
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
            let at = |v: VertexId| self.points.iter().position(|&p| p == v);
            if self.collapse
                && new[0] == new[1]
                && at(new[0]).is_some()
                && (range.hi - range.lo).abs() <= 2.0 * self.cx.tol.linear
            {
                self.gone.insert(id, new[0]);
                continue;
            }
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
                let ends = [self.points[p], self.points[q]];
                if (range.hi - range.lo) * scale <= 2.0 * self.cx.tol.linear {
                    if self.collapse && ends[0] == ends[1] {
                        made.push(None);
                        continue;
                    }
                    return Err(self.too_large(format!(
                        "a trim line of edge {} has no length left",
                        strip.edge
                    )));
                }
                made.push(Some(match self.shared_rail(&strip.rails[i], ends) {
                    Some(other) => other,
                    None => (self.add(strip.rails[i].clone(), range, ends), false),
                }));
            }
            if let Ok(pair) = <[_; 2]>::try_from(made) {
                self.rails.push(pair);
            }
        }
        for c in &self.plan.curves {
            let ends = [self.points[c.from], self.points[c.to]];
            let made = self.add(c.curve.clone(), c.range, ends);
            self.curves.push(made);
        }
        Ok(())
    }

    /// The straight trim line already made between these two vertices, when
    /// faces may be used up.
    fn shared_rail(&self, line: &Curve3, ends: [VertexId; 2]) -> Option<(New, bool)> {
        let straight = |c: &Curve3| matches!(c, Curve3::Line(_));
        if !self.collapse || !straight(line) {
            return None;
        }
        let made = self.rails.iter().flatten().flatten();
        made.filter(|(e, _)| straight(&e.curve)).find_map(|(e, _)| {
            if e.ends == ends {
                Some((e.clone(), false))
            } else {
                (e.ends == [ends[1], ends[0]]).then(|| (e.clone(), true))
            }
        })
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
}

pub(crate) fn build(
    cx: &Cx,
    body: &Body,
    strips: &[Strip],
    plan: &Plan,
    [blend_names, corner_names]: [&[mf_topo::FaceName]; 2],
    collapse: bool,
    full_check: bool,
) -> Result<Body, OpsError> {
    // A checked body whose parts keep their distance is replaced only where
    // the blend touches it.
    let local = !full_check && body.is_checked(cx.tol) && body.is_separated(cx.tol);
    crate::route::note((!local).then_some("the body cannot be spliced"));
    let mut x = Build {
        cx,
        body,
        strips,
        plan,
        b: if local {
            Sink::Local(Box::new(Splice::new(body)))
        } else {
            Sink::Whole(BodyBuilder::new(BodyKind::Solid))
        },
        removed: strips
            .iter()
            .filter_map(|s| body.edge(s.edge))
            .flat_map(|e| [e.start, e.end])
            .collect(),
        vertices: BTreeMap::new(),
        points: Vec::new(),
        kept: BTreeMap::new(),
        rails: Vec::new(),
        gone: BTreeMap::new(),
        collapse,
        curves: Vec::new(),
        carried: Vec::new(),
    };
    for v in body.vertex_ids() {
        if x.removed.contains(&v) {
            continue;
        }
        match &mut x.b {
            Sink::Local(s) => {
                s.keep_vertex(v);
            }
            Sink::Whole(b) => {
                if let Some(p) = body.vertex(v) {
                    let new = b.vertex(p.point);
                    x.vertices.insert(v, new);
                }
            }
        }
    }
    // Trim lines from two old corners may end at one point of a used-up face.
    let mut points: Vec<VertexId> = Vec::with_capacity(plan.points.len());
    for (n, &(_, p)) in plan.points.iter().enumerate() {
        let near = 4.0 * cx.tol.linear;
        let same = plan.points[..n]
            .iter()
            .position(|q| q.1.distance(p) <= near);
        points.push(match same.filter(|_| collapse) {
            Some(i) => points[i],
            None => x.b.vertex(p),
        });
    }
    x.points = points;
    x.old_edges()?;
    x.rails()?;
    x.old_faces()?;
    x.blend_faces(blend_names)?;
    x.corner_faces(corner_names)?;
    let built = match x.b {
        Sink::Whole(b) if full_check => b.build(cx.tol),
        Sink::Whole(b) => b.build_carrying(cx.tol, &[body], &x.carried),
        Sink::Local(s) => s.build(cx.tol, &[body], &x.carried),
    };
    built.map_err(|source| match source {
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
