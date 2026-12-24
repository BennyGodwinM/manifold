//! The feature panel: inserting or editing a feature with a live preview.
//!
//! Every tentative value is applied to the document on top of a snapshot, so
//! Cancel leaves no trace and OK leaves exactly one undo step.

mod fields;
pub(crate) mod keys;
mod reference;
mod refs;
pub mod view;
mod widgets;

use mf_cmd::Args;
use mf_diag::msg;
use mf_doc::NodeId;
use mf_session::{DocId, Report};
use serde_json::{Map, Value as Json};

pub use fields::{Field, RefKind};
pub use refs::{Stash, new_sketch, referenced, resume, take, take_node};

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
    /// The reference field that picks go to.
    pub active: Option<usize>,
    /// The selection last looked at, to notice a pick in the tree.
    seen: Vec<NodeId>,
    /// The reference fields' buttons, as drawn last.
    references: Vec<(egui::Id, usize)>,
    /// The tree row chosen by keyboard for the reference field.
    row: Option<NodeId>,
}

impl FeaturePanel {
    fn texts(&self) -> Vec<Vec<String>> {
        let text = |f: &Field| match &f.formula {
            Some(formula) => vec![format!("={formula}")],
            None => f.texts.clone(),
        };
        self.fields.iter().map(text).collect()
    }

    /// A failure with the parameters called by their labels.
    fn worded(&self, mut error: String) -> String {
        for field in &self.fields {
            let name = &field.spec.name;
            error = error.replace(
                &msg!("feat.param_quoted", name = name).to_string(),
                &format!("'{}'", field.label),
            );
            if name.contains('_') {
                error = error.replace(name.as_str(), &field.label);
            }
        }
        error
    }

    /// Whether the failure shown names this field.
    pub(crate) fn blames(&self, field: usize) -> bool {
        let label = self.fields.get(field).map(|f| f.label.to_lowercase());
        let error = self.error.as_ref().map(|e| e.to_lowercase());
        label.zip(error).is_some_and(|(l, e)| e.contains(&l))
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
            .filter(|f| f.changed() && f.formula.is_none())
            // A parameter that does not apply keeps what the document has.
            .filter(|f| f.applies(&self.fields))
            // An empty reference keeps the feature's own default, unless it
            // may be left unset.
            .filter_map(|f| match f.json(units) {
                Ok(Json::Null) if !f.spec.optional => None,
                json => Some(json.map(|j| (f.spec.name.clone(), j))),
            })
            .collect()
    }

    /// The formulas to clear and to set, as command arguments for `node`.
    fn formulas(&self, node: NodeId) -> Vec<(&'static str, Args)> {
        let mut out = Vec::new();
        for field in self
            .fields
            .iter()
            .filter(|f| f.formula != f.initial_formula)
        {
            let mut args = Args::from([
                ("node".to_owned(), Json::from(node.0)),
                ("name".to_owned(), Json::from(field.spec.name.clone())),
            ]);
            if field.initial_formula.is_some() {
                out.push(("feature.clear_formula", args.clone()));
            }
            if let Some(formula) = &field.formula {
                args.insert("formula".to_owned(), Json::from(formula.clone()));
                out.push(("feature.set_formula", args));
            }
        }
        out
    }

