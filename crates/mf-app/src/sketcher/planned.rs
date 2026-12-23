//! What the constraint or operation tool would do at the pointer, drawn
//! before the click.

use egui::{Shape, Stroke};

use super::annot;
use super::draw::screen_line;
use super::extra::Mode;
use super::model::{Curve, shapes};
use super::plane::Projector;
use super::{Sketcher, tolerance};
use crate::layout::Ctx;

/// What the constraint or operation tool would do at the pointer.
pub(super) fn planned(painter: &egui::Painter, cx: &Ctx, k: &Sketcher, projector: &Projector) {
    let look = cx.look;
    let tol = tolerance(cx.state);
    let Some(cursor) = k.cursor else { return };
    if let Some(Mode::Constrain(t)) = &k.extra.mode {
        if t.picks.is_empty() {
            return;
        }
        let Some((ops, index, kind)) = super::constrain::dimension_ops(
            &k.model,
            &t.picks,
            t.measure,
            cursor,
            t.reference,
            &tol,
        ) else {
            return;
        };
        let mut next = k.model.sketch.clone();
        let Ok(created) = mf_session::preview_sketch_ops(&mut next, &ops, &tol, usize::MAX) else {
            return;
        };
        let Some(&id) = created.get(index) else {
            return;
        };
        let mut notes = k.model.notes.clone();
        let anchor = super::measure::anchor(&next, &kind).unwrap_or_default();
        notes.places.insert(id, cursor - anchor);
        let (all, _) = shapes(&next, &tol);
        let preview = Some((id, &notes));
        let units = cx.state.units();
        annot::paint(painter, look, units, k, projector, &next, &all, preview);
        return;
    }
    let Some(ops) = super::interact::planned(cx.state) else {
        return;
    };
    let mut next = k.model.sketch.clone();
    if mf_session::preview_sketch_ops(&mut next, &ops, &tol, usize::MAX).is_err() {
        return;
    }
    let (all, _) = shapes(&next, &tol);
    let s = look.s.sketch;
    let changed = |from: &[Curve], to: &[Curve], stroke: Stroke, dashed: bool| {
        for c in from {
            if to.iter().any(|o| o.id == c.id && o.line == c.line) {
                continue;
            }
            let line = screen_line(projector, &c.line);
            if dashed {
                painter.extend(Shape::dashed_line(&line, stroke, s.dash, s.dash * 0.7));
            } else {
                painter.add(Shape::line(line, stroke));
            }
        }
    };
    // What goes in the conflict colour, what comes in the preview colour.
    let gone = Stroke::new(s.line * 1.7, look.c.sketch.conflict);
    changed(&k.model.curves, &all, gone, true);
    let new = Stroke::new(s.line * 1.7, look.c.sketch.preview);
    changed(&all, &k.model.curves, new, false);
}
