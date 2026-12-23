//! Turning a click in the view into a selection command.

use mf_cmd::Args;
use serde_json::Value;

use crate::state::Invocation;

/// Says which part is at a pixel of the view.
pub trait Picker {
    fn pick(&self, pixel: [u32; 2]) -> Option<u32>;
}

impl Picker for super::gpu::Gpu {
    fn pick(&self, pixel: [u32; 2]) -> Option<u32> {
        Self::pick(self, pixel)
    }
}

/// The `edit.select` call for a click at `pixel`; id 0 means empty space.
pub fn click(picker: &dyn Picker, pixel: [u32; 2], toggle: bool) -> Invocation {
    let id = picker.pick(pixel).unwrap_or(0);
    let args = Args::from([
        ("id".to_owned(), Value::from(id)),
        ("toggle".to_owned(), Value::from(toggle)),
    ]);
    ("edit.select".to_owned(), args)
}

/// Whether the modifier that adds to the selection is held.
pub fn toggling(setting: Option<&str>, modifiers: egui::Modifiers) -> bool {
    match setting {
        Some("shift") => modifiers.shift,
        Some("alt") => modifiers.alt,
        _ => modifiers.command || modifiers.ctrl,
    }
}
