//! The floating window of the feature panel.

use egui::{Align, Align2, Grid, Layout, ScrollArea, Window};
use mf_doc::NodeId;
use mf_feat::{FeatureOutput, ValueType};

use super::FeaturePanel;
use super::widgets::{Typed, rows};
use crate::a11y::{Overlay, Region, node};
use crate::layout::Ctx;
use crate::strings::tr;

pub fn show(ctx: &egui::Context, cx: &mut Ctx) {
    let look = *cx.look;
    watch_selection(cx);
    let debounce = cx
        .state
        .config
        .settings
        .get_int("ui.preview_debounce_ms")
        .unwrap_or(0) as f64
        / 1000.0;
    // Taken out so that the rows can use the rest of the state.
    let Some(mut panel) = cx.state.panel.take() else {
        return;
    };
    let mut command = None;
    let mut typed = Typed::default();
    let mut open = true;
    panel.references.clear();
    let title = panel.title.clone();
    Window::new(&title)
        .id(egui::Id::unique("feature_panel"))
        .collapsible(false)
        .resizable(false)
        .open(&mut open)
        .pivot(Align2::RIGHT_TOP)
        .default_pos(
            ctx.content_rect().right_top()
                + egui::vec2(
                    -look.s.margin,
                    look.s.topbar + look.s.tabbar + look.s.margin,
                ),
        )
        .show(ctx, |ui| {
            // Scrolls when the window is short or the interface scale large.
            let room = ctx.content_rect().height() - look.s.topbar - look.s.tabbar;
            let height = (room - 4.0 * look.s.button - 2.0 * look.s.margin).max(look.s.button);
            let list = ScrollArea::vertical().max_height(height).show(ui, |ui| {
                Grid::new("fields").num_columns(3).show(ui, |ui| {
                    for at in 0..panel.fields.len() {
                        if panel.fields[at].applies(&panel.fields) && offered(cx, &panel, at) {
                            rows(ui, cx, &mut panel, at, &mut typed);
                        }
                    }
                });
            });
            crate::a11y::name_scroll_bars(ui, list.id);
            if let Some(first) = typed.fields.first() {
                cx.state.focus.initial(Overlay::Panel, first);
                cx.state.focus.entry(Region::Panel, first.id);
            }
            for field in &typed.fields {
                cx.state.focus.region(Region::Panel, field.id);
            }
            if let Some(error) = &panel.error {
                ui.set_max_width(look.s.panel_width);
                let text = egui::RichText::new(error).color(look.c.error);
                node::announce(&ui.add(egui::Label::new(text).wrap()));
            }
            ui.separator();
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                for (key, id) in [
                    ("ui.preview", "panel.preview"),
                    ("ui.cancel", "panel.cancel"),
                    ("ui.ok", "panel.ok"),
                ] {
                    let button = ui.button(tr(key));
                    cx.state.focus.region(Region::Panel, button.id);
                    if button.clicked() {
                        command = Some(id);
                    }
                }
            });
        });
    if !open {
        command = Some("panel.cancel");
    }
    let id = egui::Id::unique("feature_panel");
    node::title_bar(ctx, &mut cx.state.focus, id, &panel.title, look.s.button);
    schedule(ctx, &mut panel, &typed, debounce, &mut command);
    cx.state.panel = Some(panel);
    if let Some(field) = typed.sketch_for {
        let args = mf_cmd::Args::from([("field".to_owned(), field.into())]);
        cx.queue.push(("panel.new_sketch".to_owned(), args));
    }
    if let Some(command) = command {
        cx.invoke(command);
    }
}

/// The choice of profiles is offered only when there is something to choose.
fn offered(cx: &Ctx, panel: &FeaturePanel, at: usize) -> bool {
    let field = &panel.fields[at];
    if field.spec.ty != ValueType::Elements || field.texts.iter().any(|t| !t.is_empty()) {
        return true;
    }
    let profile = panel
        .fields
        .iter()
        .find(|f| f.spec.ty == ValueType::SketchRef)
        .and_then(|f| f.value().as_u64());
    let open = cx.state.session.active();
    let sketch = profile
        .zip(open)
        .and_then(|(id, d)| d.document().output_as::<FeatureOutput>(NodeId(id)));
    matches!(sketch, Some(FeatureOutput::Sketch(s)) if s.profiles.profiles.len() > 1)
}

/// A sketch or plane picked in the tree goes into the field that takes it.
fn watch_selection(cx: &mut Ctx) {
    let selection = cx.state.selection();
    let Some(panel) = &mut cx.state.panel else {
        return;
    };
    if panel.seen == selection {
        return;
    }
    panel.seen.clone_from(&selection);
    if let [node] = selection[..] {
        super::take_node(cx.state, node);
    }
}

/// Previews once typing has paused, or at once on Enter.
fn schedule(
    ctx: &egui::Context,
    panel: &mut FeaturePanel,
    typed: &Typed,
    debounce: f64,
    command: &mut Option<&'static str>,
) {
    let now = ctx.input(|i| i.time);
    if typed.changed {
        panel.due = Some(now + debounce);
    }
    if typed.entered {
        panel.due = Some(now);
    }
    let Some(due) = panel.due else { return };
    if command.is_some() {
        panel.due = None;
    } else if now >= due {
        panel.due = None;
        if panel.stale() {
            *command = Some("panel.preview");
        }
    } else {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(due - now));
    }
}
