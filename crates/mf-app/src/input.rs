//! Turning key presses into command invocations.

use egui::{Event, Key, Modifiers};
use mf_cmd::{KeyBindings, Shortcut};

/// The shortcut of a key press, if it is one.
pub fn shortcut_of(key: Key, modifiers: Modifiers) -> Shortcut {
    Shortcut {
        ctrl: modifiers.command || modifiers.ctrl,
        alt: modifiers.alt,
        shift: modifiers.shift,
        key: match key {
            Key::Comma => ",".to_owned(),
            other => other.name().to_owned(),
        },
    }
}

/// egui reports Ctrl+C/X/V as clipboard events rather than key presses.
fn clipboard_key(event: &Event) -> Option<Key> {
    match event {
        Event::Cut => Some(Key::X),
        Event::Copy => Some(Key::C),
        Event::Paste(_) => Some(Key::V),
        _ => None,
    }
}

fn matches(bound: &Shortcut, pressed: &Shortcut) -> bool {
    let key = |s: &Shortcut| Key::from_name(&s.key);
    bound.ctrl == pressed.ctrl
        && bound.alt == pressed.alt
        && bound.shift == pressed.shift
        && key(bound).is_some()
        && key(bound) == key(pressed)
}

/// Command ids whose shortcuts were pressed this frame. While text is being
/// typed, only Ctrl/Alt and function-key shortcuts fire.
pub fn pressed_commands(ctx: &egui::Context, keys: &KeyBindings) -> Vec<String> {
    let typing = ctx.text_edit_focused();
    let presses: Vec<Shortcut> = ctx.input(|input| {
        input
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    repeat: false,
                    ..
                } => Some(shortcut_of(*key, *modifiers)),
                other => clipboard_key(other).map(|key| shortcut_of(key, Modifiers::COMMAND)),
            })
            .collect()
    });
    presses
        .iter()
        .filter(|p| {
            let function_key = p.key.len() > 1 && p.key.starts_with('F');
            // Plain keys and clipboard shortcuts belong to the text field.
            !typing || function_key || ((p.ctrl || p.alt) && !"CXVAZY".contains(&p.key))
        })
        .filter_map(|p| {
            keys.iter()
                .find(|(_, bound)| matches(bound, p))
                .map(|(id, _)| id.to_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn egui_keys_match_shortcut_text() {
        let pressed = shortcut_of(Key::Comma, Modifiers::COMMAND);
        let bound: Shortcut = "Ctrl+,".parse().unwrap();
        assert!(matches(&bound, &pressed));
        let f3: Shortcut = "f3".parse().unwrap();
        assert!(matches(&f3, &shortcut_of(Key::F3, Modifiers::NONE)));
        assert!(!matches(&f3, &shortcut_of(Key::F3, Modifiers::SHIFT)));
    }
}
