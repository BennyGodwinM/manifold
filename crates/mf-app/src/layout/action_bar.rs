//! The floating action bar, built from the layout data and the registry.

use egui::text::LayoutJob;
use egui::{
    Align, Align2, Area, Id, Order, Pos2, Rect, Role, Sense, TextFormat, Ui, Vec2, WidgetInfo,
};
use mf_cmd::{Section, SettingValue, Workbench};

use super::{Ctx, available};
use crate::a11y::{Group, Region, node};
use crate::commands::parts::PLANNED;
use crate::commands::sketch::tool_command;
use crate::defaults::{SKETCHER, sketcher_bench};
use crate::icons;
use crate::strings::tr;
use crate::theme::Look;

/// Draw the bar docked at the bottom centre; returns the space it covers.
pub fn show(ctx: &egui::Context, cx: &mut Ctx, viewport: Rect) -> Option<Rect> {
    if !cx.state.flag("action_bar.visible") {
        return None;
    }
    let mut bench = match cx.state.config.layout.workbench(&cx.state.workbench) {
        Some(found) => found.clone(),
        None if cx.state.workbench == SKETCHER => sketcher_bench(),
        None => return None,
    };
    let planned = cx
        .state
        .config
        .settings
        .get_bool("ui.show_planned_commands");
    if planned.unwrap_or(false) {
        add_planned(&mut bench);
    }
    let look = *cx.look;
    let viewport = beside_panel(ctx, &look, viewport);
    let area = Area::new(Id::unique("action_bar"))
        .order(Order::Middle)
        .pivot(Align2::CENTER_BOTTOM)
        .fixed_pos(viewport.center_bottom() - Vec2::new(0.0, look.s.margin))
        .show(ctx, |ui| {
            look.floating_frame().show(ui, |ui| {
                let available = viewport.width() - 2.0 * (look.s.margin + look.s.gap);
                let toolbar = ui.unique_id();
                ui.ctx().accesskit_node_builder(toolbar, |n| {
                    n.set_role(Role::Toolbar);
                    n.set_label(tr("ui.a11y.action_bar"));
                });
                body(ui, cx, &bench, available);
            });
        });
    Some(area.response.rect)
}

/// The part of the viewport the bar may centre itself in: left of the feature
/// panel if the two would otherwise overlap, as happens at large scales.
fn beside_panel(ctx: &egui::Context, look: &Look, mut viewport: Rect) -> Rect {
    let area = |name: &str| ctx.memory(|m| m.area_rect(Id::unique(name)));
    if let (Some(panel), Some(bar)) = (area("feature_panel"), area("action_bar"))
        && ctx.memory(|m| {
            let layer = egui::LayerId::new(Order::Middle, Id::unique("feature_panel"));
            m.areas().visible_last_frame(&layer)
        })
        && panel.bottom() > bar.top()
        && panel.left() < viewport.center().x + bar.width() / 2.0 + look.s.margin
    {
        viewport.max.x = panel.left();
    }
    viewport
}

/// Puts the commands that do not exist yet after the working ones.
fn add_planned(bench: &mut Workbench) {
    for &(workbench, section, label, (id, ..)) in PLANNED {
        if workbench != bench.id {
            continue;
        }
        match bench.sections.iter_mut().find(|s| s.id == section) {
            Some(found) => found.commands.push(id.to_owned()),
            None => {
                crate::strings::register(&format!("section.{workbench}.{section}"), label);
                bench.sections.push(Section::new(section, label, &[id]));
            }
        }
    }
}

