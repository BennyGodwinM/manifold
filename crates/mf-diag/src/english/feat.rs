//! English text of `mf-feat`: feature parameters, evaluation and references.

pub(super) const ENGLISH: &[(&str, &str)] = &[
    // Around a message: where it happened.
    ("feat.at_node", "{node}: {cause}"),
    ("feat.at_param", "{param}: {cause}"),
    ("feat.at_edge", "edge {index} of {count}: {cause}"),
    ("feat.at_face", "face {index} of {count}: {cause}"),
    (
        "feat.at_other_face",
        "other thickness face {index} of {count}: {cause}",
    ),
    ("feat.at_instance", "instance ({i}, {j}): {cause}"),
    ("feat.instances", "{failures}"),
    (
        "feat.instances_more",
        "{failures}; and {count} more instances",
    ),
    ("feat.instances_pair", "{first}; {rest}"),
    ("feat.at_outside", "outside thickness: {cause}"),
    ("feat.at_neutral", "neutral element: {cause}"),
    ("feat.at_pull", "pulling direction: {cause}"),
    // Parameters.
    (
        "feat.duplicate_kind",
        "feature kind '{kind}' is already registered",
    ),
    ("feat.unknown_kind", "unknown feature kind '{kind}'"),
    ("feat.bad_param", "parameter '{name}': {cause}"),
    ("feat.no_parameter", "no parameter '{name}'"),
    // Replaced by a panel with the field's label.
    ("feat.param_quoted", "parameter '{name}'"),
    ("feat.expected.number", "expected a number"),
    ("feat.expected.whole", "expected a whole number"),
    ("feat.expected.text", "expected text"),
    ("feat.expected.flag", "expected true or false"),
    ("feat.expected.triple", "expected three numbers"),
    ("feat.expected.transform", "expected a transform"),
    ("feat.expected.sketch", "expected a sketch"),
    ("feat.expected.entities", "expected a list of entity ids"),
    ("feat.expected.edges", "expected a list of edges"),
    ("feat.expected.features", "expected a list of features"),
    ("feat.expected.places", "expected a list of places"),
    (
        "feat.expected.places_counted",
        "expected a list of places [i, j] counted from 1",
    ),
    ("feat.expected.place", "every place is [i, j]"),
    (
        "feat.expected.array",
        "expected an array of {count} numbers",
    ),
    ("feat.expected.points", "expected a list of points"),
    (
        "feat.expected.sketch_node",
        "expected the node id of a sketch",
    ),
    ("feat.expected.node", "expected a node id"),
    (
        "feat.expected.feature_node",
        "expected the node id of a feature",
    ),
    ("feat.expected.line", "expected the id of a sketch line"),
    ("feat.expected.value", "expected a {kind} value"),
    ("feat.expected.sketch_data", "expected sketch data"),
    (
        "feat.expected.edge_list",
        "expected a list of 1 to {limit} edge references",
    ),
    (
        "feat.expected.face_list",
        "expected a list of 1 to {limit} face references",
    ),
    (
        "feat.expected.face_count",
        "expected 1 to {limit} face references",
    ),
    (
        "feat.expected.thickness_groups",
        "expected a list of \u{7b}\"faces\": [...], \"thickness\": t\u{7d}",
    ),
    ("feat.points.count", "a profile needs 3 to {limit} points"),
    ("feat.points.large", "profile is too large"),
    ("feat.points.bad", "bad point list: {reason}"),
    ("feat.points.not_finite", "profile point is not finite"),
    ("feat.number_not_finite", "number is not finite"),
    ("feat.below_minimum", "{value} is below the minimum {limit}"),
    ("feat.above_maximum", "{value} is above the maximum {limit}"),
    ("feat.not_a_choice", "'{value}' is not one of: {choices}"),
    ("feat.required.edges", "a list of edges is required"),
    ("feat.required.faces", "a list of faces is required"),
    (
        "feat.required.support",
        "a plane or planar face is required",
    ),
    (
        "feat.required.support_plane",
        "a plane or a planar face is required",
    ),
    ("feat.required.sketch", "a sketch is required"),
    (
        "feat.not_positive",
        "{name} must be positive; it is {value}",
    ),
    ("feat.not_zero", "{name} must not be zero"),
    // References written as JSON.
    (
        "feat.reference.object",
        "a sub-shape reference is an object",
    ),
    (
        "feat.reference.node",
        "a sub-shape reference needs a 'node' id",
    ),
    ("feat.reference.point", "'point' must be three numbers"),
    ("feat.reference.point_finite", "'point' is not finite"),
    (
        "feat.reference.field",
        "unknown field '{field}' in a sub-shape reference",
    ),
    (
        "feat.reference.one_of",
        "give one of 'face', 'edge', 'vertex' or 'name'",
    ),
    ("feat.reference.faces", "expected a list 'faces'"),
    ("feat.reference.face_form", "a face is an object or a list"),
    (
        "feat.reference.face_field",
        "unknown field '{field}' in a face",
    ),
    (
        "feat.reference.role",
        "role must be primitive, start_cap, end_cap, side, blend or shell",
    ),
    ("feat.reference.whole", "'{name}' must be a whole number"),
    ("feat.reference.instance", "'instance' is [i, j]"),
    ("feat.reference.pattern", "'pattern' goes with 'instance'"),
    (
        "feat.reference.every_edge",
        "every reference must be an edge",
    ),
    (
        "feat.reference.every_face",
        "every reference must be a face",
    ),
    (
        "feat.reference.needs_point",
        "the reference needs a 'point'",
    ),
    ("feat.reference.name", "bad sub-shape name: {reason}"),
    ("feat.reference.parse", "{field}: {reason}"),
    // References followed on a solid.
    ("pick.face.primitive", "face {number}"),
    ("pick.face.start", "start face"),
    ("pick.face.end", "end face"),
    ("pick.face.side", "side face {number}"),
    ("pick.face.blend", "fillet face"),
    ("pick.face.chamfer", "chamfer face"),
    ("pick.face.other", "face {number}"),
    ("pick.face.piece", "{face}.{piece}"),
    ("ref.feature", "feature #{number}"),
    ("ref.named", "{name}"),
    ("ref.on", "{feature} / {face}"),
    ("ref.copy", "{face} (copy ({i}, {j}) by {feature})"),
    ("ref.copy_again", "{face} (a copy of a copy)"),
    ("ref.face", "the face {face}"),
    ("ref.edge", "the edge between {a} and {b}"),
    ("ref.vertex", "the vertex where {list} and {last} meet"),
    ("ref.piece", "{what} ({piece})"),
    ("ref.lost", "{what} no longer exists"),
    ("ref.does_not_exist", "{what} does not exist"),
    (
        "ref.ambiguous",
        "ambiguous reference: {what} matches {count} candidates about equally well: {candidates}",
    ),
    ("ref.candidates", "{first}; {rest}"),
    (
        "ref.reattached",
        "{what} was re-attached to the nearest match",
    ),
    ("ref.missing", "{what} is missing: {why}"),
    ("ref.deleted", "feature #{number} was deleted"),
    ("ref.suppressed", "feature '{name}' is suppressed"),
    (
        "feat.support.not_planar_face",
        "the support face is not planar",
    ),
    // Results.
    (
        "feat.error.no_profile_one",
        "the sketch has no closed profile (1 problem found)",
    ),
    (
        "feat.error.no_profile_many",
        "the sketch has no closed profile ({count} problems found)",
    ),
    (
        "feat.error.out_of_range",
        "{what} reaches {value}, outside the modelling range of {range} (setting model.range)",
    ),
    ("feat.range.solid", "the solid"),
    ("feat.range.sketch", "the solved sketch"),
    ("feat.range.plane", "the plane"),
    ("feat.no_result", "feature {id} produced no result"),
    (
        "feat.in_work",
        "the in-work object is not a feature of this body",
    ),
    (
        "feat.placement_rigid",
        "placement must be a rigid motion: {reason}",
    ),
    // Combining.
    (
        "feat.combine.nothing_to_remove",
        "there is no solid to remove material from",
    ),
    (
        "feat.combine.nothing_to_intersect",
        "there is no solid to intersect with",
    ),
    ("feat.combine.empty", "the result is empty"),
    (
        "feat.combine.removes_all",
        "the feature would remove the whole solid",
    ),
    (
        "feat.combine.nothing_common",
        "the feature has no material in common with the solid",
    ),
    // Extrusions and revolutions.
    (
        "feat.sweep.profile_not_sketch",
        "the profile {id} is not a sketch",
    ),
    (
        "feat.sweep.not_on_profile",
        "entity #{id} is not part of a closed profile",
    ),
    ("feat.sweep.no_solid", "no solid"),
    (
        "feat.sweep.limit_with",
        "'{limit}' cannot be combined with a draft, a second length or a mirrored extent",
    ),
    (
        "feat.sweep.offset_only",
        "an offset applies to 'up_to_plane' only",
    ),
    (
        "feat.sweep.no_depth",
        "there is no depth to extrude: length is {length} and second_length is {second}; \
         together they must be more than the modelling tolerance",
    ),
    (
        "feat.sweep.no_angle",
        "there is no angle to turn: first_angle is {first} and second_angle is {second}; \
         give one of them more than zero",
    ),
    (
        "feat.axis.not_in_plane",
        "the axis does not lie in the sketch plane",
    ),
    ("feat.axis.missing", "give an axis"),
    (
        "feat.axis.not_a_line",
        "the axis entity #{id} is not a line",
    ),
    (
        "feat.axis.not_reference",
        "the axis {id} is not a reference axis",
    ),
    ("feat.axis.no_solid", "the axis feature {id} has no solid"),
    ("feat.axis.not_straight", "the axis must be a straight edge"),
    // Extents.
    (
        "feat.limit.needs_plane",
        "'up_to_plane' needs a limit_plane: a plane or a planar face",
    ),
    ("feat.limit.not_plane", "the limit {id} is not a plane"),
    ("feat.limit.no_solid", "the limit feature {id} has no solid"),
    (
        "feat.limit.no_material",
        "there is no material ahead in this direction",
    ),
    (
        "feat.limit.no_previous",
        "there is no solid to limit the extent; use a dimension",
    ),
    ("feat.limit.no_room", "there is no room to add material"),
    (
        "feat.limit.misses",
        "part of the profile does not meet the solid ahead",
    ),
    ("feat.limit.no_next", "there is no face ahead to stop at"),
    (
        "feat.limit.no_last",
        "there is nothing to add up to the last face",
    ),
    (
        "feat.limit.parallel",
        "the limiting plane is parallel to the direction of the sweep",
    ),
    (
        "feat.limit.behind",
        "the limiting plane is behind the profile or crosses it",
    ),
    (
        "feat.limit.cavity",
        "a closed cavity lies in the way of the extent",
    ),
    ("feat.limit.inconsistent", "the solid is inconsistent"),
    // Holes.
    (
        "feat.hole.support",
        "the support of a hole must be a planar face",
    ),
    (
        "feat.hole.position_not_sketch",
        "the position {id} is not a sketch",
    ),
    (
        "feat.hole.one_point",
        "the positioning sketch '{name}' must hold exactly one point that is not construction \
         geometry, not {count}",
    ),
    (
        "feat.hole.off_face",
        "the positioning point does not lie on the support face",
    ),
    (
        "feat.hole.counterbore_deep",
        "the counterbore is as deep as the hole or deeper",
    ),
    (
        "feat.hole.countersink_deep",
        "the countersink is as deep as the hole or deeper",
    ),
    (
        "feat.hole.counterbore_narrow",
        "the counterbore diameter must exceed the hole diameter",
    ),
    (
        "feat.hole.countersink_narrow",
        "the countersink diameter must exceed the hole diameter",
    ),
    (
        "feat.hole.countersink_angle",
        "the countersink angle must be between {low} and {high}",
    ),
    (
        "feat.hole.bottom_angle",
        "the bottom angle must be between {low} and {high}",
    ),
    (
        "feat.hole.taper_closes",
        "the taper closes the hole before its end",
    ),
    ("feat.hole.not_prism", "a hole is not a prism"),
    ("feat.hole.nothing", "there is no solid to drill"),
    // Dress-up.
    (
        "feat.dress.nothing_to_fillet",
        "there is no solid to fillet",
    ),
    (
        "feat.dress.nothing_to_chamfer",
        "there is no solid to chamfer",
    ),
    ("feat.dress.not_edge", "not an edge"),
    ("feat.dress.not_face", "not a face"),
    (
        "feat.dress.fillet_failed",
        "the fillet of radius {radius} cannot be built: {cause}",
    ),
    (
        "feat.dress.chamfer_failed",
        "the chamfer of distance {distance} cannot be built: {cause}",
    ),
    ("feat.shell.nothing", "there is no solid to shell"),
    (
        "feat.shell.other_positive",
        "an other thickness of a shell must be positive",
    ),
    ("feat.shell.needs_thickness", "the shell needs a thickness"),
    (
        "feat.shell.failed",
        "the shell of thickness {thickness} cannot be built: {cause}",
    ),
    ("feat.thickness.nothing", "there is no solid to thicken"),
    ("feat.thickness.two", "face {id} has two other thicknesses"),
    (
        "feat.thickness.failed",
        "the faces cannot be moved: {cause}",
    ),
    ("feat.draft.nothing", "there is no solid to draft"),
    (
        "feat.draft.neutral",
        "the neutral element must be a plane or a planar face",
    ),
    (
        "feat.draft.pull",
        "the pulling direction must be a plane or a planar face",
    ),
    (
        "feat.draft.neutral_no_solid",
        "the neutral element: feature {id} has no solid",
    ),
    (
        "feat.draft.pull_no_solid",
        "the pulling direction: feature {id} has no solid",
    ),
    (
        "feat.draft.failed",
        "the draft of {angle} cannot be built: {cause}",
    ),
    // Patterns.
    (
        "feat.pattern.count_range",
        "a number of instances must be 1 to {limit}, not {count}",
    ),
    (
        "feat.pattern.too_many",
        "{total} instances are more than the {limit} the settings allow",
    ),
    (
        "feat.pattern.original_outside",
        "the row of the original ({row}) is outside the {count} instances",
    ),
    (
        "feat.pattern.skip_original",
        "the original at ({i}, {j}) cannot be skipped",
    ),
    (
        "feat.pattern.zero_angle",
        "the angle between instances must not be zero",
    ),
    (
        "feat.pattern.full_turn",
        "the instances pass a full turn and would fall on each other; use a complete crown",
    ),
    (
        "feat.pattern.nothing",
        "there is no solid before this feature",
    ),
    (
        "feat.pattern.cannot_copy",
        "{feature} cannot be copied: only features with a solid of their own can (Pad, Pocket, \
         Shaft, Groove, Hole); fillets, chamfers and other dress-up features and patterns \
         cannot. Leave the object empty to copy the whole solid",
    ),
    (
        "feat.pattern.parallel",
        "give a direction_2 that is not parallel to direction_1",
    ),
    (
        "feat.pattern.centred",
        "circles need an object that is not centred on the axis",
    ),
    ("feat.direction.no_length", "the direction has no length"),
    (
        "feat.direction.no_solid",
        "the referenced feature {id} has no solid",
    ),
    (
        "feat.direction.not_plane",
        "{id} is not a plane or axis system",
    ),
    (
        "feat.direction.neither",
        "the face has neither a normal nor an axis",
    ),
    ("feat.direction.edge_curved", "the edge is not straight"),
    ("feat.direction.vertex", "a vertex gives no direction"),
    (
        "feat.direction.missing",
        "give a plane, a face, a straight edge or a vector",
    ),
    // Planes and sketches.
    (
        "feat.plane.reference",
        "the reference must be a plane or a planar face",
    ),
    (
        "feat.plane.no_solid",
        "the reference feature {id} has no solid",
    ),
    (
        "feat.sketch.support_not_plane",
        "the support {id} is not a plane",
    ),
    (
        "feat.sketch.no_solid",
        "the support feature {id} has no solid",
    ),
    (
        "feat.sketch.support",
        "the support must be a plane or a planar face",
    ),
    ("feat.sketch.bad", "bad sketch: {reason}"),
    (
        "feat.sketch.conflict",
        "the sketch constraints conflict (constraints {constraints})",
    ),
    ("feat.sketch.unsolved", "the sketch could not be solved"),
    ("feat.sketch.not_dimension", "not a sketch dimension"),
    (
        "feat.sketch.reference_driven",
        "a reference dimension cannot be driven",
    ),
    ("feat.sketch.needs_number", "a dimension needs a number"),
    ("feat.sketch.unreadable", "the sketch cannot be read"),
    // Display cache and shapes.
    ("feat.display", "display cache: {cause}"),
    (
        "feat.display.version",
        "display cache version {version} is not supported",
    ),
    ("feat.display.large", "too large"),
    ("feat.display.truncated", "truncated"),
    ("feat.display.levels", "bad level count"),
    ("feat.display.not_cache", "not a display cache"),
    ("feat.display.shape_order", "shapes out of order"),
    ("feat.display.node_order", "nodes out of order"),
    (
        "feat.display.missing_shape",
        "node refers to a missing shape",
    ),
    ("feat.display.error_long", "error text too long"),
    ("feat.display.text", "bad text"),
    ("feat.display.trailing", "trailing data"),
    ("feat.shape", "shape: {reason}"),
    // Errors that files written by earlier versions have stored, with the
    // kernel's text as the detail. Nothing reports these keys any more.
    (
        "feat.kernel.invalid_input",
        "these values give no solid; change the sizes or the profile ({detail})",
    ),
    (
        "feat.kernel.unsupported",
        "this shape is beyond what can be built yet; change the sizes so that the faces do not meet that way ({detail})",
    ),
    (
        "feat.kernel.empty_result",
        "nothing would be left; make the feature smaller or move it ({detail})",
    ),
    (
        "feat.kernel.broken",
        "the solid came out inconsistent; change a size slightly ({detail})",
    ),
    (
        "feat.kernel.unsound",
        "the result would not be a sound solid; change the sizes so that faces do not touch along a line or at a point ({detail})",
    ),
    (
        "feat.kernel.not_similarity",
        "a solid can only be moved, mirrored or scaled evenly; correct the placement ({detail})",
    ),
    (
        "feat.kernel.nothing",
        "there is nothing to build; check the profile ({detail})",
    ),
    (
        "feat.kernel.mixed",
        "a solid and a surface cannot be joined ({detail})",
    ),
    (
        "feat.kernel.integration",
        "the solid could not be measured; change a size slightly ({detail})",
    ),
    (
        "feat.kernel.size",
        "a size is zero, negative or too large; check the sizes ({detail})",
    ),
    (
        "feat.kernel.direction",
        "a direction has no length or lies wrongly; check the axis and the vectors ({detail})",
    ),
    (
        "feat.kernel.curve",
        "a curve of the profile cannot be used ({detail})",
    ),
    (
        "feat.kernel.range",
        "a size reaches past the end of a curve or surface; make it smaller ({detail})",
    ),
    (
        "feat.kernel.degenerate",
        "part of the shape shrinks to nothing; change the sizes ({detail})",
    ),
    (
        "feat.kernel.undecided",
        "it cannot be told where two faces meet; change a size or a position slightly ({detail})",
    ),
    (
        "feat.kernel.numeric",
        "the geometry could not be computed; change a size slightly ({detail})",
    ),
    // A reason of the kernel this version has no words for.
    (
        "feat.kernel.other",
        "the geometry kernel could not do this: {detail}",
    ),
];
