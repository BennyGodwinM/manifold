//! What the interface tests read that the workbench keeps to itself.

use mf_sketch::ConstraintId;

use super::{edit, measure};
use crate::state::AppState;

pub mod model_state {
    pub const FIXED: super::super::State = super::super::State::Fixed;
    pub const OVER: super::super::State = super::super::State::Over;
}
pub use super::edit::tied as tied_geometry;

/// The text a dimension shows.
pub fn dimension_text(s: &AppState, id: u64) -> Option<String> {
    let k = s.sketch.as_deref()?;
    let c = k.model.sketch.constraint(ConstraintId(id)).ok()?;
    let place = k.model.notes.places.get(&ConstraintId(id)).copied();
    let value = measure::shown(&k.model.sketch, &c.kind, place);
    let unit_kind = edit::unit_of(&c.kind);
    let angle = unit_kind == mf_feat::UnitKind::Angle;
    let unit = if angle { "\u{b0}" } else { "" };
    let text = crate::doc::units::show(s.units(), unit_kind, value);
    Some(if c.driving {
        format!("{text}{unit}")
    } else {
        format!("({text}{unit})")
    })
}
