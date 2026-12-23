//! Mass properties of a node: a feature, body, instance, definition or the
//! whole product, at unit density.

use std::collections::BTreeMap;
use std::sync::Arc;

use mf_doc::product::{DEFINITIONS_KIND, INSTANCE_KIND, SOURCE_NODE};
use mf_doc::{NodeId, Value};
use mf_feat::{FeatureOutput, ShapeKey};
use mf_math::{DMat3, DMat4, DVec3, Tol, Transform};
use mf_ops::{MassProps, mass_properties};
use mf_topo::Body;
use serde::Serialize;
use serde_json::json;

use crate::document::OpenDocument;
use crate::error::{SessionError, failed};
use crate::model::{Loader, placement_of};
use crate::session::{Report, Session};

/// Combined mass properties (volume, area, centroid, inertia about the
/// centroid in row order).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Mass {
    /// Volume.
    pub volume: f64,
    /// Surface area.
    pub area: f64,
    /// Centre of mass.
    pub centroid: [f64; 3],
    /// Inertia tensor.
    pub inertia: [[f64; 3]; 3],
}

fn combine(parts: &[(MassProps, DMat4)]) -> Mass {
    let volume: f64 = parts.iter().map(|(p, _)| p.volume).sum();
    let area: f64 = parts.iter().map(|(p, _)| p.area).sum();
    let moment = parts.iter().fold(DVec3::ZERO, |s, (p, m)| {
        s + m.transform_point3(p.centroid) * p.volume
    });
    let centroid = moment / volume;
    let inertia = parts.iter().fold(DMat3::ZERO, |sum, (p, m)| {
        let r = DMat3::from_mat4(*m);
        let d = m.transform_point3(p.centroid) - centroid;
        let outer = DMat3::from_cols(d * d.x, d * d.y, d * d.z);
        let shift = (DMat3::IDENTITY * d.length_squared() - outer) * p.volume;
        sum + r * p.inertia * r.transpose() + shift
    });
    Mass {
        volume,
        area,
        centroid: centroid.to_array(),
        inertia: inertia.transpose().to_cols_array_2d(),
    }
}

/// The shapes of a definition: its own features and what its instances
/// show, placed relative to it.
fn definition_shapes(
    open: &OpenDocument,
    start: NodeId,
    limit: usize,
) -> Result<Vec<(ShapeKey, DMat4)>, SessionError> {
    let doc = &open.document;
    let mut out = Vec::new();
    let mut stack = vec![(start, DMat4::IDENTITY)];
    let mut steps = 0;
    while let Some((id, mut at)) = stack.pop() {
        steps += 1;
        if steps > limit {
            return Err(failed("the definition is too large to measure"));
        }
        let Some(node) = doc.node(id).filter(|n| !n.is_suppressed()) else {
            continue;
        };
        if node.kind == INSTANCE_KIND {
            at *= DMat4::from_cols_array(&placement_of(node));
            match node.params.value(SOURCE_NODE) {
                Some(Value::Ref(target)) => stack.push((*target, at)),
                _ => return Err(failed(format!("measure '{}' in its own file", node.name))),
            }
        }
        if let Some(shown) = open.shown.get(&id) {
            out.extend(shown.entry.keys.iter().map(|&k| (k, at)));
        }
        stack.extend(node.children.iter().rev().map(|&c| (c, at)));
    }
    Ok(out)
}

