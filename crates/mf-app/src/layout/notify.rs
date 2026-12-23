//! Messages in the corner that neither block nor steal the focus.

use egui::{Align2, Area, Id, Order, Vec2};

use super::Ctx;
use crate::icons;
use crate::strings::tr;

/// Messages shown at once; older ones make room.
const SHOWN: usize = 4;

pub struct Notice {
    pub text: String,
    pub error: bool,
    /// When it first appeared.
    born: Option<f64>,
}

impl Notice {
    pub fn push(list: &mut Vec<Notice>, text: String, error: bool) {
        list.retain(|n| n.text != text);
        list.push(Notice {
            text,
            error,
            born: None,
        });
        if list.len() > SHOWN {
            list.remove(0);
        }
    }
}

pub fn show(ctx: &egui::Context, cx: &mut Ctx) {
    let look = *cx.look;
    let lifetime = cx
        .state
        .config
        .settings
        .get_int("ui.notification_seconds")
        .unwrap_or(1) as f64;
    let now = ctx.input(|i| i.time);
    cx.state.notices.retain_mut(|n| {
        let born = *n.born.get_or_insert(now);
        now - born < lifetime
    });
    let Some(next) = cx
        .state
        .notices
        .iter()
        .filter_map(|n| n.born)
        .map(|born| born + lifetime - now)
        .reduce(f64::min)
    else {
        return;
    };
    ctx.request_repaint_after(std::time::Duration::from_secs_f64(next.max(0.05)));
    let mut dismissed = None;
    // Above the action bar where the two would otherwise cover each other.
    let screen = ctx.content_rect();
    // To the left of an open feature panel, so as never to cover its buttons.
    let panel = ctx.memory(|m| m.area_rect(Id::unique("feature_panel")));
    let beside = panel
        .filter(|_| cx.state.panel.is_some())
        // Only when the messages would reach it, and have room beside it.
        .filter(|p| p.right() > screen.right() - look.s.margin * 2.0 - look.s.panel_width)
        .filter(|p| p.left() - look.s.margin * 2.0 - look.s.panel_width > screen.left())
        .map_or(0.0, |p| screen.right() - p.left());
    let left = screen.right() - beside - look.s.margin * 2.0 - look.s.panel_width;
    let bar = ctx.memory(|m| m.area_rect(Id::unique("action_bar")));
    let below = match bar.filter(|b| b.right() > left) {
        Some(bar) => screen.bottom() - bar.top(),
        None => look.s.statusbar,
    };
    Area::new(Id::unique("notices"))
        .order(Order::Foreground)
        .anchor(
            Align2::RIGHT_BOTTOM,
            Vec2::new(-(beside + look.s.margin), -(below + look.s.margin)),
        )
        .show(ctx, |ui| {
            for (index, notice) in cx.state.notices.iter().enumerate() {
                look.floating_frame().show(ui, |ui| {
                    ui.set_width(look.s.panel_width);
                    ui.horizontal(|ui| {
                        let color = if notice.error {
                            look.c.error
                        } else {
                            look.c.text
                        };
                        let width = ui.available_width() - look.s.button - look.s.gap;
                        ui.vertical(|ui| {
                            ui.set_width(width);
                            let text = egui::RichText::new(&notice.text).color(color);
                            let line = ui.add(egui::Label::new(text).wrap());
                            crate::a11y::node::announce(&line);
                        });
                        let label = tr("ui.dismiss");
                        if icons::button(ui, &look, "close", &label, &label).clicked() {
                            dismissed = Some(index);
                        }
                    });
                });
            }
        });
    if let Some(index) = dismissed {
        cx.state.notices.remove(index);
    }
}
