//! English wording of the reasons of `mf-geom`; each key is the reason's code.

pub(super) const ENGLISH: &[(&str, &str)] = &[
    (
        "geom.direction_not_unit",
        "a line or an axis direction does not have length 1; give a unit direction",
    ),
    (
        "geom.direction_zero",
        "a direction has no length; give an axis or vector that points somewhere",
    ),
    (
        "geom.frame_not_orthonormal",
        "the axes of a placement are not square to each other; correct the placement",
    ),
    (
        "geom.point_not_finite",
        "a point or centre is not a finite position; check the coordinates",
    ),
    (
        "geom.radius_not_positive",
        "a radius is zero or negative; enter a radius above zero",
    ),
    (
        "geom.ellipse.minor_above_major",
        "the minor radius of an ellipse is larger than the major radius; swap or reduce them",
    ),
    (
        "geom.nurbs.control_point_not_finite",
        "a control point of a spline is not a finite position; check the curve's points",
    ),
    (
        "geom.nurbs.weight_count",
        "a spline has a different number of weights and control points; redraw the curve",
    ),
    (
        "geom.nurbs.weight_not_positive",
        "a spline has a weight that is zero or negative; make all weights positive",
    ),
    (
        "geom.nurbs.degree_above_maximum",
        "a curve or surface would need a degree above {maximum}; use a simpler curve",
    ),
    (
        "geom.nurbs.degree_out_of_range",
        "the degree of a spline must be between 1 and {maximum}; change the degree",
    ),
    (
        "geom.nurbs.too_few_control_points",
        "a spline has too few control points for its degree; add points or lower the degree",
    ),
    (
        "geom.nurbs.knot_count",
        "a spline's knots do not match its points and degree; redraw the curve",
    ),
    (
        "geom.nurbs.knot_order",
        "a spline's knots are not finite numbers in rising order; redraw the curve",
    ),
    (
        "geom.nurbs.knot_domain_empty",
        "a spline has an empty parameter range; redraw the curve",
    ),
    (
        "geom.nurbs.not_clamped",
        "a spline does not start and end at its end points; redraw the curve",
    ),
    (
        "geom.nurbs.knot_multiplicity",
        "a spline repeats an inner knot too often and breaks apart; redraw the curve",
    ),
    (
        "geom.nurbs.control_net_size",
        "a surface has the wrong number of control points for its grid; rebuild the surface",
    ),
    (
        "geom.interpolation.degree",
        "a spline needs more points than its degree; add points or lower the degree",
    ),
    (
        "geom.interpolation.coincident",
        "two points of a spline in a row are at the same place; remove or move one",
    ),
    (
        "geom.interpolation.singular",
        "no spline can be drawn through these points; move the points apart",
    ),
    (
        "geom.arc_too_long",
        "an arc goes round more than twice; reduce its angle",
    ),
    (
        "geom.cone.radius_negative",
        "the radius of a cone is negative; enter zero or a radius above zero",
    ),
    (
        "geom.cone.half_angle",
        "the half angle of a cone must be above zero and below a right angle; change the angle",
    ),
    (
        "geom.cone.iso_at_apex",
        "a curve across a cone shrinks to its tip; keep the feature away from the tip",
    ),
    (
        "geom.sphere.iso_at_pole",
        "a curve round a sphere shrinks to its pole; keep the feature away from the pole",
    ),
    (
        "geom.revolved.iso_at_axis",
        "a circle round an axis shrinks to a point; keep the feature away from the axis",
    ),
    (
        "geom.non_uniform_transform",
        "a cylinder or cone cannot be scaled by different amounts per direction; scale evenly",
    ),
    (
        "geom.torus.radii",
        "the tube radius of a torus must be smaller than its ring radius; change the radii",
    ),
    (
        "geom.search.iteration_limit",
        "where two shapes meet could not be found in {limit} steps; change a size or a \
         position slightly",
    ),
    (
        "geom.search.cell_limit",
        "finding where two shapes meet took more than {limit} pieces; change a size or a \
         position slightly",
    ),
    (
        "geom.search.depth_limit",
        "finding where two shapes meet needed more than {limit} subdivisions; change a size \
         or a position slightly",
    ),
    (
        "geom.ssi.partial_coincidence",
        "two faces lie on each other over only part of their area; make them coincide fully \
         or move one away",
    ),
    (
        "geom.ssi.edge_not_located",
        "where two faces meet crosses a face border that could not be found; change a size \
         or a position slightly",
    ),
    (
        "geom.ssi.fit_not_converged",
        "the curve where two faces meet could not be fitted; change a size or a position \
         slightly",
    ),
    (
        "geom.ssi.fit_lost",
        "the curve where two faces meet was lost while fitting it; change a size or a \
         position slightly",
    ),
    (
        "geom.ssi.piece_left_patch",
        "the curve where two faces meet ran off a face; change a size or a position slightly",
    ),
    (
        "geom.ssi.touch_too_flat",
        "two faces touch so flatly that it cannot be told how; move them apart or make them \
         overlap more",
    ),
    (
        "geom.ssi.march_stalled",
        "following the curve where two faces meet got stuck; change a size or a position \
         slightly",
    ),
    (
        "geom.ssi.march_node_limit",
        "the curve where two faces meet needed more than {limit} points; change a size or a \
         position slightly",
    ),
    (
        "geom.ssi.branch_point_stuck",
        "two faces meet in curves that cross, and they could not be separated; change a size \
         or a position slightly",
    ),
    (
        "geom.empty_range",
        "a curve or surface has no length; check the sizes",
    ),
    (
        "geom.unbounded_range",
        "a curve or surface has no end; give it limits",
    ),
    (
        "geom.param_out_of_range",
        "a position ({value}) lies off the curve or surface; make the size smaller",
    ),
    (
        "geom.length_out_of_range",
        "a length of {length} reaches past the end of the curve; make it smaller",
    ),
    (
        "geom.frame",
        "a placement or an axis cannot be used; check the axis and the vectors",
    ),
    (
        "geom.numeric",
        "the geometry could not be computed; change a size slightly",
    ),
];
