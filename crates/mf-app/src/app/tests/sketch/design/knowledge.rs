//! Formulas, parameters and relations.

use super::*;

#[test]
fn a_formula_drives_the_pad_length_until_it_is_cleared() {
    let mut h = drawn_rectangle();
    new_parameter(&mut h, "Width", "80");
    pad(&mut h, "=Width/2");
    close(volume(&mut h), 60.0 * 40.0 * 40.0);
    assert_eq!(
        param(&h, "Pad.1", "length").expr.as_deref(),
        Some("Width/2")
    );
    // The formula is part of the same single step as the pad.
    undo(&mut h);
    assert!(!has(&h, "Pad.1"));
    h.key(Key::Y, Modifiers::COMMAND);
    h.wait();
    close(volume(&mut h), 60.0 * 40.0 * 40.0);

    double_click_row(&mut h, "Width = 80 mm");
    h.retype("Value or formula", "100");
    h.key(Key::Enter, Modifiers::NONE);
    h.wait();
    close(volume(&mut h), 60.0 * 40.0 * 50.0);

    double_click_row(&mut h, "Pad.1");
    let field = h.app.state.panel.as_ref().unwrap();
    let length = field.fields.iter().find(|f| f.spec.name == "length");
    assert_eq!(length.unwrap().texts, ["50"]);
    // Not focused it shows the value; focused, the formula.
    let at = h.fields.iter().find(|f| f.0 == "Length (mm)").unwrap().1;
    h.click(at);
    assert_eq!(field_value(&h, "Length (mm)"), "=Width/2");
    secondary_click(&mut h, at);
    h.click_on("Clear formula");
    h.wait();
    h.click_on("OK");
    h.wait();
    let length = param(&h, "Pad.1", "length");
    assert_eq!(length.expr, None);
    assert_eq!(length.value, mf_doc::Value::Length(50.0));

    double_click_row(&mut h, "Pad.1");
    h.retype("Length", "=Nope*2");
    h.key(Key::Enter, Modifiers::NONE);
    h.wait();
    let error = panel_error(&h).expect("refused");
    assert!(error.contains("Nope"), "{error}");
    h.click_on("OK");
    assert!(h.app.state.panel.is_some(), "OK is refused");
    h.click_on("Cancel");
    assert_eq!(param(&h, "Pad.1", "length").expr, None);
    close(volume(&mut h), 60.0 * 40.0 * 50.0);
}

fn field_value(h: &Harness, name: &str) -> String {
    let update = h.access.as_ref().unwrap();
    let node = update
        .nodes
        .iter()
        .find(|(_, n)| n.role() == egui::accesskit::Role::TextInput && n.label() == Some(name));
    node.and_then(|(_, n)| n.value())
        .unwrap_or_default()
        .to_owned()
}

fn secondary_click(h: &mut Harness, at: Pos2) {
    h.time += 1.0;
    for pressed in [true, false] {
        h.frame(vec![
            Event::PointerMoved(at),
            Event::PointerButton {
                pos: at,
                button: PointerButton::Secondary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]);
    }
    h.settle();
}

#[test]
fn parameters_and_relations_in_the_tree() {
    let mut h = drawn_rectangle();
    new_parameter(&mut h, "Width", "80");
    new_parameter(&mut h, "Height", "=Width / 2 + 10 mm");
    let labels: Vec<_> = h.app.state.tree.nodes().map(|n| n.label.clone()).collect();
    assert!(has(&h, "Width = 80 mm"), "{labels:?}");
    assert!(has(&h, "Height = Width / 2 + 10 mm"));
    assert!(has(&h, "Relations"));
    // Once under Parameters, once under Relations.
    let labels = h.app.state.tree.nodes().map(|n| n.label.clone());
    let driven = "Height = Width / 2 + 10 mm";
    assert_eq!(labels.filter(|l| l == driven).count(), 2);

    // Renaming: formulas follow.
    double_click_row(&mut h, "Width = 80 mm");
    h.retype("Name", "Breadth");
    h.key(Key::Enter, Modifiers::NONE);
    h.wait();
    assert!(has(&h, "Breadth = 80 mm"), "{}", h.app.state.prompt);
    let labels: Vec<_> = h.app.state.tree.nodes().map(|n| n.label.clone()).collect();
    assert!(has(&h, "Height = Breadth / 2 + 10mm"), "{labels:?}");

    // Deleting a parameter in use is refused.
    let row = h.find("Breadth = 80 mm").unwrap();
    h.time += 1.0;
    h.click(row);
    h.key(Key::Delete, Modifiers::NONE);
    h.wait();
    assert!(has(&h, "Breadth = 80 mm"));
    let notice = h.app.state.notices.last().expect("told why");
    assert!(notice.text.contains("Breadth"), "{}", notice.text);
    // The other one goes, and then this one can.
    assert!(!has(&h, "Height = Width / 2 + 10 mm"));
    let row = h.find("Height = Breadth / 2 + 10mm").unwrap();
    h.time += 1.0;
    h.click(row);
    h.key(Key::Delete, Modifiers::NONE);
    h.wait();
    assert!(!has(&h, "Relations"));

    h.run("view.fit_all", json!({}));
    let settings = &mut h.app.state.config.settings;
    let off = mf_cmd::SettingValue::Bool(false);
    settings.set("tree.show_parameters", off).unwrap();
    h.app.state.refresh();
    h.settle();
    assert!(!has(&h, "Breadth = 80 mm") && !has(&h, "Parameters"));
}

#[test]
fn the_formula_menu_opens_from_the_keyboard() {
    let mut h = drawn_rectangle();
    new_parameter(&mut h, "Width", "80");
    pad(&mut h, "=Width/8");
    double_click_row(&mut h, "Pad.1");
    let at = h.fields.iter().find(|f| f.0 == "Length (mm)").unwrap().1;
    h.click(at);
    h.key(Key::F10, Modifiers::SHIFT);
    assert!(h.find("Clear formula").is_some(), "no menu");
    // Edit formula is first and has the keyboard; Tab moves to Clear formula.
    h.key(Key::Tab, Modifiers::NONE);
    h.key(Key::Enter, Modifiers::NONE);
    h.wait();
    h.click_on("OK");
    h.wait();
    assert_eq!(param(&h, "Pad.1", "length").expr, None);
}
