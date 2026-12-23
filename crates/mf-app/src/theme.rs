//! Colours and sizes read from the settings, and their application to egui.

use egui::{Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle};
use mf_cmd::Settings;

use crate::defaults::color_id;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Colors {
    pub background: Color32,
    pub viewport_background: Color32,
    pub panel: Color32,
    pub raised: Color32,
    pub hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub accent: Color32,
    pub selection: Color32,
    pub icon: Color32,
    pub error: Color32,
    pub shadow: Color32,
    pub focus: Color32,
    pub axis: [Color32; 3],
    pub compass: [Color32; 2],
    pub viewport_bottom: Color32,
    pub edge: Color32,
    pub select3d: Color32,
    pub hover3d: Color32,
    pub grid: Color32,
    pub grid_major: Color32,
    pub sketch: SketchColors,
}

/// Colours of the Sketcher, by the state of what is drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SketchColors {
    pub under: Color32,
    pub fixed: Color32,
    pub over: Color32,
    pub conflict: Color32,
    pub construction: Color32,
    pub selected: Color32,
    pub hover: Color32,
    pub preview: Color32,
    pub snap: Color32,
    pub guide: Color32,
    pub glyph: Color32,
    pub dimension: Color32,
    pub grid: Color32,
    pub grid_major: Color32,
    pub axis: Color32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SketchSizes {
    pub line: f32,
    pub point: f32,
    pub pick: f32,
    pub glyph: f32,
    pub dash: f32,
    pub dim_offset: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Sizes {
    pub text: f32,
    pub text_small: f32,
    pub text_caption_min: f32,
    pub text_title: f32,
    pub topbar: f32,
    pub tabbar: f32,
    pub statusbar: f32,
    pub compass: f32,
    pub search: f32,
    pub button: f32,
    pub icon: f32,
    pub icon_stroke: f32,
    pub action_width: f32,
    pub action_icon: f32,
    pub tree_row: f32,
    pub tree_indent: f32,
    pub tree_width: f32,
    pub triad: f32,
    pub triad_pick: f32,
    pub dialog_width: f32,
    pub browser_width: f32,
    pub browser_height: f32,
    pub log_width: f32,
    pub log_height: f32,
    pub radius: f32,
    pub gap: f32,
    pub margin: f32,
    pub line: f32,
    pub panel_width: f32,
    pub prefs_width: f32,
    pub prefs_height: f32,
    pub focus_ring: f32,
    pub sketch: SketchSizes,
}

/// The resolved appearance for one frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Look {
    pub dark: bool,
    pub c: Colors,
    pub s: Sizes,
}

impl Look {
    pub fn from_settings(settings: &Settings, theme: &str) -> Self {
        let color = |key: &str| {
            let [r, g, b, a] = settings
                .get_color(&color_id(theme, key))
                .unwrap_or_default();
            Color32::from_rgba_unmultiplied(r, g, b, a)
        };
        let size = |key: &str| settings.get_float(key).unwrap_or_default() as f32;
        let mut look = Self {
            dark: theme != "light",
            c: Colors {
                background: color("background"),
                viewport_background: color("viewport_background"),
                panel: color("panel"),
                raised: color("raised"),
                hover: color("hover"),
                border: color("border"),
                text: color("text"),
                text_dim: color("text_dim"),
                accent: color("accent"),
                selection: color("selection"),
                icon: color("icon"),
                error: color("error"),
                shadow: color("shadow"),
                focus: color("focus"),
                axis: [color("axis_x"), color("axis_y"), color("axis_z")],
                compass: [color("compass_a"), color("compass_b")],
                viewport_bottom: color("viewport_bottom"),
                edge: color("edge"),
                select3d: color("select3d"),
                hover3d: color("hover3d"),
                grid: color("grid"),
                grid_major: color("grid_major"),
                sketch: SketchColors {
                    under: color("sketch_under"),
                    fixed: color("sketch_fixed"),
                    over: color("sketch_over"),
                    conflict: color("sketch_conflict"),
                    construction: color("sketch_construction"),
                    selected: color("sketch_selected"),
                    hover: color("sketch_hover"),
                    preview: color("sketch_preview"),
                    snap: color("sketch_snap"),
                    guide: color("sketch_guide"),
                    glyph: color("sketch_glyph"),
                    dimension: color("sketch_dimension"),
                    grid: color("sketch_grid"),
                    grid_major: color("sketch_grid_major"),
                    axis: color("sketch_axis"),
                },
            },
            s: Sizes {
                text: size("size.text"),
                text_small: size("size.text_small"),
                text_caption_min: size("size.text_caption_min"),
                text_title: size("size.text_title"),
                topbar: size("size.topbar"),
                tabbar: size("size.tabbar"),
                statusbar: size("size.statusbar"),
                compass: size("size.compass"),
                search: size("size.search"),
                button: size("size.button"),
                icon: size("size.icon"),
                icon_stroke: size("size.icon_stroke"),
                action_width: size("size.action_width"),
                action_icon: size("size.action_icon"),
                tree_row: size("size.tree_row"),
                tree_indent: size("size.tree_indent"),
                tree_width: size("size.tree_width"),
                triad: size("size.triad"),
                triad_pick: size("size.triad_pick"),
                dialog_width: size("size.dialog_width"),
                browser_width: size("size.browser_width"),
                browser_height: size("size.browser_height"),
                log_width: size("size.log_width"),
                log_height: size("size.log_height"),
                radius: size("size.radius"),
                gap: size("size.gap"),
                margin: size("size.margin"),
                line: size("size.line"),
                panel_width: size("size.panel_width"),
                prefs_width: size("size.prefs_width"),
                prefs_height: size("size.prefs_height"),
                focus_ring: size("size.focus_ring"),
                sketch: SketchSizes {
                    line: size("size.sketch_line"),
                    point: size("size.sketch_point"),
                    pick: size("size.sketch_pick"),
                    glyph: size("size.sketch_glyph"),
                    dash: size("size.sketch_dash"),
                    dim_offset: size("size.sketch_dim_offset"),
                },
            },
        };
        if settings.get_bool("ui.high_contrast").unwrap_or_default() {
            look.c.border = color("contrast_border");
            look.c.text_dim = look.c.text;
            look.s.line = size("size.contrast_line");
            look.s.focus_ring = size("size.contrast_focus_ring");
        }
        look
    }

