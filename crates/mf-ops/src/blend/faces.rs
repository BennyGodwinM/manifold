//! The blend faces and corner patches of the new body.

use std::f64::consts::TAU;

use mf_geom::{ParamCurve, ParamSurface, Surface};
use mf_math::DVec2;
use mf_topo::FaceName;

use super::build::{Build, New};
use super::pcurve::Pcurve;
use crate::error::OpsError;
use crate::primitives::{degenerate, line2};

use crate::reason::Reason;

/// Tolerances of surface speed below which a point is a pole of the patch: a
/// derivative that short has no usable direction.
const POLE: f64 = 10.0;

impl Build<'_> {
    /// A face bounded by new edges only, its pcurves made continuous; a corner
    /// sphere gets a degenerate coedge at its pole.
    pub(super) fn new_face(
        &mut self,
        surface: Surface,
        back: bool,
        name: FaceName,
        uses: &[(New, bool)],
    ) -> Result<(), OpsError> {
        let mut specs = Vec::with_capacity(uses.len() + 1);
        let mut pcs: Vec<Pcurve> = Vec::with_capacity(uses.len());
        for (e, rev) in uses {
            let near = pcs.last().map(|p| (0.0, p.0.eval(p.1.hi)));
            let (spec, pc) = self.coedge(&surface, e, *rev, near)?;
            specs.push(spec);
            pcs.push(pc);
        }
        // Joints at a pole need the collapsed side of the parameter rectangle.
        let mut poles = Vec::new();
        if let Surface::Sphere(_) = surface {
            for i in 0..uses.len() {
                let j = (i + 1) % uses.len();
                let (e, rev) = &uses[i];
                let a = pcs[i].0.eval(pcs[i].1.hi);
                if surface.derivs(a.x, a.y).du.length() > POLE * self.cx.tol.linear {
                    continue;
                }
                let z = pcs[j].0.eval(pcs[j].1.lo);
                let turn = z.x - a.x;
                let turn = turn - (turn / TAU).round() * TAU;
                let to = DVec2::new(a.x + turn, a.y);
                let line = line2(self.cx.op, a, to)?;
                poles.push((i + 1, degenerate(e.ends[usize::from(!*rev)], line)));
            }
        }
        for (at, spec) in poles.into_iter().rev() {
            specs.insert(at, spec);
        }
        let face = self.b.face(surface, back, Some(name));
        self.b.add_loop(face, specs);
        Ok(())
    }

    pub(super) fn blend_faces(&mut self, names: &[FaceName]) -> Result<(), OpsError> {
        for (s, strip) in self.strips.iter().enumerate() {
            let [Some(e0), Some(e1)] = self.plan.ends[s] else {
                continue;
            };
            let [r0, r1] = self.rails[s].clone();
            let c0 = self.curves[e0.curve].clone();
            let c1 = self.curves[e1.curve].clone();
            let forward = self.plan.curves[e0.curve].from == e0.points[0];
            let backward = self.plan.curves[e1.curve].from != e1.points[0];
            // A trim line without length leaves a three-sided face.
            let mut uses = Vec::with_capacity(6);
            uses.extend(r0.map(|(e, flipped)| (e, !flipped)));
            uses.push((c0, !forward));
            uses.extend(e0.more.map(|c| (self.curves[c].clone(), !forward)));
            uses.extend(r1);
            // The far end is run the other way, so its second part comes first.
            uses.extend(e1.more.map(|c| (self.curves[c].clone(), !backward)));
            uses.push((c1, !backward));
            self.new_face(strip.surface.clone(), strip.reversed, names[s], &uses)?;
        }
        Ok(())
    }

    pub(super) fn corner_faces(&mut self, names: &[FaceName]) -> Result<(), OpsError> {
        for (n, corner) in self.plan.corners.iter().enumerate() {
            let mut open = Vec::with_capacity(3);
            for &curve in &corner.curves {
                // Opposite to the way the blend face runs along it.
                let used = self.plan.ends.iter().find_map(|ends| {
                    (0..2).find_map(|k| {
                        let e = ends[k].filter(|e| e.curve == curve)?;
                        Some((e.points, k))
                    })
                });
                let (points, k) = used.ok_or_else(|| self.cx.invalid(Reason::UnusedCornerCurve))?;
                let from = points[usize::from(k == 0)];
                open.push((
                    self.curves[curve].clone(),
                    self.plan.curves[curve].from != from,
                ));
            }
            let start = |u: &(New, bool)| u.0.ends[usize::from(u.1)];
            let end = |u: &(New, bool)| u.0.ends[usize::from(!u.1)];
            let mut chain = vec![open.remove(0)];
            while !open.is_empty() {
                let last = end(&chain[chain.len() - 1]);
                let Some(next) = open.iter().position(|u| start(u) == last) else {
                    return Err(self.cx.unsupported(Reason::CornerPatchOpen));
                };
                chain.push(open.remove(next));
            }
            self.new_face(corner.surface.clone(), corner.reversed, names[n], &chain)?;
        }
        Ok(())
    }
}