    /// The commands that reproduce what OK keeps, in an order that replays: a
    /// formula goes before its value is set, and new formulas come last. It is
    /// the order the preview applies them in.
    fn commands(
        &self,
        params: Map<String, Json>,
        formulas: Vec<(&'static str, Args)>,
    ) -> Vec<(&'static str, Args)> {
        let (mut out, set): (Vec<_>, Vec<_>) = formulas
            .into_iter()
            .partition(|(id, _)| *id == "feature.clear_formula");
        if self.editing.is_none() || !params.is_empty() {
            out.push(self.command(params));
        }
        out.extend(set);
        out
    }

    /// The command that stores the values.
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
            let param = node.and_then(|n| n.params.get(&spec.name));
            let value = param.map_or(&spec.default, |p| &p.value);
            Field::new(spec, value, units).driven(param.and_then(|p| p.expr.clone()))
        })
        .collect();
    let name = node.map_or_else(|| tr(&schema.label_key), |n| n.name.clone());
    let mut panel = FeaturePanel {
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
        active: None,
        seen: Vec::new(),
        references: Vec::new(),
        row: None,
    };
    refs::preselect(s, &mut panel);
    s.panel = Some(panel);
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
    let format = s.session.number_format();
    let text = |e: mf_session::SessionError| e.msg().render(&format);
    s.session.begin_preview().map_err(text)?;
    s.session.reset_preview().map_err(text)?;
    let formulas = panel.editing.map(|node| panel.formulas(node));
    // A formula must go before its value can be typed over.
    for (id, args) in formulas.iter().flatten() {
        if *id == "feature.clear_formula" {
            s.session.execute(id, args).map_err(text)?;
        }
    }
    let mut report = match panel.editing {
        Some(_) if params.is_empty() => None,
        Some(node) => Some(s.session.set_parameters(node, params).map_err(text)?),
        None => Some(
            s.session
                .insert_feature(&panel.kind, None, params, None)
                .map_err(text)?,
        ),
    };
    let node = panel.editing.or_else(|| report.as_ref()?.node);
    let Some(node) = node else { return Ok(report) };
    let formulas = formulas.unwrap_or_else(|| panel.formulas(node));
    for (id, args) in &formulas {
        if *id != "feature.set_formula" {
            continue;
        }
        let mut done = s.session.execute(id, args).map_err(text)?;
        // A formula that cannot be worked out is refused.
        let name = args.get("name").and_then(Json::as_str).unwrap_or_default();
        let wrong = s.session.active().and_then(|d| {
            let mut errors = d.document().formula_errors();
            let found = errors.find(|e| e.0 == node && e.1 == name);
            found.map(|e| e.2.to_owned())
        });
        if let Some(message) = wrong {
            return Err(message);
        }
        done.node = Some(node);
        report = Some(done);
    }
    Ok(report)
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
            let failed = panel.node.and_then(|node| node_error(s, node));
            panel.error = failed.map(|e| panel.worded(e));
            show_driven(s, &mut panel);
        }
        Err(e) => {
            panel.accepted = false;
            panel.error = Some(panel.worded(e));
            // Show the document as it was rather than an older attempt.
            if let Err(e) = s.session.reset_preview() {
                log::debug!("preview: {e}");
            }
            s.refresh_all();
        }
    }
    s.panel = Some(panel);
}

/// Shows the values that formulas worked out.
fn show_driven(s: &AppState, panel: &mut FeaturePanel) {
    let units = s.units();
    let node = panel
        .node
        .and_then(|n| s.session.active()?.document().node(n));
    let Some(node) = node else { return };
    for field in panel.fields.iter_mut().filter(|f| f.formula.is_some()) {
        if let Some(value) = node.params.value(&field.spec.name) {
            field.texts = Field::new(&field.spec, value, units).texts;
        }
    }
    panel.applied = Some(panel.texts());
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
    let formulas = panel.node.map_or_else(Vec::new, |n| panel.formulas(n));
    // Formulas take transactions of their own; they still undo as one step.
    let committed = if formulas.is_empty() {
        s.session.commit_preview()
    } else {
        let label = if panel.editing.is_none() {
            "insert"
        } else {
            "set parameter"
        };
        s.session.commit_preview_as_one_step(label)
    };
    match committed {
        Ok(()) => {
            for (id, args) in panel.commands(params, formulas) {
                record(s, id, &args);
            }
        }
        Err(e) => s.notify_error(e.to_string()),
    }
    s.refresh_all();
    if let Some(node) = panel.node {
        // While the panel was open the error stood in it; now say it once.
        if let Some(error) = node_error(s, node) {
            s.notify_error(error);
        }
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
