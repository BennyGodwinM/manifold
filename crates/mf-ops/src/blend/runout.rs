//! A blend that runs out through faces lying on one plane: the two end faces
//! differ, but one edge divides them and they close the blend as one would.

use mf_geom::{Curve3, ParamCurve, ParamSurface, Surface};
use mf_math::{DVec3, Interval};
use mf_topo::{EdgeId, FaceId, VertexId};

use super::ends::{Ends, leaving};
use super::meet::{Arc, curves};
use super::plan::End;
use crate::error::OpsError;

use crate::reason::Reason;

/// How the dividing edge lies to the corner the blend replaces.
pub(super) enum Divider {
    /// It carries straight on from the neighbouring edge on side `side`, away
    /// from the corner, and takes over the end of that edge.
    Behind { edge: EdgeId, side: usize },
    /// It runs into the part the blend cuts off and stops on the end curve.
    Across { edge: EdgeId },
}

impl Ends<'_> {
    /// The edge dividing the end faces of strip `s` at `v`, if both lie on one
    /// plane and nothing else meets there.
    pub(super) fn divider(
        &self,
        s: usize,
        v: VertexId,
        beside: [EdgeId; 2],
        ends: [FaceId; 2],
    ) -> Result<Divider, OpsError> {
        let strip = &self.strips[s];
        let refused = || {
            self.cx.unsupported(Reason::SeveralFacesClose {
                edge: strip.edge,
                vertex: v,
            })
        };
        let rest: Vec<EdgeId> = self
            .body
            .edges_at_vertex(v)
            .into_iter()
            .filter(|&e| e != strip.edge && !beside.contains(&e))
            .collect();
        let [edge] = rest[..] else {
            return Err(refused());
        };
        let mut between = self.faces(edge)?;
        between.sort_unstable();
        let mut wanted = ends;
        wanted.sort_unstable();
        if between != wanted || !self.one_plane(ends)? {
            return Err(refused());
        }
        let away = |e: EdgeId| leaving(self.body, e, v).ok_or_else(|| self.cx.no_edge(e));
        let d = away(edge)?;
        let [a, b] = [away(beside[0])?, away(beside[1])?];
        for (side, n) in [a, b].into_iter().enumerate() {
            if d.cross(n).length() <= self.cx.angle && d.dot(n) < 0.0 {
                return Ok(Divider::Behind { edge, side });
            }
        }
        let normal = a.cross(b);
        if a.cross(d).dot(normal) > 0.0 && d.cross(b).dot(normal) > 0.0 {
            return Ok(Divider::Across { edge });
        }
        Err(refused())
    }

    /// Whether two faces lie on one plane, facing the same way.
    fn one_plane(&self, faces: [FaceId; 2]) -> Result<bool, OpsError> {
        let plane = |id: FaceId| -> Option<(DVec3, DVec3)> {
            let face = self.body.face(id)?;
            let Surface::Plane(p) = &face.surface else {
                return None;
            };
            let n = p.frame().z;
            Some((p.eval(0.0, 0.0), if face.reversed { -n } else { n }))
        };
        Ok(match (plane(faces[0]), plane(faces[1])) {
            (Some((p, n)), Some((q, m))) => {
                n.cross(m).length() <= self.cx.angle
                    && n.dot(m) > 0.0
                    && (q - p).dot(n).abs() <= self.cx.tol.linear
            }
            _ => false,
        })
    }

    /// Closes end `k` of strip `s` across the two faces `ends` with `arc`,
    /// which joins the trim points.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn run_out(
        &mut self,
        s: usize,
        v: VertexId,
        ends: [FaceId; 2],
        points: [usize; 2],
        arc: Arc,
        divider: Divider,
    ) -> Result<End, OpsError> {
        match divider {
            Divider::Behind { edge, side } => {
                self.plan
                    .shorten(self.cx, self.body, edge, v, points[side])?;
                let curve = self.plan.curve(arc, points[0], points[1]);
                self.plan.trims.push((ends[1 - side], v, curve));
                Ok(End {
                    curve,
                    more: None,
                    points,
                })
            }
            Divider::Across { edge } => {
                let e = self
                    .body
                    .edge(edge)
                    .ok_or_else(|| self.cx.no_edge(edge))?
                    .clone();
                let (_, at) = self.vertex_point(s, v)?;
                let hit = curves(self.cx, (&arc.curve, arc.range), (&e.curve, e.range), at)
                    .map_err(|m| self.fail(s, m))?;
                let cut = self.plan.point(self.cx, v, hit);
                self.plan.shorten(self.cx, self.body, edge, v, cut)?;
                let [first, second] = split(&arc, hit, self.cx.tol)
                    .ok_or_else(|| self.fail(s, Reason::EndCurveNotSplit))?;
                // `first` is the piece at the start of the arc's range.
                let (a, b) = (points[0], points[1]);
                let (curve, more) = if arc.from_a {
                    (
                        self.plan.curve(first, a, cut),
                        self.plan.curve(second, cut, b),
                    )
                } else {
                    let more = self.plan.curve(first, cut, b);
                    (self.plan.curve(second, a, cut), more)
                };
                self.plan.trims.push((ends[0], v, curve));
                self.plan.trims.push((ends[1], v, more));
                Ok(End {
                    curve,
                    more: Some(more),
                    points,
                })
            }
        }
    }

    fn vertex_point(&self, s: usize, v: VertexId) -> Result<(VertexId, DVec3), OpsError> {
        self.vertex(s, self.which_end(s, v)?)
    }
}

/// The two parts of an arc either side of the point `at`. Each keeps the flag
/// saying which way it runs.
fn split(arc: &Arc, at: DVec3, tol: &mf_math::Tol) -> Option<[Arc; 2]> {
    let mut t = arc.curve.param_of(at, tol)?;
    if let Some(period) = arc.curve.period() {
        t += ((arc.range.mid() - t) / period).round() * period;
    }
    if !(t > arc.range.lo && t < arc.range.hi) {
        return None;
    }
    let part = |lo: f64, hi: f64| Arc {
        curve: Curve3::clone(&arc.curve),
        range: Interval::new(lo, hi),
        from_a: arc.from_a,
    };
    Some([part(arc.range.lo, t), part(t, arc.range.hi)])
}
