//! Ends where blends meet each other: a shared section, a mitre or a corner
//! patch.

use mf_geom::Surface;
use mf_math::DVec3;
use mf_topo::{EdgeId, FaceId};

use super::ends::Ends;
use super::meet::{mitre, rail_rail, rail_surface};
use super::plan::{Corner, End};
use crate::error::OpsError;

impl Ends<'_> {
    /// Two blends of a tangent chain sharing their section; `through` is the
    /// third edge at the vertex, if any, with the side of `s` it borders.
    pub(super) fn join(
        &mut self,
        s: usize,
        k: usize,
        g: usize,
        through: Option<(EdgeId, usize)>,
    ) -> Result<(), OpsError> {
        let (v, _) = self.vertex(s, k)?;
        let kg = self.which_end(g, v)?;
        self.mixed(&[s, g], v)?;
        let t = self.nominal(s, k);
        let (strip, next) = (&self.strips[s], &self.strips[g]);
        let tg = self.nominal(g, kg);
        let mine = [0, 1].map(|i| strip.sweep.point(strip.section.ends[i], t));
        let theirs = [0, 1].map(|i| next.sweep.point(next.section.ends[i], tg));
        // Which of my sides each of the other's sides continues.
        let near = |a: DVec3, b: DVec3| a.distance(b) <= 4.0 * self.cx.tol.linear;
        let map = if near(mine[0], theirs[0]) && near(mine[1], theirs[1]) {
            [0, 1]
        } else if near(mine[0], theirs[1]) && near(mine[1], theirs[0]) {
            [1, 0]
        } else {
            return Err(self.cx.unsupported(format!(
                "the blends of edges {} and {} do not meet smoothly at vertex {v}",
                strip.edge, next.edge
            )));
        };
        let points = mine.map(|p| self.plan.point(self.cx, v, p));
        if let Some((edge, side)) = through {
            self.plan
                .shorten(self.cx, self.body, edge, v, points[side])?;
        }
        let arc = self.section_arc(s, t)?;
        let curve = self.plan.curve(arc, points[0], points[1]);
        self.plan.ends[s][k] = Some(End {
            curve,
            more: None,
            points,
        });
        self.plan.ends[g][kg] = Some(End {
            curve,
            more: None,
            points: [points[map[0]], points[map[1]]],
        });
        Ok(())
    }

    /// Two blends crossing at a corner whose third edge stays sharp.
    pub(super) fn mitre(
        &mut self,
        s: usize,
        k: usize,
        i: usize,
        g: usize,
        other: EdgeId,
    ) -> Result<(), OpsError> {
        let (v, at) = self.vertex(s, k)?;
        let kg = self.which_end(g, v)?;
        self.mixed(&[s, g], v)?;
        let (strip, next) = (&self.strips[s], &self.strips[g]);
        let j = next
            .side(strip.faces[i])
            .ok_or_else(|| self.cx.invalid("edges do not share a face".into()))?;
        let (t, tg) = (self.nominal(s, k), self.nominal(g, kg));
        let a =
            rail_rail(self.cx, (strip, i, t), (next, j, tg), at).map_err(|e| self.fail(s, e))?;
        let surface = self.surface_of_other(other, strip.faces[1 - i])?;
        let b =
            rail_surface(self.cx, strip, 1 - i, &surface, t, at).map_err(|e| self.fail(s, e))?;
        let mine = self.surface(strip.faces[1 - i])?;
        let b2 = rail_surface(self.cx, next, 1 - j, &mine, tg, at).map_err(|e| self.fail(g, e))?;
        if b.distance(b2) > 4.0 * self.cx.tol.linear {
            return Err(self.cx.unsupported(format!(
                "the blends of edges {} and {} reach the sharp edge at vertex {v} at \
                 different points; only equal setbacks can be mitred",
                strip.edge, next.edge
            )));
        }
        let pa = self.plan.point(self.cx, v, a);
        let pb = self.plan.point(self.cx, v, b);
        self.plan.shorten(self.cx, self.body, other, v, pb)?;
        let hint = self.hint(s, k)?.midpoint(self.hint(g, kg)?);
        let arc = mitre(self.cx, &strip.surface, &next.surface, a, b, hint)
            .map_err(|e| self.fail(s, e))?;
        let curve = self.plan.curve(arc, pa, pb);
        let mut points = [pa; 2];
        points[1 - i] = pb;
        self.plan.ends[s][k] = Some(End {
            curve,
            more: None,
            points,
        });
        let mut points = [pa; 2];
        points[1 - j] = pb;
        self.plan.ends[g][kg] = Some(End {
            curve,
            more: None,
            points,
        });
        Ok(())
    }

    fn surface_of_other(&self, edge: EdgeId, face: FaceId) -> Result<Surface, OpsError> {
        self.surface(self.other_face(edge, face)?)
    }

    /// Three blends meeting: a patch closes the corner.
    pub(super) fn corner(
        &mut self,
        s: usize,
        k: usize,
        others: [usize; 2],
    ) -> Result<(), OpsError> {
        let (v, at) = self.vertex(s, k)?;
        self.valence(v, 3)?;
        let members = [s, others[0], others[1]];
        self.mixed(&members, v)?;
        let ends = [
            k,
            self.which_end(others[0], v)?,
            self.which_end(others[1], v)?,
        ];
        let mut faces: Vec<FaceId> = members.iter().flat_map(|&m| self.strips[m].faces).collect();
        faces.sort_unstable();
        faces.dedup();
        if faces.len() != 3 {
            return Err(self
                .cx
                .unsupported(format!("vertex {v} is not a corner of three faces")));
        }
        // The point of each face where its two trim lines cross.
        let mut on_face = Vec::with_capacity(3);
        for &face in &faces {
            let pair: Vec<(usize, usize, f64)> = (0..3)
                .filter_map(|m| {
                    let strip = &self.strips[members[m]];
                    let side = strip.side(face)?;
                    Some((members[m], side, self.nominal(members[m], ends[m])))
                })
                .collect();
            let [(a, i, ta), (b, j, tb)] = pair[..] else {
                return Err(self
                    .cx
                    .unsupported(format!("vertex {v} is not a corner of three faces")));
            };
            let p = rail_rail(
                self.cx,
                (&self.strips[a], i, ta),
                (&self.strips[b], j, tb),
                at,
            )
            .map_err(|e| self.fail(a, e))?;
            on_face.push((face, self.plan.point(self.cx, v, p)));
        }
        let mut curves = [0; 3];
        let mut centres = [DVec3::ZERO; 3];
        for m in 0..3 {
            let (strip, t) = (&self.strips[members[m]], self.nominal(members[m], ends[m]));
            let points = strip
                .faces
                .map(|f| on_face.iter().find(|(g, _)| *g == f).map_or(0, |&(_, p)| p));
            let p = points.map(|i| self.plan.points[i].1);
            let ts = p.map(|p| strip.sweep.coords(p, t).0);
            let meet = 0.5 * (ts[0] + ts[1]);
            let off = (0..2).any(|i| {
                strip
                    .sweep
                    .point(strip.section.ends[i], meet)
                    .distance(p[i])
                    > 4.0 * self.cx.tol.linear
            });
            if off {
                return Err(self.cx.unsupported(format!(
                    "the three blends at vertex {v} do not close with one section each \
                     (unequal setbacks or an oblique corner)"
                )));
            }
            if let super::section::Cut::Arc { centre, .. } = strip.section.cut {
                centres[m] = strip.sweep.point(centre, meet);
            }
            let arc = self.section_arc(members[m], meet)?;
            curves[m] = self.plan.curve(arc, points[0], points[1]);
            self.plan.ends[members[m]][ends[m]] = Some(End {
                curve: curves[m],
                more: None,
                points,
            });
        }
        let p: [DVec3; 3] = [0, 1, 2].map(|i| self.plan.points[on_face[i].1].1);
        let first = &self.strips[s];
        let (surface, reversed) =
            super::corner::surface(self.cx, first, p, centres, at).map_err(|e| self.fail(s, e))?;
        self.plan.corners.push(Corner {
            vertex: v,
            surface,
            reversed,
            curves,
        });
        Ok(())
    }
}