impl Session {
    /// The bodies below `node` with their placements.
    fn solids_of(
        &mut self,
        node: NodeId,
    ) -> Result<Vec<(Arc<Body>, ShapeKey, DMat4)>, SessionError> {
        self.ensure_design_mode()?;
        self.update_scene()?;
        let id = self.active_id()?;
        let open = self
            .documents
            .get_mut(&id)
            .ok_or(SessionError::UnknownDocument(id))?;
        let doc = &open.document;
        let target = doc.get(node)?;
        let mut defined = false;
        let mut at = Some(target.id);
        while let Some(n) = at.and_then(|a| doc.node(a)) {
            defined |= n.kind == DEFINITIONS_KIND;
            at = n.parent;
        }
        let mut bodies: BTreeMap<ShapeKey, Arc<Body>> = BTreeMap::new();
        for (&n, shown) in &open.shown {
            if let Some(output) = doc.output_as::<FeatureOutput>(n) {
                for (&key, body) in shown.entry.keys.iter().zip(output.solids()) {
                    bodies.insert(key, body.clone());
                }
            }
        }
        // A definition is measured once, not once per use.
        let wanted: Vec<(ShapeKey, DMat4)> = if defined {
            definition_shapes(open, node, self.options.max_instances)?
        } else {
            open.scene
                .items()
                .iter()
                .filter(|item| {
                    item.chain
                        .iter()
                        .chain(std::iter::once(&item.feature))
                        .any(|&from| {
                            let mut at = Some(from);
                            while let Some(a) = at {
                                if a == node {
                                    return true;
                                }
                                at = doc.node(a).and_then(|n| n.parent);
                            }
                            false
                        })
                })
                .map(|i| (i.shape, DMat4::from_cols_array(&i.world)))
                .collect()
        };
        if wanted.iter().any(|(k, _)| !bodies.contains_key(k)) {
            // Referenced files: build them to get their bodies.
            let folder = open
                .path
                .as_ref()
                .and_then(|p| p.parent())
                .map(ToOwned::to_owned);
            let paths: Vec<String> = doc
                .instances()
                .with_limit(self.options.max_instances)
                .filter_map(Result::ok)
                .filter(|i| !i.source.path.is_empty())
                .map(|i| i.source.path.to_owned())
                .collect();
            let mut loader = Loader {
                features: &self.features,
                options: &self.options,
                cache: &mut open.cache,
                externals: &mut open.externals,
                need_bodies: true,
                stack: open.path.clone().into_iter().collect(),
            };
            if let Some(folder) = folder {
                for path in paths {
                    if let Ok(model) = loader.external(&folder, &path) {
                        bodies.extend(model.bodies.iter().map(|(k, b)| (*k, b.clone())));
                    }
                }
            }
        }
        wanted
            .into_iter()
            .map(|(key, m)| {
                let body = bodies
                    .get(&key)
                    .ok_or_else(|| failed("a referenced shape could not be built"))?;
                Ok((body.clone(), key, m))
            })
            .collect()
    }

    /// Mass properties of everything a node shows.
    ///
    /// # Errors
    /// Unknown node, nothing solid below it, or a placement is not rigid.
    pub fn mass_of(&mut self, node: NodeId) -> Result<Mass, SessionError> {
        let solids = self.solids_of(node)?;
        let name = self.open_ref()?.document.get(node)?.name.clone();
        if solids.is_empty() {
            return Err(failed(format!("'{name}' has no solid to measure")));
        }
        let t = self.open_ref()?.document.tolerance();
        let tol = Tol {
            linear: t.linear,
            angular: t.angular,
        };
        let mut known: BTreeMap<ShapeKey, MassProps> = BTreeMap::new();
        let mut parts = Vec::with_capacity(solids.len());
        for (body, key, m) in solids {
            if !Transform::from_mat4(m, &tol).is_ok_and(|t| t.is_rigid(&tol)) {
                return Err(failed(format!("'{name}': a placement is not rigid")));
            }
            let props = match known.get(&key) {
                Some(p) => *p,
                None => {
                    let p = mass_properties(&body, self.options.mass_accuracy)
                        .map_err(|e| failed(format!("'{name}': {e}")))?;
                    known.insert(key, p);
                    p
                }
            };
            parts.push((props, m));
        }
        Ok(combine(&parts))
    }

    /// [`Session::mass_of`] as a command report.
    ///
    /// # Errors
    /// As [`Session::mass_of`].
    pub fn measure(&mut self, node: NodeId) -> Result<Report, SessionError> {
        let mass = self.mass_of(node)?;
        Ok(Report {
            data: json!(mass),
            ..self.report()
        })
    }
}
