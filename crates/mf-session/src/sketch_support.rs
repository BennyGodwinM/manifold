//! What a user interface needs about the support of a sketch: the sketch
//! plane, and the planar face a ray hits.

use mf_diag::{msg, msg::Msg};
use mf_doc::{NodeId, Value};
use mf_feat::{FeatureOutput, SKETCH, refs};
use mf_math::{DVec3, Frame, Tol};
use mf_tess::{TessOptions, tessellate};
use mf_topo::{NameIndex, SubShapeName};
use serde_json::json;

use crate::error::{SessionError, failed};
use crate::session::{Report, Session};

fn frame_json(f: &Frame) -> serde_json::Value {
    json!({
        "origin": f.origin.to_array(),
        "x": f.x.to_array(),
        "y": f.y.to_array(),
        "normal": f.z.to_array(),
    })
}

/// Distance along the ray to a triangle, from either side.
fn hit(origin: DVec3, direction: DVec3, [a, b, c]: [DVec3; 3]) -> Option<f64> {
    let (e1, e2) = (b - a, c - a);
    let p = direction.cross(e2);
    let det = e1.dot(p);
    if det == 0.0 {
        return None;
    }
    let s = origin - a;
    let u = s.dot(p) / det;
    let q = s.cross(e1);
    let v = direction.dot(q) / det;
    let t = e2.dot(q) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 0.0).then_some(t)
}

impl Session {
    fn support_tolerance(&self) -> Result<Tol, SessionError> {
        let t = self.open_ref()?.document.tolerance();
        Ok(Tol {
            linear: t.linear,
            angular: t.angular,
        })
    }

    /// The plane of a sketch in part coordinates, from its support, so that a
    /// sketch that no longer solves can still be entered.
    ///
    /// # Errors
    /// Not a sketch, or its support is gone.
    pub fn sketch_frame(&mut self, node: NodeId) -> Result<Report, SessionError> {
        self.ensure_design_mode()?;
        let tol = self.support_tolerance()?;
        let margin = self.features.reference_margin();
        let doc = &self.open_ref()?.document;
        let target = doc.get(node)?;
        if target.kind != SKETCH {
            return Err(failed(msg!(
                "session.sketch.not_sketch",
                name = &target.name
            )));
        }
        let missing = || failed(msg!("session.sketch.support_missing", name = &target.name));
        let frame = match target.params.value("support") {
            Some(Value::Ref(id)) => match doc.output_as::<FeatureOutput>(*id) {
                Some(FeatureOutput::Frame(frame)) => *frame,
                _ => return Err(missing()),
            },
            Some(Value::SubShape(r)) => {
                let source = doc.reference_source(node, r.node).ok_or_else(missing)?;
                let Some(FeatureOutput::Solid(body)) = doc.output_as::<FeatureOutput>(source)
                else {
                    return Err(missing());
                };
                let found = refs::resolve(body, r, margin, &tol).map_err(failed)?;
                let mf_topo::SubShapeId::Face(face) = found.id else {
                    return Err(missing());
                };
                refs::face_frame(body, face, &tol).map_err(failed)?
            }
            _ => return Err(missing()),
        };
        Ok(Report {
            node: Some(node),
            data: json!({ "frame": frame_json(&frame) }),
            ..self.report()
        })
    }

    /// The planar face of a body or feature that a ray hits first, as a
    /// `support` argument for `sketch.create`. `data.support` and `data.frame`.
    ///
    /// # Errors
    /// The ray meets no face of the node, or the nearest face is not planar.
    pub fn support_at(
        &mut self,
        node: NodeId,
        origin: DVec3,
        direction: DVec3,
    ) -> Result<Report, SessionError> {
        self.ensure_design_mode()?;
        let tol = self.support_tolerance()?;
        let doc = &self.open_ref()?.document;
        let target = doc.get(node)?;
        // A body stands for the solid after its last feature that has one.
        let has_solid = |id: &NodeId| {
            matches!(
                doc.output_as::<FeatureOutput>(*id),
                Some(FeatureOutput::Solid(_))
            )
        };
        let feature = target
            .children
            .iter()
            .rev()
            .copied()
            .find(has_solid)
            .unwrap_or(node);
        let Some(FeatureOutput::Solid(body)) = doc.output_as::<FeatureOutput>(feature) else {
            return Err(failed(msg!("session.no_solid", name = &target.name)));
        };
        let mesh =
            tessellate(body, &TessOptions::default()).map_err(|e| failed(Msg::verbatim(e)))?;
        let at = |i: u32| {
            mesh.positions
                .get(i as usize)
                .map(|p| DVec3::new(p[0].into(), p[1].into(), p[2].into()))
        };
        let mut nearest = None;
        for (face, range) in &mesh.face_ranges {
            let indices = mesh
                .indices
                .get(range.start as usize..range.end as usize)
                .unwrap_or(&[]);
            for t in indices.as_chunks::<3>().0 {
                let (Some(a), Some(b), Some(c)) = (at(t[0]), at(t[1]), at(t[2])) else {
                    continue;
                };
                if let Some(d) = hit(origin, direction, [a, b, c])
                    && nearest.is_none_or(|(best, _)| d < best)
                {
                    nearest = Some((d, *face));
                }
            }
        }
        let (_, face) = nearest.ok_or_else(|| failed(msg!("session.no_face")))?;
        let frame = refs::face_frame(body, face, &tol).map_err(failed)?;
        let name = NameIndex::new(body, &tol)
            .name_of_face(face)
            .copied()
            .ok_or_else(|| failed(msg!("session.face_unnamed")))?;
        // The reference records the feature that made the face.
        let name = SubShapeName::Face(name);
        let feature = refs::maker(doc, &name).unwrap_or(feature);
        let support = json!({ "node": feature.0, "name": name });
        Ok(Report {
            node: Some(node),
            data: json!({ "support": support, "frame": frame_json(&frame) }),
            ..self.report()
        })
    }
}