    pub fn font(&self, size: f32) -> FontId {
        FontId::new(size, FontFamily::Proportional)
    }

    pub fn radius(&self) -> CornerRadius {
        CornerRadius::same(self.s.radius.round() as u8)
    }

    pub fn border(&self) -> Stroke {
        Stroke::new(self.s.line, self.c.border)
    }

    /// Frame of floating bars and windows.
    pub fn floating_frame(&self) -> egui::Frame {
        egui::Frame::new()
            .fill(self.c.panel)
            .stroke(self.border())
            .corner_radius(self.radius())
            .inner_margin(self.s.gap)
            .shadow(self.shadow())
    }

    /// Frame of the docked bars.
    pub fn bar_frame(&self) -> egui::Frame {
        egui::Frame::new()
            .fill(self.c.panel)
            .inner_margin(egui::Margin::symmetric(self.s.gap.round() as i8, 0))
    }

    fn shadow(&self) -> egui::Shadow {
        egui::Shadow {
            offset: [0, (self.s.gap / 2.0) as i8],
            blur: (self.s.gap * 2.0) as u8,
            spread: 0,
            color: self.c.shadow,
        }
    }

    /// Push colours and sizes into egui's global style.
    pub fn apply(&self, ctx: &egui::Context, animate: bool) {
        ctx.set_theme(if self.dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        ctx.all_styles_mut(|style| {
            if !animate {
                style.animation_time = 0.0;
            }
            style.text_styles = [
                (TextStyle::Small, self.font(self.s.text_small)),
                (TextStyle::Body, self.font(self.s.text)),
                (TextStyle::Button, self.font(self.s.text)),
                (TextStyle::Heading, self.font(self.s.text_title)),
                (
                    TextStyle::Monospace,
                    FontId::new(self.s.text, FontFamily::Monospace),
                ),
            ]
            .into();
            style.spacing.item_spacing = egui::Vec2::splat(self.s.gap);
            style.spacing.interact_size.y = self.s.button;
            style.interaction.selectable_labels = false;
            let v = &mut style.visuals;
            *v = if self.dark {
                egui::Visuals::dark()
            } else {
                egui::Visuals::light()
            };
            v.panel_fill = self.c.panel;
            v.window_fill = self.c.panel;
            v.window_stroke = self.border();
            v.window_corner_radius = self.radius();
            v.menu_corner_radius = self.radius();
            v.window_shadow = self.shadow();
            v.popup_shadow = self.shadow();
            v.extreme_bg_color = self.c.background;
            v.faint_bg_color = self.c.raised;
            v.hyperlink_color = self.c.accent;
            v.error_fg_color = self.c.error;
            v.weak_text_color = Some(self.c.text_dim);
            v.selection.bg_fill = self.c.selection;
            v.selection.stroke = Stroke::new(self.s.line, self.c.accent);
            let text = Stroke::new(self.s.line, self.c.text);
            let w = &mut v.widgets;
            w.noninteractive.bg_fill = self.c.panel;
            w.noninteractive.weak_bg_fill = self.c.panel;
            w.noninteractive.bg_stroke = self.border();
            w.noninteractive.fg_stroke = text;
            for (widget, fill, edge) in [
                (&mut w.inactive, self.c.raised, self.c.border),
                (&mut w.hovered, self.c.hover, self.c.accent),
                (&mut w.active, self.c.selection, self.c.accent),
                (&mut w.open, self.c.hover, self.c.border),
            ] {
                widget.bg_fill = fill;
                widget.weak_bg_fill = fill;
                widget.bg_stroke = Stroke::new(self.s.line, edge);
                widget.fg_stroke = text;
                widget.corner_radius = self.radius();
            }
        });
    }
}