fn body(ui: &mut Ui, cx: &mut Ctx, bench: &Workbench, available: f32) {
    let look = *cx.look;
    let collapsed = cx
        .state
        .config
        .settings
        .get_bool("action_bar.collapsed")
        .unwrap_or(false);
    let wanted = cx.state.sections.get(&bench.id);
    let section = bench
        .sections
        .iter()
        .find(|s| Some(&s.id) == wanted)
        .or_else(|| bench.sections.first());

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = look.s.gap / 2.0;
        for tab in &bench.sections {
            let active = !collapsed && section.is_some_and(|s| s.id == tab.id);
            let response =
                ui.selectable_label(active, tr(&format!("section.{}.{}", bench.id, tab.id)));
            node::tab(&response, active);
            let focus = &mut cx.state.focus;
            focus.region(Region::ActionBar, response.id);
            focus.member(Group::Sections, response.id);
            if section.is_some_and(|s| s.id == tab.id) {
                focus.current(Group::Sections, response.id);
            }
            if active {
                // A cue besides the fill.
                let under = response.rect.x_range();
                let stroke = egui::Stroke::new(look.s.line * 2.0, look.c.accent);
                ui.painter().hline(under, response.rect.bottom(), stroke);
            }
            if response.clicked() {
                cx.state.sections.insert(bench.id.clone(), tab.id.clone());
                set_collapsed(cx, false);
            }
        }
        let (icon, hint) = if collapsed {
            ("chevron_up", tr("ui.action_bar.expand"))
        } else {
            ("chevron_down", tr("ui.action_bar.collapse"))
        };
        let toggle = icons::button(ui, &look, icon, &hint, &hint);
        node::edit(&toggle, |n| n.set_expanded(!collapsed));
        cx.state.focus.region(Region::ActionBar, toggle.id);
        cx.state.focus.member(Group::Sections, toggle.id);
        if toggle.clicked() {
            set_collapsed(cx, !collapsed);
        }
    });
    let Some(section) = section.filter(|_| !collapsed) else {
        return;
    };
    ui.separator();
    // Wrap into several rows when the window is narrow.
    let fit = (available / look.s.action_width).floor().max(1.0) as usize;
    cx.state.focus.per_row(fit);
    for row in section.commands.chunks(fit) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for command in row {
                button(ui, cx, command);
            }
        });
    }
}

fn set_collapsed(cx: &mut Ctx, value: bool) {
    let result = cx
        .state
        .config
        .settings
        .set("action_bar.collapsed", SettingValue::Bool(value));
    if let Err(e) = result {
        log::warn!("{e}");
    }
}

/// One icon with its caption underneath.
fn button(ui: &mut Ui, cx: &mut Ctx, command: &str) {
    let Some(meta) = cx.registry.meta(command) else {
        return;
    };
    let look = *cx.look;
    let s = look.s;
    let enabled = cx.registry.enabled(command, cx.state) && available(cx.state, command);
    let ink = if enabled {
        look.c.text
    } else {
        look.c.text_dim.gamma_multiply(0.6)
    };
    let (lines, size) = super::caption::lines(
        &meta.label,
        s.action_width - s.line,
        s.text_small,
        s.text_caption_min,
        |text, size| {
            let galley = ui
                .painter()
                .layout_no_wrap(text.to_owned(), look.font(size), ink);
            galley.size().x
        },
    );
    let mut job =
        LayoutJob::single_section(lines.join("\n"), TextFormat::simple(look.font(size), ink));
    job.halign = Align::Center;
    let caption = ui.painter().layout_job(job);
    let height = s.action_icon + s.gap * 2.0 + s.text_small * 2.6;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(s.action_width, height), sense);
    let active = command == format!("workbench.{}", cx.state.workbench)
        || (command == "tools.record_macro" && cx.state.recording.is_some())
        || cx.state.sketch.as_ref().is_some_and(|k| {
            let tool = k.tool.as_ref();
            (command == "sketch.construction" && k.construction)
                || (command == "sketch.tangent_arc" && tool.is_some_and(|t| t.tangent_arc))
                || tool.is_some_and(|t| command == tool_command(t.tool))
        });
    if active {
        ui.painter().rect(
            rect,
            look.radius(),
            look.c.selection,
            egui::Stroke::new(look.s.line, look.c.accent),
            egui::StrokeKind::Inside,
        );
    } else if enabled && response.hovered() {
        ui.painter().rect_filled(rect, look.radius(), look.c.hover);
    }
    let icon = Rect::from_center_size(
        Pos2::new(rect.center().x, rect.top() + s.gap + s.action_icon / 2.0),
        Vec2::splat(s.action_icon),
    );
    let line = if enabled { look.c.icon } else { ink };
    let accent = if enabled { look.c.accent } else { ink };
    icons::draw(ui.painter(), icon, &meta.icon, line, accent, s.icon_stroke);
    ui.painter().galley(
        Pos2::new(rect.center().x, icon.bottom() + s.gap / 2.0),
        caption,
        ink,
    );
    let label = meta.label.clone();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label.clone()));
    let tooltip = cx.tooltip(command);
    node::edit(&response, |n| {
        n.set_description(tooltip.as_str());
        if active {
            n.set_selected(true);
        }
    });
    if enabled {
        let focus = &mut cx.state.focus;
        focus.region(Region::ActionBar, response.id);
        focus.entry(Region::ActionBar, response.id);
        focus.member(Group::Actions, response.id);
    }
    if response.double_clicked() && command.starts_with("sketch.tool.") {
        // Stay with the tool until Escape.
        let args = mf_cmd::Args::from([("repeat".to_owned(), true.into())]);
        cx.queue.push((command.to_owned(), args));
    } else if response.clicked() {
        cx.invoke(command);
    }
    response.on_hover_text(tooltip);
}
