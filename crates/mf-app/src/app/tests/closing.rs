//! The window's close button: unsaved work is asked about, as on Quit.

use egui::{ViewportCommand, ViewportEvent, ViewportId};

use super::*;
use crate::layout::dialogs::Confirm;

/// One frame in which the close button was pressed; the commands sent to the
/// window.
fn close_button(h: &mut Harness) -> Vec<ViewportCommand> {
    h.time += 0.05;
    let mut input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1600.0, 900.0))),
        time: Some(h.time),
        ..Default::default()
    };
    let viewport = input.viewports.entry(ViewportId::ROOT).or_default();
    viewport.events.push(ViewportEvent::Close);
    let app = &mut h.app;
    let mut output = h.ctx.run_ui(input, |ui| app.draw(ui, None));
    output.textures_delta.clear();
    let mut viewports = output.viewport_output;
    let root = viewports.remove(&ViewportId::ROOT);
    root.map(|v| v.commands).unwrap_or_default()
}

#[test]
fn closing_the_window_asks_about_unsaved_documents() {
    let mut h = Harness::new();
    let commands = close_button(&mut h);
    assert!(commands.contains(&ViewportCommand::CancelClose));
    h.settle();
    assert!(matches!(h.app.state.confirm, Some(Confirm::Close(_))));
    for button in ["Save", "Discard", "Cancel"] {
        assert!(h.find(button).is_some(), "no '{button}' button");
    }

    h.click_on("Cancel");
    assert!(h.app.state.confirm.is_none() && !h.app.closed);
    assert_eq!(h.app.state.session.documents().count(), 1);

    assert!(close_button(&mut h).contains(&ViewportCommand::CancelClose));
    h.settle();
    h.click_on("Discard");
    assert!(h.app.closed, "nothing left to ask");
}

#[test]
fn closing_the_window_without_changes_is_not_held_up() {
    let mut h = Harness::empty();
    h.run("doc.new_part", serde_json::json!({}));
    let commands = close_button(&mut h);
    assert!(!commands.contains(&ViewportCommand::CancelClose));
    assert!(h.app.state.confirm.is_none());
}
