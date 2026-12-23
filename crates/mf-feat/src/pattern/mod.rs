//! Rectangular Pattern, Circular Pattern and Mirror (as CATIA's Part Design).
//!
//! # What is copied
//!
//! With `object` features (Pad, Pocket, Shaft, Groove, Hole or a primitive)
//! every copy applies the solid that feature built, moved, to the solid before
//! the pattern, adding or removing as the feature does. The objects are applied
//! one after the other in the order listed. Limits such as "up to next" are
//! not worked out again for a copy. Without `object` the copies of the whole
//! solid are united with it.
//!
//! # Instances and names
//!
//! An instance has a place `(i, j)`, from 1: rectangular patterns count along
//! direction 1 and direction 2, circular patterns round the crown and then
//! outwards over the circles. The original sits at `(row_1, row_2)`, or
//! `(1, 1)` in a circular pattern, is not copied again and keeps its names; the
//! faces of a copy are marked with
//! [`instance_marker`](mf_topo::name::instance_marker)`(pattern, i, j)`, and a
//! mirror image with `(mirror, 0, 1)`. `skip` lists places left out; places
//! outside the pattern are ignored, so a list survives a smaller count.
//!
//! A copy that removes material and lies clear of the solid removes nothing; a
//! copy that adds material away from the solid becomes a lump of its own.

mod apply;
mod kinds;
mod layout;
mod reference;

pub use kinds::{CIRC_PATTERN, MIRROR, RECT_PATTERN};
pub(crate) use kinds::{kinds, param_label};

/// Default of the most instances one pattern may have.
pub const DEFAULT_MAX_PATTERN_INSTANCES: usize = 10_000;
