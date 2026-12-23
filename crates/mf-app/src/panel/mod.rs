//! The feature panel: inserting or editing a feature with a live preview.
//!
//! Every tentative value is applied to the document on top of a snapshot, so
//! Cancel leaves no trace and OK leaves exactly one undo step.

mod fields;
pub mod view;

use mf_cmd::Args;
use mf_doc::NodeId;
use mf_session::{DocId, Report};
use serde_json::{Map, Value as Json};

pub use fields::Field;

use crate::doc::run::{after, record};
use crate::state::AppState;
use crate::strings::{tr, tr_args};

pub struct FeaturePanel {
    pub kind: String,
    pub title: String,
    /// The feature being edited; `None` while inserting.
    pub editing: Option<NodeId>,
    pub fields: Vec<Field>,
    /// The node the preview shows.
    pub node: Option<NodeId>,
    /// Why the values cannot be used, or why the feature failed.
    pub error: Option<String>,
    document: DocId,
    /// The values the preview was made from.
    applied: Option<Vec<Vec<String>>>,
    /// Whether those values were accepted by the session.
    accepted: bool,
    /// When to preview the typed values.
    pub due: Option<f64>,
}

impl FeaturePanel {
    fn texts(&self) -> Vec<Vec<String>> {
        self.fields.iter().map(|f| f.texts.clone()).collect()
    }

    /// True if the preview does not show the typed values.
    pub fn stale(&self) -> bool {
        self.applied.as_ref() != Some(&self.texts())
    }

    /// The parameters that differ from where the panel started.
    fn params(&self, state: &AppState) -> Result<Map<String, Json>, String> {
        let units = state.units();
        self.fields
            .iter()
            .filter(|f| f.changed())
            .map(|f| Ok((f.spec.name.clone(), f.json(units)?)))
            .collect()
    }

    /// The command that reproduces what OK keeps.
    fn command(&self, params: Map<String, Json>) -> (&'static str, Args) {
        match self.editing {
            Some(node) => (
                "feature.set_params",
                Args::from([
                    ("node".to_owned(), Json::from(node.0)),
                    ("params".to_owned(), Json::Object(params)),
                ]),
            ),
            None => (
                "feature.insert",
                Args::from([
                    ("kind".to_owned(), Json::from(self.kind.clone())),
                    ("params".to_owned(), Json::Object(params)),
                ]),
            ),
        }
    }
}

fn open(s: &mut AppState, kind: &str, editing: Option<NodeId>) -> Result<(), String> {
    cancel(s);
    let units = s.units();
    let open = s.session.active();
    let document = open.ok_or_else(|| tr("ui.error.no_document"))?.id();
    let node = editing.and_then(|id| open?.document().node(id));
    let schema = s.session.features().schema(kind);
    let schema = schema.filter(|schema| !schema.params.is_empty());
    let Some(schema) = schema else {
        return Err(tr("ui.error.nothing_to_edit"));
    };
    let fields = schema
        .params
        .iter()
        .map(|spec| {
            let value = node.and_then(|n| n.params.value(&spec.name));
            Field::new(spec, value.unwrap_or(&spec.default), units)
        })
        .collect();
    let name = node.map_or_else(|| tr(&schema.label_key), |n| n.name.clone());
    s.panel = Some(FeaturePanel {
        kind: kind.to_owned(),
        title: tr_args("panel.title", &[("name", &name)]),
        editing,
        fields,
        node: editing,
        error: None,
        document,
        applied: None,
        accepted: false,
        due: None,
    });
    apply(s);
    Ok(())
}

pub fn open_insert(s: &mut AppState, kind: &str) -> Result<(), String> {
    let part = s
        .session
        .active()
        .is_some_and(|d| d.document().kind() == mf_doc::DocKind::Part);
    if !part {
        return Err(tr("ui.error.need_part"));
    }
    open(s, kind, None)
}

pub fn open_edit(s: &mut AppState, node: NodeId) -> Result<(), String> {
    cancel(s);
    let kind = s
        .session
        .active()
        .and_then(|d| d.document().node(node))
        .map(|n| n.kind.clone())
        .ok_or_else(|| tr("ui.error.select_first"))?;
    open(s, &kind, Some(node))
}

fn tentative(
    s: &mut AppState,
    panel: &FeaturePanel,
    params: &Map<String, Json>,
) -> Result<Option<Report>, String> {
    let text = |e: mf_session::SessionError| e.to_string();
    s.session.begin_preview().map_err(text)?;
    s.session.reset_preview().map_err(text)?;
    match panel.editing {
        Some(_) if params.is_empty() => Ok(None),
        Some(node) => s.session.set_parameters(node, params).map(Some),
        None => s
            .session
            .insert_feature(&panel.kind, None, params, None)
            .map(Some),
    }
    .map_err(text)
}

/// Previews the typed values.
pub fn apply(s: &mut AppState) {
    let Some(mut panel) = s.panel.take() else {
        return;
    };
    panel.due = None;
    panel.applied = Some(panel.texts());
    let result = panel
        .params(s)
        .and_then(|params| tentative(s, &panel, &params));
    match result {
        Ok(report) => {
            panel.accepted = true;
            panel.node = panel.editing.or(report.as_ref().and_then(|r| r.node));
            after(s, "panel.preview", &report.unwrap_or_default());
            panel.error = panel.node.and_then(|node| node_error(s, node));
        }
        Err(e) => {
            panel.accepted = false;
            panel.error = Some(e);
            // Show the document as it was rather than an older attempt.
            if let Err(e) = s.session.reset_preview() {
                log::debug!("preview: {e}");
            }
            s.refresh_all();
        }
    }
    s.panel = Some(panel);
}

fn node_error(s: &AppState, node: NodeId) -> Option<String> {
    let open = s.session.active()?;
    open.node_error(node).map(str::to_owned)
}

/// Keeps the previewed values as one undo step. Values the session rejects
/// leave the panel open.
pub fn ok(s: &mut AppState) {
    if s.panel.as_ref().is_some_and(FeaturePanel::stale) {
        apply(s);
    }
    let Some(panel) = s.panel.take() else { return };
    if !panel.accepted {
        s.panel = Some(panel);
        return;
    }
    let params = match panel.params(s) {
        Ok(params) => params,
        Err(e) => {
            log::warn!("panel: {e}");
            return;
        }
    };
    if let Err(e) = s.session.commit_preview() {
        s.notify_error(e.to_string());
    }
    if panel.editing.is_none() || !params.is_empty() {
        let (id, args) = panel.command(params);
        record(s, id, &args);
    }
    s.refresh_all();
    if let Some(node) = panel.node {
        let name = crate::doc::node_name(&s.session, node);
        s.prompt = tr_args("ui.prompt.feature_done", &[("name", &name)]);
    }
}

/// Closes the panel and takes the preview back.
pub fn cancel(s: &mut AppState) {
    let Some(panel) = s.panel.take() else { return };
    if s.session.active().is_some_and(|d| d.id() == panel.document)
        && let Err(e) = s.session.cancel_preview()
    {
        s.notify_error(e.to_string());
    }
    s.refresh_all();
}
