//! The small windows of the Sketcher: the constraint dialog, the field that
//! changes a dimension, the over-constraint question, Sketch Analysis, the
//! right-click menu of the Constraint tool and the choices of the operations.

use std::collections::BTreeSet;

use egui::{Align2, Area, Id, Key, Modal, Order, Response, TextEdit, Ui, Vec2, Window};
use mf_cmd::{Args, SettingValue, Settings};
use mf_sketch::{ConstraintId, Geometry};
use serde_json::Value;

use super::analysis::rows;
use super::extra::Mode;
use super::geometric::{Geo, applies, present};
use super::interact::editing;
use super::measure::Measure;
use super::operate::Op;
use super::tolerance;
use crate::layout::Ctx;
use crate::state::AppState;
use crate::strings::tr;

/// Opens the constraint dialog, or closes it.
pub fn toggle_constraint_dialog(s: &mut AppState) -> Result<(), String> {
    let k = editing(s)?;
    k.extra.dialog = match k.extra.dialog {
        Some(_) => None,
        None => Some(BTreeSet::new()),
    };
    Ok(())
}

pub fn toggle_analysis(s: &mut AppState) -> Result<(), String> {
    let k = editing(s)?;
    k.extra.analysis = !k.extra.analysis;
    Ok(())
}

/// Selects the elements of a row of Sketch Analysis.
pub fn analysis_select(s: &mut AppState, row: usize) -> Result<(), String> {
    let tol = tolerance(s);
    let k = editing(s)?;
    let found = rows(&k.model, &tol)
        .into_iter()
        .nth(row)
        .ok_or_else(|| tr("sketch.error.nothing_selected"))?;
    k.extra.chosen = found.constraints.iter().copied().collect();
    // A constraint highlights its geometry by itself.
    k.selection = if found.constraints.is_empty() {
        found.entities.into_iter().collect()
    } else {
        BTreeSet::new()
    };
    Ok(())
}

/// Opens the field of the named dimension, or of the one selected one.
pub fn open_editor(s: &mut AppState, id: Option<u64>) -> Result<(), String> {
    let k = editing(s)?;
    let id = id
        .map(ConstraintId)
        .or_else(|| k.extra.chosen.first().copied())
        .ok_or_else(|| tr("sketch.error.not_a_dimension"))?;
    let at = k.extra.editor_at.take().or_else(|| {
        let hit = k.extra.hits.iter().find(|h| h.id == id)?;
        Some(hit.rect.center())
    });
    super::edit::open(s, id, at.unwrap_or(egui::Pos2::new(400.0, 300.0)))
}

fn flag(ui: &mut Ui, settings: &mut Settings, id: &str, label: &str) {
    let mut on = settings.get_bool(id).unwrap_or_default();
    if ui.checkbox(&mut on, tr(label)).changed()
        && let Err(e) = settings.set(id, SettingValue::Bool(on))
    {
        log::warn!("{e}");
    }
}

fn choice(ui: &mut Ui, settings: &mut Settings, id: &str, options: &[&str]) {
    let current = settings.get_str(id).unwrap_or_default().to_owned();
    for &option in options {
        let chosen = current == option;
        let label = tr(&format!("{id}.{option}"));
        let response = ui.selectable_label(chosen, label);
        crate::a11y::node::edit(&response, |n| n.set_selected(chosen));
        if response.clicked()
            && let Err(e) = settings.set(id, SettingValue::Choice(option.to_owned()))
        {
            log::warn!("{e}");
        }
    }
}

/// The options of an operation, in its bar.
pub fn choices(ui: &mut Ui, settings: &mut Settings, op: Op) {
    ui.separator();
    match op {
        Op::Corner => choice(
            ui,
            settings,
            "sketch.corner.trim",
            &["all", "first", "none"],
        ),
        Op::Chamfer => choice(
            ui,
            settings,
            "sketch.chamfer.mode",
            &["length_angle", "two_lengths"],
        ),
        Op::Trim => flag(ui, settings, "sketch.trim.both", "sketch.option.trim_both"),
        Op::QuickTrim => flag(ui, settings, "sketch.quick_trim.keep", "sketch.option.keep"),
        Op::Offset => flag(
            ui,
            settings,
            "sketch.offset.both",
            "sketch.option.both_sides",
        ),
        Op::Mirror => flag(
            ui,
            settings,
            "sketch.mirror.symmetry",
            "sketch.option.symmetry",
        ),
        Op::Translate | Op::Rotate | Op::Scale => {
            flag(
                ui,
                settings,
                "sketch.transform.duplicate",
                "sketch.option.duplicate",
            );
        }
        Op::Break | Op::Extend | Op::Symmetry => {}
    }
}

