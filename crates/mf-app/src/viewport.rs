//! The 3-D viewport seam. Integration swaps the placeholder for the renderer.

use egui::{Align2, Rect, Ui};

use crate::theme::Look;

pub trait ViewportHost {
    /// Draw into `rect`, the whole viewport area.
    fn ui(&mut self, ui: &mut Ui, rect: Rect);

    /// Called when the appearance changes.
    fn set_look(&mut self, _look: &Look) {}
}

/// Paints the background colour and a hint.
#[derive(Debug, Default)]
pub struct Placeholder {
    look: Look,
}

impl ViewportHost for Placeholder {
    fn set_look(&mut self, look: &Look) {
        self.look = *look;
    }

    fn ui(&mut self, ui: &mut Ui, rect: Rect) {
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, self.look.c.viewport_background);
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "3-D viewport: the renderer is not connected yet",
            self.look.font(self.look.s.text),
            self.look.c.text_dim,
        );
    }
}
