//! Inserting a feature.

use mf_diag::msg;
use mf_doc::product::{DEFINITIONS_KIND, INSTANCE_KIND};
use mf_doc::{Document, IN_WORK, NodeId, NodeSpec, Transaction, Value};
use mf_feat::sweeps::profile_of;
use mf_feat::{ASSEMBLE, ParamSpec, Produces, SKETCH, ValueType, kinds};
use serde_json::{Map, Value as Json};

use crate::edit::{check_name, get};
use crate::error::{SessionError, failed};
use crate::instance::Patch;
use crate::part::set_in_work;
use crate::refs;
use crate::session::{Report, Session};

/// Whether an argument of this parameter may name a sub-shape of the model.
pub(crate) fn needs_model(spec: &ParamSpec) -> bool {
    matches!(
        spec.ty,
        ValueType::Support
            | ValueType::Axis
            | ValueType::Edges
            | ValueType::Faces
            | ValueType::OtherThickness
            | ValueType::Direction
    )
}

/// The container a new feature goes into: `parent`, or else the first body.
pub(crate) fn parent_for(
    doc: &Document,
    produces: Produces,
    parent: Option<NodeId>,
) -> Result<NodeId, SessionError> {
    let parent = match parent {
        Some(p) => p,
        None if matches!(produces, Produces::Solid | Produces::Sketch) => {
            let root = get(doc, doc.root())?;
            let body = root
                .children
                .iter()
                .copied()
                .find(|&c| doc.node(c).is_some_and(|n| n.kind == kinds::PART_BODY));
            match body {
                Some(body) => body,
                None if produces == Produces::Sketch => doc.root(),
                None => return Err(failed(msg!("session.no_body"))),
            }
        }
        None => doc.root(),
    };
    let container = get(doc, parent)?;
    let allowed = parent == doc.root()
        || [kinds::PART_BODY, kinds::GROUP, DEFINITIONS_KIND].contains(&container.kind.as_str());
    if !allowed {
        return Err(failed(msg!("session.no_features", name = &container.name)));
    }
    Ok(parent)
}

/// Adds a feature after the in-work object of its body, taking its place when
/// it makes a solid, and hides the sketch it consumes.
pub(crate) fn add_feature(
    tx: &mut Transaction<'_>,
    parent: NodeId,
    mut spec: NodeSpec,
    solid: bool,
) -> mf_doc::Result<NodeId> {
    let doc = tx.document();
    let container = doc.get(parent)?;
    let after = match container.params.value(IN_WORK) {
        Some(Value::Ref(id)) if container.kind == kinds::PART_BODY => {
            container.children.iter().position(|c| c == id)
        }
        _ => None,
    };
    // Behind the sketches that follow it, which the feature may use.
    let after = after.map(|at| {
        let sketches = container.children[at + 1..]
            .iter()
            .take_while(|&&c| doc.node(c).is_some_and(|n| n.kind == SKETCH));
        at + sketches.count()
    });
    if solid {
        // What a command makes fuses; see [`ASSEMBLE`].
        spec = spec.with_param(ASSEMBLE, Value::Bool(false));
    }
    let consumed: Vec<NodeId> = [profile_of(&spec.params), position_of(&spec.params)]
        .into_iter()
        .flatten()
        .filter(|&s| doc.node(s).is_some_and(|n| n.kind == SKETCH))
        .collect();
    let node = tx.add(parent, spec)?;
    if let Some(after) = after {
        tx.reorder(node, after + 1)?;
        if solid {
            set_in_work(tx, parent, Some(node))?;
        }
    }
    for sketch in consumed {
        tx.set_visible(sketch, false)?;
    }
    Ok(node)
}

/// The positioning sketch of a hole.
fn position_of(params: &mf_doc::ParamMap) -> Option<NodeId> {
    match params.value("position") {
        Some(Value::Ref(id)) => Some(*id),
        _ => None,
    }
}

impl Session {
    /// Inserts a feature. Parameters not given take the schema defaults.
    ///
    /// # Errors
    /// Unknown kind, bad parameter or parent.
    pub fn insert_feature(
        &mut self,
        kind: &str,
        parent: Option<NodeId>,
        params: &Map<String, Json>,
        name: Option<&str>,
    ) -> Result<Report, SessionError> {
        let schema = self
            .features
            .schema(kind)
            .cloned()
            .ok_or_else(|| failed(msg!("session.unknown_kind", kind = kind)))?;
        if kind == INSTANCE_KIND {
            return Err(failed(msg!("session.use_insert_instance")));
        }
        if kind == mf_doc::PARAMETERS_KIND {
            return Err(failed(msg!("session.use_param_create")));
        }
        let doc = &self.open_ref()?.document;
        let parent = parent_for(doc, schema.produces, parent)?;
        if let Some(unknown) = params.keys().find(|k| schema.param(k).is_none()) {
            return Err(failed(msg!(
                "session.no_parameter",
                kind = kind,
                name = unknown
            )));
        }
        let name = match name {
            Some(n) => {
                check_name(n)?;
                n.to_owned()
            }
            None => doc.unique_name(&mf_diag::i18n::tr(&schema.label_key)),
        };
        if params
            .keys()
            .any(|k| schema.param(k).is_some_and(needs_model))
        {
            self.ensure_design_mode()?;
        }
        let doc = &self.open_ref()?.document;
        let mut spec = NodeSpec::new(kind, name);
        for p in &schema.params {
            let value = match params
                .get(&p.name)
                .filter(|j| !((p.is_required() || p.optional) && j.is_null()))
            {
                Some(json) => p
                    .parse_json(&refs::complete(doc, parent, p, json)?)
                    .map_err(|e| failed(msg!("session.parameter", name = &p.name, cause = e)))?,
                None if p.is_required() => {
                    return Err(failed(msg!("session.parameter_required", name = &p.name)));
                }
                None => p.default.clone(),
            };
            spec = spec.with_param(p.name.clone(), value);
        }
        let solid = matches!(schema.produces, Produces::Solid | Produces::Body);
        let node = self.apply("insert", Patch::Rebuild, true, |tx, _| {
            add_feature(tx, parent, spec, solid)
        })?;
        Ok(Report {
            node: Some(node),
            ..self.report()
        })
    }
}
