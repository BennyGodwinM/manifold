//! The interactive state beyond the drawing tools: selected constraints, the
//! constraint and operation tools and the small windows.

use std::collections::BTreeSet;

use egui::{Pos2, Rect};
use mf_math::{DVec2, Tol};
use mf_sketch::{ConstraintId, EntityId};

use super::constrain::{Constraining, Offer};
use super::model::{Model, ORIGIN};
use super::operate::Operation;

/// Where a constraint is drawn, for picking it.
#[derive(Debug, Clone)]
pub struct Hit {
    pub id: ConstraintId,
    /// The glyph or the value.
    pub rect: Rect,
    /// Dimension and leader lines.
    pub lines: Vec<[Pos2; 2]>,
    pub dimension: bool,
}

/// The tool in hand that works on existing elements.
#[derive(Debug, Clone)]
pub enum Mode {
    Constrain(Constraining),
    Operate(Operation),
}

/// A dimension whose value is being typed.
#[derive(Debug, Clone)]
pub struct Editor {
    pub id: ConstraintId,
    pub text: String,
    /// Where the field is put.
    pub at: Pos2,
    /// Why the last text was refused.
    pub error: Option<String>,
    /// Takes the keyboard on its first frame.
    pub fresh: bool,
}

/// A dimension value being dragged.
#[derive(Debug, Clone, Copy)]
pub struct LabelDrag {
    pub id: ConstraintId,
    /// From the pointer to the written position, in sketch coordinates.
    pub grip: DVec2,
}

#[derive(Debug, Default)]
pub struct Extra {
    pub chosen: BTreeSet<ConstraintId>,
    pub hover_constraint: Option<ConstraintId>,
    /// The selected entities in the order they were picked.
    pub order: Vec<EntityId>,
    pub hits: Vec<Hit>,
    pub mode: Option<Mode>,
    /// The boxes ticked in the constraint dialog, while it is open.
    pub dialog: Option<BTreeSet<super::geometric::Geo>>,
    pub editor: Option<Editor>,
    /// Where the next dimension field is put.
    pub editor_at: Option<Pos2>,
    pub offer: Option<Offer>,
    pub analysis: bool,
    pub label_drag: Option<LabelDrag>,
    /// The command of the last tool, to start it again.
    pub last_tool: Option<String>,
}

impl Extra {
    /// Keeps the picking order in step with the selection.
    pub fn follow(&mut self, selection: &BTreeSet<EntityId>) {
        self.order.retain(|id| selection.contains(id));
        for &id in selection {
            if !self.order.contains(&id) {
                self.order.push(id);
            }
        }
    }
}

/// The entity nearest a sketch point: a point before a curve, the origin last.
pub fn pick_at(model: &Model, at: DVec2, reach: f64, tol: &Tol) -> Option<EntityId> {
    let point = model
        .points
        .iter()
        .map(|&(id, p)| (p.distance(at), id))
        .filter(|(d, _)| *d <= reach)
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, id)) = point {
        return Some(id);
    }
    if at.length() <= reach && model.origin.is_none() && tol.linear > 0.0 {
        return Some(ORIGIN);
    }
    model
        .curves
        .iter()
        .map(|c| (c.closest(at).1.distance(at), c.id))
        .filter(|(d, _)| *d <= reach)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id)| id)
}
