//! The sketcher commands that have a button of their own, as data.

use super::*;

/// `(command, label, tooltip, icon)`.
pub(super) type Named = (&'static str, &'static str, &'static str, &'static str);

/// The geometric constraints with a button of their own.
pub(super) const DIRECT: [(Geo, Named); 9] = [
    (
        Geo::Horizontal,
        (
            "sketch.constrain.horizontal",
            "Horizontal",
            "Make the selected lines horizontal",
            "sk_horizontal",
        ),
    ),
    (
        Geo::Vertical,
        (
            "sketch.constrain.vertical",
            "Vertical",
            "Make the selected lines vertical",
            "sk_vertical",
        ),
    ),
    (
        Geo::Coincidence,
        (
            "sketch.constrain.coincidence",
            "Coincidence",
            "Make the selected elements coincide",
            "sk_coincidence",
        ),
    ),
    (
        Geo::Concentricity,
        (
            "sketch.constrain.concentricity",
            "Concentricity",
            "Give the selected curves one centre",
            "sk_concentric",
        ),
    ),
    (
        Geo::Tangency,
        (
            "sketch.constrain.tangency",
            "Tangency",
            "Make the selected curves tangent",
            "sk_tangency",
        ),
    ),
    (
        Geo::Parallel,
        (
            "sketch.constrain.parallel",
            "Parallelism",
            "Make the selected lines parallel",
            "sk_parallel",
        ),
    ),
    (
        Geo::Perpendicular,
        (
            "sketch.constrain.perpendicular",
            "Perpendicularity",
            "Make the selected lines perpendicular",
            "sk_perpendicular",
        ),
    ),
    (
        Geo::Fix,
        (
            "sketch.constrain.fix",
            "Fix",
            "Hold the selected elements where they are",
            "sk_fix",
        ),
    ),
    (
        Geo::Equal,
        (
            "sketch.constrain.equal",
            "Equal",
            "Give the selected elements one length or radius",
            "sk_equal",
        ),
    ),
];

pub(super) const OPERATIONS: [(Op, Named); 12] = [
    (
        Op::Corner,
        (
            "sketch.op.corner",
            "Corner",
            "Round a corner with an arc",
            "sk_corner",
        ),
    ),
    (
        Op::Chamfer,
        (
            "sketch.op.chamfer",
            "Chamfer",
            "Cut a corner with a line",
            "sk_chamfer",
        ),
    ),
    (
        Op::Trim,
        (
            "sketch.op.trim",
            "Trim",
            "Trim or extend two curves to where they meet",
            "sk_trim",
        ),
    ),
    (
        Op::QuickTrim,
        (
            "sketch.op.quick_trim",
            "Quick Trim",
            "Click the piece of a curve to remove",
            "sk_quick_trim",
        ),
    ),
    (
        Op::Break,
        (
            "sketch.op.break",
            "Break",
            "Split a curve at a point",
            "sk_break",
        ),
    ),
    (
        Op::Extend,
        (
            "sketch.op.extend",
            "Extend",
            "Lengthen a curve to the next one",
            "sk_extend",
        ),
    ),
    (
        Op::Offset,
        (
            "sketch.op.offset",
            "Offset",
            "Copy a chain of curves at a distance",
            "sk_offset",
        ),
    ),
    (
        Op::Mirror,
        (
            "sketch.op.mirror",
            "Mirror",
            "Copy elements mirrored about a line",
            "sk_mirror",
        ),
    ),
    (
        Op::Symmetry,
        (
            "sketch.op.symmetry",
            "Symmetry",
            "Move elements to the other side of a line",
            "sk_symmetry",
        ),
    ),
    (
        Op::Translate,
        (
            "sketch.op.translate",
            "Translate",
            "Move or duplicate elements",
            "sk_translate",
        ),
    ),
    (
        Op::Rotate,
        (
            "sketch.op.rotate",
            "Rotate",
            "Turn or duplicate elements about a point",
            "sk_rotate",
        ),
    ),
    (
        Op::Scale,
        (
            "sketch.op.scale",
            "Scale",
            "Resize elements about a point",
            "sk_scale",
        ),
    ),
];
