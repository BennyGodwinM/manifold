//! Camera commands. They queue a request that the viewport carries out.

use mf_cmd::{CommandError, SettingValue};
use mf_render::StandardView;

use super::{Registry, add, set, set_flag};
use crate::viewport::view::Request;

pub fn register(r: &mut Registry) -> Result<(), CommandError> {
    add(
        r,
        (
            "view.fit_all",
            "Fit All",
            "Fit the model in the view",
            "fit_all",
        ),
        |s, _| {
            s.view.request(Request::FitAll);
            Ok(())
        },
    )?;
    for (row, view) in [
        (
            ("view.front", "Front", "Front view", "view_front"),
            StandardView::Front,
        ),
        (
            ("view.back", "Back", "Back view", "view_back"),
            StandardView::Back,
        ),
        (
            ("view.left", "Left", "Left view", "view_left"),
            StandardView::Left,
        ),
        (
            ("view.right", "Right", "Right view", "view_right"),
            StandardView::Right,
        ),
        (
            ("view.top", "Top", "Top view", "view_top"),
            StandardView::Top,
        ),
        (
            ("view.bottom", "Bottom", "Bottom view", "view_bottom"),
            StandardView::Bottom,
        ),
        (
            ("view.iso", "Isometric", "Isometric view", "view_iso"),
            StandardView::Isometric,
        ),
    ] {
        add(r, row, move |s, _| {
            s.view.request(Request::Standard(view));
            Ok(())
        })?;
    }
    add(
        r,
        (
            "view.toggle_projection",
            "Projection",
            "Switch between parallel and perspective",
            "view_iso",
        ),
        |s, _| {
            let next = match s.config.settings.get_str("view.projection") {
                Some("parallel") => "perspective",
                _ => "parallel",
            };
            set(s, "view.projection", SettingValue::Choice(next.to_owned()))
        },
    )?;
    add(
        r,
        (
            "view.toggle_stats",
            "Statistics",
            "Show or hide frame statistics",
            "measure",
        ),
        |s, _| set_flag(s, "view.stats_overlay"),
    )
}
