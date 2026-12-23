//! English text of the Sketcher.

use mf_diag::i18n;

const ENGLISH: &[(&str, &str)] = &[
    ("sketch.status", "{name} \u{b7} {dof} DOF"),
    ("sketch.status.conflicting", "{count} conflicting"),
    ("sketch.field.distance", "Distance"),
    ("sketch.field.second", "Length 2"),
    ("sketch.field.factor", "Factor"),
    ("sketch.field.copies", "Copies"),
    ("sketch.geo.fix", "Fix"),
    ("sketch.geo.horizontal", "Horizontal"),
    ("sketch.geo.vertical", "Vertical"),
    ("sketch.geo.coincidence", "Coincidence"),
    ("sketch.geo.concentricity", "Concentricity"),
    ("sketch.geo.tangency", "Tangency"),
    ("sketch.geo.parallel", "Parallelism"),
    ("sketch.geo.perpendicular", "Perpendicularity"),
    ("sketch.geo.midpoint", "Midpoint"),
    ("sketch.geo.equidistant", "Equidistant point"),
    ("sketch.geo.symmetry", "Symmetry"),
    ("sketch.geo.equal", "Equal length or radius"),
    ("sketch.geo.on_curve", "Point on curve"),
    ("sketch.dialog.title", "Constraint Definition"),
    ("sketch.editor.name", "Dimension value or formula"),
    (
        "sketch.offer.question",
        "This dimension over-constrains the sketch. Add it as a reference (driven) dimension?",
    ),
    ("sketch.analysis.title", "Sketch Analysis"),
    ("sketch.analysis.none", "No problems found"),
    ("sketch.analysis.open", "Open profile (curves: {count})"),
    ("sketch.analysis.isolated", "Isolated point"),
    ("sketch.analysis.duplicate", "Duplicated geometry"),
    ("sketch.analysis.inconsistent", "Inconsistent: {kind}"),
    ("sketch.analysis.over", "Over-constraining: {kind}"),
    ("sketch.corner.trim.all", "Trim all"),
    ("sketch.corner.trim.first", "Trim first"),
    ("sketch.corner.trim.none", "No trim"),
    ("sketch.chamfer.mode.length_angle", "Length and angle"),
    ("sketch.chamfer.mode.two_lengths", "Two lengths"),
    ("sketch.option.trim_both", "Both curves"),
    ("sketch.option.keep", "Break and keep"),
    ("sketch.option.both_sides", "Both sides"),
    ("sketch.option.symmetry", "Symmetry constraints"),
    ("sketch.option.duplicate", "Duplicate"),
    (
        "sketch.error.no_dimension",
        "No dimension fits these elements",
    ),
    (
        "sketch.error.no_question",
        "Nothing is waiting for an answer",
    ),
    (
        "sketch.error.need_constraint_tool",
        "Start the Constraint tool first",
    ),
    (
        "sketch.error.cannot_constrain",
        "That constraint does not apply to the selection",
    ),
    ("sketch.error.not_a_dimension", "Select a dimension"),
    (
        "sketch.error.bad_value",
        "Type a number with a unit, or a formula starting with =",
    ),
    ("sketch.error.need_arc", "Select an arc"),
    ("sketch.error.no_tool", "No tool has been used yet"),
    (
        "sketch.prompt.constraint.first",
        "Constraint: click an element",
    ),
    (
        "sketch.prompt.constraint.second",
        "Constraint: click a second element, or the position of the value",
    ),
    (
        "sketch.prompt.constraint.place",
        "Constraint: click the position of the value; right-click for alternatives",
    ),
    (
        "sketch.prompt.corner.first",
        "Corner: click a corner point or the first curve",
    ),
    (
        "sketch.prompt.corner.second",
        "Corner: click the second curve",
    ),
    (
        "sketch.prompt.corner.place",
        "Corner: click to set the radius, or type it",
    ),
    (
        "sketch.prompt.chamfer.first",
        "Chamfer: click a corner point or the first line",
    ),
    (
        "sketch.prompt.chamfer.second",
        "Chamfer: click the second line",
    ),
    (
        "sketch.prompt.chamfer.place",
        "Chamfer: click to set the length, or type it",
    ),
    (
        "sketch.prompt.trim.first",
        "Trim: click the part of the first curve to keep",
    ),
    (
        "sketch.prompt.trim.second",
        "Trim: click the part of the second curve to keep",
    ),
    (
        "sketch.prompt.quick_trim.first",
        "Quick Trim: click the piece to remove",
    ),
    ("sketch.prompt.break.first", "Break: click where to split"),
    (
        "sketch.prompt.extend.first",
        "Extend: click a curve near the end to lengthen",
    ),
    ("sketch.prompt.offset.first", "Offset: click a curve"),
    (
        "sketch.prompt.offset.place",
        "Offset: click the side and distance, or type the distance",
    ),
    ("sketch.prompt.mirror.first", "Mirror: click an element"),
    ("sketch.prompt.mirror.place", "Mirror: click the axis line"),
    ("sketch.prompt.symmetry.first", "Symmetry: click an element"),
    (
        "sketch.prompt.symmetry.place",
        "Symmetry: click the axis line",
    ),
    (
        "sketch.prompt.translate.first",
        "Translate: click an element",
    ),
    (
        "sketch.prompt.translate.second",
        "Translate: click the base point",
    ),
    (
        "sketch.prompt.translate.place",
        "Translate: click the target, or type length and angle",
    ),
    (
        "sketch.prompt.translate.third",
        "Translate: click the target",
    ),
    ("sketch.prompt.rotate.first", "Rotate: click an element"),
    ("sketch.prompt.rotate.second", "Rotate: click the centre"),
    (
        "sketch.prompt.rotate.place",
        "Rotate: click a reference point, or type the angle",
    ),
    (
        "sketch.prompt.rotate.third",
        "Rotate: click the new direction",
    ),
    ("sketch.prompt.scale.first", "Scale: click an element"),
    ("sketch.prompt.scale.second", "Scale: click the centre"),
    (
        "sketch.prompt.scale.place",
        "Scale: click a reference point, or type the factor",
    ),
    ("sketch.prompt.scale.third", "Scale: click the new distance"),
    ("sketch.construction_on", "Construction"),
    ("sketch.field.h", "H"),
    ("sketch.field.v", "V"),
    ("sketch.field.length", "Length"),
    ("sketch.field.angle", "Angle"),
    ("sketch.field.width", "Width"),
    ("sketch.field.height", "Height"),
    ("sketch.field.radius", "Radius"),
    ("sketch.error.not_editing", "No sketch is being edited"),
    ("sketch.error.not_a_sketch", "Select a sketch"),
    ("sketch.error.unreadable", "The sketch cannot be read"),
    ("sketch.error.need_profile", "Start the Profile tool first"),
    ("sketch.error.nothing_selected", "Select geometry first"),
    (
        "sketch.error.end_tool",
        "Press Escape to end the tool first",
    ),
    ("sketch.element.origin", "Origin"),
    ("sketch.element.point", "Point #{id}"),
    ("sketch.element.line", "Line #{id}"),
    ("sketch.element.circle", "Circle #{id}"),
    ("sketch.element.arc", "Arc #{id}"),
    ("sketch.element.ellipse", "Ellipse #{id}"),
    ("sketch.element.spline", "Spline #{id}"),
    ("sketch.prompt.picked", "{name}: {count} selected. Esc ends"),
    ("sketch.error.bad_point", "Give h and v in millimetres"),
    (
        "sketch.prompt.entered",
        "{name}: choose a tool, or select and drag geometry",
    ),
    ("sketch.prompt.left", "Left {name}"),
    (
        "sketch.prompt.select",
        "Select geometry, drag it, or choose a tool",
    ),
    (
        "sketch.prompt.pick_support",
        "Sketch: select a plane or a planar face",
    ),
    (
        "sketch.prompt.point.first",
        "Point: click the position or type H and V",
    ),
    ("sketch.prompt.line.first", "Line: click the start point"),
    (
        "sketch.prompt.line.second",
        "Line: click the end point or type length and angle",
    ),
    (
        "sketch.prompt.profile.first",
        "Profile: click the start point",
    ),
    (
        "sketch.prompt.profile.next",
        "Profile: click the next point; double-click to end",
    ),
    (
        "sketch.prompt.profile.arc",
        "Profile: click the end of the tangent arc",
    ),
    (
        "sketch.prompt.rectangle.first",
        "Rectangle: click the first corner",
    ),
    (
        "sketch.prompt.rectangle.second",
        "Rectangle: click the opposite corner",
    ),
    (
        "sketch.prompt.centred_rectangle.first",
        "Centred rectangle: click the centre",
    ),
    (
        "sketch.prompt.centred_rectangle.second",
        "Centred rectangle: click a corner",
    ),
    ("sketch.prompt.circle.first", "Circle: click the centre"),
    (
        "sketch.prompt.circle.second",
        "Circle: click a point of the circle or type the radius",
    ),
    (
        "sketch.prompt.circle3.first",
        "Three-point circle: click the first point",
    ),
    (
        "sketch.prompt.circle3.second",
        "Three-point circle: click the second point",
    ),
    (
        "sketch.prompt.circle3.third",
        "Three-point circle: click the third point",
    ),
    ("sketch.prompt.arc.first", "Arc: click the centre"),
    ("sketch.prompt.arc.second", "Arc: click the start point"),
    (
        "sketch.prompt.arc.third",
        "Arc: move round to the end point and click",
    ),
    (
        "sketch.prompt.arc3.first",
        "Three-point arc: click the start point",
    ),
    (
        "sketch.prompt.arc3.second",
        "Three-point arc: click a point on the arc",
    ),
    (
        "sketch.prompt.arc3.third",
        "Three-point arc: click the end point",
    ),
    ("sketch.prompt.ellipse.first", "Ellipse: click the centre"),
    (
        "sketch.prompt.ellipse.second",
        "Ellipse: click the end of the first axis",
    ),
    (
        "sketch.prompt.ellipse.third",
        "Ellipse: click to set the second radius",
    ),
    (
        "sketch.prompt.spline.first",
        "Spline: click the first point",
    ),
    (
        "sketch.prompt.spline.next",
        "Spline: click the next point; double-click or Enter to end",
    ),
];

pub fn register() {
    i18n::register(ENGLISH);
}