/// The alternatives of a dimension under way, on a right click.
pub fn constraint_menu(cx: &mut Ctx, response: &Response) {
    let Some(k) = cx.state.sketch.as_deref() else {
        return;
    };
    let Some(Mode::Constrain(tool)) = &k.extra.mode else {
        return;
    };
    let round = tool.picks.iter().any(|&p| {
        k.model
            .sketch
            .entity(p)
            .is_ok_and(|e| matches!(e.geometry, Geometry::Circle { .. } | Geometry::Arc { .. }))
    });
    let measures: &[Measure] = if round && tool.picks.len() == 1 {
        &[Measure::Radius, Measure::Diameter]
    } else {
        &[Measure::Auto, Measure::Horizontal, Measure::Vertical]
    };
    let (current, reference) = (tool.measure, tool.reference);
    response.context_menu(|ui| {
        for &measure in measures {
            let command = format!("sketch.dim.{}", measure.id());
            let label = tr(&format!("cmd.{command}.label"));
            if ui.selectable_label(current == measure, label).clicked() {
                cx.invoke(&command);
                ui.close();
            }
        }
        ui.separator();
        let mut on = reference;
        if ui
            .checkbox(&mut on, tr("cmd.sketch.dim.reference.label"))
            .changed()
        {
            cx.invoke("sketch.dim.reference");
            ui.close();
        }
    });
}

fn editor(ctx: &egui::Context, cx: &mut Ctx) {
    let look = *cx.look;
    let Some(k) = cx.state.sketch.as_deref_mut() else {
        return;
    };
    let Some(edit) = &mut k.extra.editor else {
        return;
    };
    let mut entered = false;
    let mut closed = false;
    let id = Id::unique("sketch_dimension_field");
    let driven = k.model.notes.formulas.contains_key(&edit.id);
    Area::new(Id::unique("sketch_dimension_editor"))
        .order(Order::Foreground)
        .pivot(Align2::CENTER_CENTER)
        .fixed_pos(edit.at)
        .show(ctx, |ui| {
            look.floating_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    if driven {
                        ui.label(tr("sketch.formula_mark"));
                    }
                    let field = TextEdit::singleline(&mut edit.text)
                        .id(id)
                        .desired_width(look.s.action_width * 2.5);
                    let response = ui.add(field);
                    let value = edit.text.clone();
                    response.widget_info(|| {
                        let name = tr("sketch.editor.name");
                        let mut info = egui::WidgetInfo::labeled(egui::Role::TextInput, true, name);
                        info.current_text_value = Some(value.clone());
                        info
                    });
                    if std::mem::take(&mut edit.fresh) {
                        response.request_focus();
                        let mut state =
                            egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
                        let all = egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(edit.text.chars().count()),
                        );
                        state.cursor.set_char_range(Some(all));
                        state.store(ui.ctx(), id);
                    } else if response.lost_focus() {
                        entered = ui.input(|i| i.key_pressed(Key::Enter));
                        closed = !entered;
                    }
                });
                if let Some(error) = &edit.error {
                    ui.colored_label(look.c.sketch.conflict, error);
                }
            });
        });
    if entered {
        let args = Args::from([
            ("constraint".to_owned(), Value::from(edit.id.0)),
            ("text".to_owned(), Value::from(edit.text.clone())),
        ]);
        cx.queue.push(("sketch.set_dimension".to_owned(), args));
    } else if closed {
        k.extra.editor = None;
    }
}

