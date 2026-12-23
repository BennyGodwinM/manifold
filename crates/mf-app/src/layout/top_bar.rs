//! Top bar (compass, title, search, buttons) and the document tabs.

use std::f32::consts::{FRAC_PI_2, TAU};

use egui::{
    Align, Align2, Area, Id, Key, Layout, Order, Popup, Pos2, Rect, Response, Sense, Shape, Stroke,
    TextEdit, Ui, UiBuilder, Vec2,
};

use mf_cmd::Args;
use serde_json::Value;

use super::Ctx;
use crate::a11y::{Group, Region, node};
use crate::branding::PRODUCT;
use crate::doc::{self, recent};
use crate::icons;
use crate::strings::tr;
use crate::theme::Look;

#[derive(Default)]
pub struct Search {
    text: String,
    highlighted: usize,
    open: bool,
}

impl Search {
    /// The id of the search field, so that a command can focus it.
    pub fn id() -> Id {
        Id::unique("command_search")
    }
}

pub fn top(ui: &mut Ui, cx: &mut Ctx, search: &mut Search) {
    let look = *cx.look;
    let bar = ui.max_rect();
    let width = look.s.search.min(bar.width() / 3.0);
    let field = Rect::from_center_size(bar.center(), Vec2::new(width, look.s.button));
    let left = Rect::from_min_max(bar.min, Pos2::new(field.left() - look.s.gap, bar.bottom()));
    let right = Rect::from_min_max(Pos2::new(field.right() + look.s.gap, bar.top()), bar.max);

    let builder = UiBuilder::new()
        .max_rect(left)
        .layout(Layout::left_to_right(Align::Center));
    ui.scope_builder(builder, |ui| {
        compass(ui, cx);
        let title = title(cx.state);
        let text = egui::RichText::new(title).size(look.s.text_title).strong();
        ui.add(egui::Label::new(text).truncate());
    });
    let builder = UiBuilder::new()
        .max_rect(right)
        .layout(Layout::right_to_left(Align::Center));
    ui.scope_builder(builder, |ui| {
        for (command, icon) in [("app.help", "help"), ("app.preferences", "settings")] {
            let label = cx.registry.meta(command).map(|m| m.label.clone());
            let label = label.unwrap_or_default();
            let response = icons::button(ui, &look, icon, &label, &cx.tooltip(command));
            cx.state.focus.region(Region::TopBar, response.id);
            if response.clicked() {
                cx.invoke(command);
            }
        }
    });
    search_field(ui, cx, search, field);
    ui.painter()
        .hline(bar.x_range(), bar.bottom(), look.border());
}

/// The product and the active document, marked while unsaved.
pub fn title(state: &crate::state::AppState) -> String {
    match state.session.active() {
        Some(open) => format!("{PRODUCT} | {}", doc::marked_title(open)),
        None => PRODUCT.to_owned(),
    }
}

/// The round four-quadrant button that lists the workbenches.
fn compass(ui: &mut Ui, cx: &mut Ctx) {
    let look = *cx.look;
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(look.s.compass), Sense::click());
    paint_compass(ui, &look, rect, &response);
    node::button(&response, &tr("ui.compass"));
    node::menu_button(&mut cx.state.focus, &response);
    cx.state.focus.region(Region::TopBar, response.id);
    Popup::menu(&response).show(|ui| {
        ui.label(egui::RichText::new(tr("ui.workbenches")).color(look.c.text_dim));
        let workbenches = cx.state.config.layout.workbenches.iter();
        for bench in workbenches.filter(|b| b.id != crate::defaults::SKETCHER) {
            let active = bench.id == cx.state.workbench;
            let entry = ui.selectable_label(active, tr(&format!("bench.{}", bench.id)));
            node::edit(&entry, |n| n.set_selected(active));
            cx.state.focus.menu_entry(&entry);
            if entry.clicked() {
                cx.queue
                    .push((format!("workbench.{}", bench.id), Default::default()));
                ui.close();
            }
        }
        ui.separator();
        document_entries(ui, cx);
    });
    response.on_hover_text(tr("ui.compass"));
}

