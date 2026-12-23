//! Mass properties of the measured node, in the document's units.

use egui::{Align2, Grid, Window};
use mf_cmd::Args;
use mf_doc::{NodeId, Units};
use serde_json::Value;

use super::Ctx;
use crate::doc::node_name;
use crate::doc::units::power;
use crate::strings::{tr, tr_args};

/// Relative size below which an inertia term is rounding noise.
const NOISE: f64 = 1e-12;

/// Millimetre values.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Properties {
    pub node: Option<NodeId>,
    /// Document state the values were measured from.
    epoch: u64,
    pub volume: f64,
    pub area: f64,
    pub centroid: [f64; 3],
    pub inertia: [[f64; 3]; 3],
    /// Measured is the body as it is after the node, not the node alone.
    pub cumulative: bool,
}

impl Properties {
    /// From the data of `measure.mass_properties`.
    pub fn measured(node: NodeId, epoch: u64, data: &Value) -> Self {
        let number = |v: &Value| v.as_f64().unwrap_or(f64::NAN);
        let three = |v: &Value| [number(&v[0]), number(&v[1]), number(&v[2])];
        Self {
            node: Some(node),
            epoch,
            volume: number(&data["volume"]),
            area: number(&data["area"]),
            centroid: three(&data["centroid"]),
            inertia: [0, 1, 2].map(|i| three(&data["inertia"][i])),
            cumulative: data["cumulative"].as_bool().unwrap_or(false),
        }
    }

    /// `(label key, shown value)` of every line.
    pub fn lines(&self, units: Units) -> Vec<(&'static str, String)> {
        let point = self.centroid.map(|c| power(units, c, 1)).join(", ");
        let mut lines = vec![
            ("ui.props.volume", power(units, self.volume, 3)),
            ("ui.props.area", power(units, self.area, 2)),
            ("ui.props.centroid", point),
        ];
        let inertia = [
            ("ui.props.ixx", self.inertia[0][0]),
            ("ui.props.iyy", self.inertia[1][1]),
            ("ui.props.izz", self.inertia[2][2]),
            ("ui.props.ixy", self.inertia[0][1]),
            ("ui.props.ixz", self.inertia[0][2]),
            ("ui.props.iyz", self.inertia[1][2]),
        ];
        // Products of inertia that are rounding noise read as zero.
        let largest = (0..3).map(|i| self.inertia[i][i].abs()).fold(0.0, f64::max);
        let clean = |v: f64| {
            if v.abs() <= largest * NOISE { 0.0 } else { v }
        };
        lines.extend(inertia.map(|(k, v)| (k, power(units, clean(v), 5))));
        lines
    }
}

pub fn show(ctx: &egui::Context, cx: &mut Ctx) {
    let Some(props) = cx.state.properties else {
        return;
    };
    let look = *cx.look;
    let Some(node) = props.node else { return };
    // Values of an older state are measured again, once no preview is open.
    if props.epoch != cx.state.epoch && cx.state.panel.is_none() {
        let args = Args::from([("node".to_owned(), Value::from(node.0))]);
        cx.queue.push(("measure.mass_properties".to_owned(), args));
    }
    let name = node_name(&cx.state.session, node);
    let mut open = true;
    let mut open_wanted = true;
    Window::new(tr_args("ui.props.title", &[("name", &name)]))
        .id(egui::Id::unique("properties"))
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
            if props.cumulative {
                ui.label(tr_args("ui.props.cumulative", &[("name", &name)]));
            }
            Grid::new("mass")
                .num_columns(2)
                .striped(true)
                .show(ui, |ui| {
                    for (key, value) in props.lines(cx.state.units()) {
                        ui.label(tr(key));
                        ui.label(value);
                        ui.end_row();
                    }
                });
            ui.label(egui::RichText::new(tr("ui.props.note")).color(look.c.text_dim));
            let button = ui.button(tr("ui.close"));
            cx.state
                .focus
                .initial(crate::a11y::Overlay::Properties, &button);
            cx.state.focus.region(crate::a11y::Region::Panel, button.id);
            open_wanted = !button.clicked();
        });
    let id = egui::Id::unique("properties");
    let title = tr_args("ui.props.title", &[("name", &name)]);
    crate::a11y::node::title_bar(ctx, &mut cx.state.focus, id, &title, look.s.button);
    if !open || !open_wanted {
        cx.invoke("app.close_properties");
    }
}