fn offer(ctx: &egui::Context, cx: &mut Ctx) {
    if cx
        .state
        .sketch
        .as_deref()
        .is_none_or(|k| k.extra.offer.is_none())
    {
        return;
    }
    let look = *cx.look;
    let mut answer = None;
    let modal = Modal::new(Id::unique("sketch_over_constrained")).show(ctx, |ui| {
        ui.set_width(look.s.dialog_width);
        ui.label(tr("sketch.offer.question"));
        ui.add_space(look.s.margin);
        ui.horizontal(|ui| {
            for id in ["reference", "add", "cancel"] {
                let command = format!("sketch.offer.{id}");
                if ui.button(tr(&format!("cmd.{command}.label"))).clicked() {
                    answer = Some(command);
                }
            }
        });
    });
    if modal.should_close() {
        answer.get_or_insert_with(|| "sketch.offer.cancel".to_owned());
    }
    if let Some(command) = answer {
        cx.invoke(&command);
    }
}

fn dialog(ctx: &egui::Context, cx: &mut Ctx) {
    let Some(k) = cx.state.sketch.as_deref_mut() else {
        return;
    };
    let Some(ticked) = &mut k.extra.dialog else {
        return;
    };
    let picks = &k.extra.order;
    let sketch = &k.model.sketch;
    let mut open = true;
    let mut accepted = false;
    let mut cancelled = false;
    Window::new(tr("sketch.dialog.title"))
        .id(Id::unique("sketch_constraint_dialog"))
        .collapsible(false)
        .resizable(false)
        .open(&mut open)
        .anchor(Align2::RIGHT_CENTER, Vec2::new(-24.0, 0.0))
        .show(ctx, |ui| {
            for geo in Geo::ALL {
                let held = !picks.is_empty() && present(sketch, picks, geo);
                let usable = !picks.is_empty() && applies(sketch, picks, geo) && !held;
                if !usable {
                    ticked.remove(&geo);
                }
                let mut on = held || ticked.contains(&geo);
                let checkbox = egui::Checkbox::new(&mut on, tr(&geo.label()));
                if ui.add_enabled(usable, checkbox).changed() {
                    if on {
                        ticked.insert(geo);
                    } else {
                        ticked.remove(&geo);
                    }
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                let ok = egui::Button::new(tr("ui.ok"));
                accepted = ui.add_enabled(!ticked.is_empty(), ok).clicked();
                cancelled = ui.button(tr("ui.cancel")).clicked();
            });
        });
    if accepted {
        let kinds: Vec<&str> = ticked.iter().map(|g| g.id()).collect();
        let args = Args::from([("kinds".to_owned(), Value::from(kinds))]);
        cx.queue.push(("sketch.constrain".to_owned(), args));
    }
    if accepted || cancelled || !open {
        k.extra.dialog = None;
    }
}

fn analysis(ctx: &egui::Context, cx: &mut Ctx) {
    let tol = tolerance(cx.state);
    let look = *cx.look;
    let Some(k) = cx.state.sketch.as_deref_mut() else {
        return;
    };
    if !k.extra.analysis {
        return;
    }
    let found = rows(&k.model, &tol);
    let mut open = true;
    let mut chosen = None;
    Window::new(tr("sketch.analysis.title"))
        .id(Id::unique("sketch_analysis"))
        .collapsible(false)
        .default_width(look.s.dialog_width * 0.7)
        .open(&mut open)
        .anchor(Align2::RIGHT_TOP, Vec2::new(-24.0, 96.0))
        .show(ctx, |ui| {
            if found.is_empty() {
                ui.label(tr("sketch.analysis.none"));
            }
            egui::ScrollArea::vertical()
                .max_height(240.0)
                .show(ui, |ui| {
                    for (at, row) in found.iter().enumerate() {
                        if ui.selectable_label(false, &row.text).clicked() {
                            chosen = Some(at);
                        }
                    }
                });
        });
    if !open {
        k.extra.analysis = false;
    }
    if let Some(row) = chosen {
        let args = Args::from([("row".to_owned(), Value::from(row))]);
        cx.queue.push(("sketch.analysis.select".to_owned(), args));
    }
}

/// Whichever of the windows are open.
pub fn show(ctx: &egui::Context, cx: &mut Ctx) {
    if cx.state.sketch.is_none() {
        return;
    }
    editor(ctx, cx);
    dialog(ctx, cx);
    analysis(ctx, cx);
    offer(ctx, cx);
}