/// New, open and the recent files.
fn document_entries(ui: &mut Ui, cx: &mut Ctx) {
    for id in ["doc.new_part", "doc.new_product", "doc.open"] {
        if let Some(meta) = cx.registry.meta(id) {
            let entry = ui.button(&meta.label);
            cx.state.focus.menu_entry(&entry);
            if entry.clicked() {
                cx.invoke(id);
                ui.close();
            }
        }
    }
    let recent = recent::list(&cx.state.config.settings);
    if recent.is_empty() {
        return;
    }
    ui.separator();
    ui.label(egui::RichText::new(tr("ui.recent_files")).color(cx.look.c.text_dim));
    for path in recent {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let shown = path.display().to_string();
        if ui.button(name).on_hover_text(&shown).clicked() {
            let args = Args::from([("path".to_owned(), Value::from(shown))]);
            cx.queue.push(("doc.open".to_owned(), args));
            ui.close();
        }
    }
}

fn paint_compass(ui: &Ui, look: &Look, rect: Rect, response: &Response) {
    let center = rect.center();
    let radius = rect.width() / 2.0;
    let painter = ui.painter();
    for quadrant in 0..4u8 {
        let start = FRAC_PI_2 * f32::from(quadrant) - FRAC_PI_2 / 2.0;
        let mut points = vec![center];
        points.extend((0..=8u8).map(|i| {
            let a = start + TAU / 4.0 * f32::from(i) / 8.0;
            center + radius * Vec2::angled(a)
        }));
        let color = look.c.compass[usize::from(quadrant % 2)];
        let gap = Stroke::new(look.s.line * 2.0, look.c.panel);
        painter.add(Shape::convex_polygon(points, color, gap));
    }
    painter.circle(center, radius / 3.0, look.c.panel, look.border());
    if response.hovered() {
        painter.circle_stroke(center, radius, Stroke::new(look.s.line * 2.0, look.c.text));
    }
}

/// Centred command search with a result list below it.
fn search_field(ui: &mut Ui, cx: &mut Ctx, search: &mut Search, rect: Rect) {
    let look = *cx.look;
    let pad = look.s.gap;
    let edit = TextEdit::singleline(&mut search.text)
        .hint_text(tr("ui.search.hint"))
        .id(Search::id())
        .align(Align2::LEFT_CENTER)
        .margin(egui::Margin {
            left: (look.s.icon + pad).round() as i8,
            right: pad.round() as i8,
            top: 0,
            bottom: 0,
        });
    let response = ui.put(rect, edit);
    node::edit(&response, |n| n.set_label(tr("ui.search.hint")));
    cx.state.focus.region(Region::TopBar, response.id);
    cx.state.focus.entry(Region::TopBar, response.id);
    let icon = Rect::from_center_size(
        Pos2::new(rect.left() + pad + look.s.icon / 2.0, rect.center().y),
        Vec2::splat(look.s.icon * 0.8),
    );
    let dim = look.c.text_dim;
    icons::draw(
        ui.painter(),
        icon,
        "search",
        dim,
        look.c.accent,
        look.s.icon_stroke,
    );

    if response.changed() {
        search.highlighted = 0;
        search.open = true;
    }
    if response.gained_focus() {
        search.open = true;
    }
    let limit = cx
        .state
        .config
        .settings
        .get_int("search.results")
        .unwrap_or(1);
    let planned = cx
        .state
        .config
        .settings
        .get_bool("ui.show_planned_commands")
        .unwrap_or(false);
    let hits: Vec<(String, String)> = cx
        .registry
        .search(&search.text)
        .into_iter()
        .filter(|m| planned || cx.registry.enabled(&m.id, cx.state))
        .filter(|m| crate::commands::listed(cx.state, &m.id))
        .take(usize::try_from(limit).unwrap_or(1))
        .map(|m| (m.id.clone(), m.label.clone()))
        .collect();
    let (up, down, enter, escape) = ui.input(|i| {
        (
            i.key_pressed(Key::ArrowUp),
            i.key_pressed(Key::ArrowDown),
            i.key_pressed(Key::Enter),
            i.key_pressed(Key::Escape),
        )
    });
    let mut chosen = None;
    if response.has_focus() || response.lost_focus() {
        if down {
            search.highlighted += 1;
        }
        if up {
            search.highlighted = search.highlighted.saturating_sub(1);
        }
        search.highlighted = search.highlighted.min(hits.len().saturating_sub(1));
        if enter {
            chosen = hits.get(search.highlighted).map(|h| h.0.clone());
        }
    }
    if escape {
        search.open = false;
    }
    if search.open && !hits.is_empty() {
        let area = Area::new(Id::unique("search_results"))
            .order(Order::Foreground)
            .pivot(Align2::LEFT_TOP)
            .fixed_pos(rect.left_bottom() + Vec2::new(0.0, pad))
            .show(ui.ctx(), |ui| {
                look.floating_frame().show(ui, |ui| {
                    ui.set_width(rect.width() - 2.0 * pad);
                    for (index, (id, label)) in hits.iter().enumerate() {
                        let shortcut = cx.state.config.keys.shortcut(id);
                        let button = egui::Button::selectable(index == search.highlighted, label)
                            .right_text(shortcut.map(ToString::to_string).unwrap_or_default())
                            .min_size(Vec2::new(ui.available_width(), look.s.button));
                        let hit = ui.add(button);
                        let selected = index == search.highlighted;
                        node::edit(&hit, |n| {
                            n.set_label(label.as_str());
                            n.set_selected(selected);
                        });
                        if hit.clicked() {
                            chosen = Some(id.clone());
                        }
                    }
                });
            });
        if area.response.clicked_elsewhere() && response.clicked_elsewhere() {
            search.open = false;
        }
    }
    cx.state.focus.search_open = search.open && !hits.is_empty() && response.has_focus();
    if let Some(id) = chosen {
        cx.invoke(&id);
        *search = Search::default();
        response.surrender_focus();
    }
}

/// Document tabs with a "+" button.
pub fn tabs(ui: &mut Ui, cx: &mut Ctx) {
    let look = *cx.look;
    let bar = ui.max_rect();
    let active = cx.state.session.active().map(|d| d.id());
    let tabs: Vec<(u64, bool, String)> = cx
        .state
        .session
        .documents()
        .map(|d| (d.id().0, Some(d.id()) == active, doc::marked_title(d)))
        .collect();
    let document = |id: u64| Args::from([("doc".to_owned(), Value::from(id))]);
    ui.horizontal_centered(|ui| {
        for (id, active, name) in tabs {
            let response = ui.selectable_label(active, name);
            node::tab(&response, active);
            let focus = &mut cx.state.focus;
            focus.region(Region::TopBar, response.id);
            focus.member(Group::DocumentTabs, response.id);
            if active {
                let under = response.rect.x_range();
                let stroke = Stroke::new(look.s.line * 2.0, look.c.accent);
                ui.painter()
                    .hline(under, bar.bottom() - look.s.line, stroke);
            }
            if response.clicked() && !active {
                cx.queue.push(("doc.activate".to_owned(), document(id)));
            }
            let mut close = response.middle_clicked();
            node::context_menu(ui, &mut cx.state.focus, &response, |ui, focus| {
                let entry = ui.button(tr("ui.tab.close"));
                focus.menu_entry(&entry);
                if entry.clicked() {
                    close = true;
                    ui.close();
                }
            });
            if close {
                cx.queue.push(("doc.close".to_owned(), document(id)));
            }
        }
        let label = tr("ui.tab.new");
        let plus = icons::button(ui, &look, "plus", &label, &label);
        node::menu_button(&mut cx.state.focus, &plus);
        cx.state.focus.region(Region::TopBar, plus.id);
        cx.state.focus.member(Group::DocumentTabs, plus.id);
        Popup::menu(&plus).show(|ui| {
            for id in ["doc.new_part", "doc.new_product"] {
                if let Some(meta) = cx.registry.meta(id) {
                    let entry = ui.button(&meta.label);
                    cx.state.focus.menu_entry(&entry);
                    if entry.clicked() {
                        cx.invoke(id);
                        ui.close();
                    }
                }
            }
        });
    });
}
