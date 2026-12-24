//! English wording of the reasons of `mf-ops`; each key is the reason's code.

pub(super) const ENGLISH: &[(&str, &str)] = &[
    (
        "ops.tolerance",
        "the document tolerance is zero or negative; set a tolerance above zero",
    ),
    (
        "ops.not_solid",
        "this works on a solid only; pick a solid body",
    ),
    (
        "ops.too_many_faces",
        "the part has more than {limit} faces; raise the face limit or split the part",
    ),
    (
        "ops.body.missing_face",
        "the input solid is damaged; rebuild the features before this one",
    ),
    (
        "ops.body.missing_coedge",
        "the input solid is damaged; rebuild the features before this one",
    ),
    (
        "ops.body.missing_edge",
        "the input solid is damaged; rebuild the features before this one",
    ),
    (
        "ops.body.inconsistent",
        "the input solid is damaged; rebuild the features before this one",
    ),
    (
        "ops.pcurve_period",
        "an edge could not be laid onto a closed face; change a size slightly",
    ),
    (
        "ops.must_exceed_tolerance",
        "{name} is {value}, which is not larger than the document tolerance; enter a larger size",
    ),
    ("ops.geometry", "{cause}"),
    (
        "ops.primitive.frame",
        "the placement's axes are not square to each other; correct the placement",
    ),
    (
        "ops.polygon.vertex_count",
        "a prism needs between 3 and {limit} corners; change the number of corners",
    ),
    (
        "ops.polygon.not_finite",
        "a corner of the polygon is not a finite position; check the coordinates",
    ),
    (
        "ops.polygon.short_edge",
        "side {edge} of the polygon (counted from 0) has no length; remove the doubled corner",
    ),
    (
        "ops.polygon.vertex_touches",
        "corner {vertex} of the polygon lies on side {edge} (counted from 0); move it away",
    ),
    (
        "ops.polygon.edges_cross",
        "sides {first} and {second} of the polygon (counted from 0) cross; reorder or move the corners",
    ),
    (
        "ops.cone.both_radii_zero",
        "both radii of the cone are zero; make one of them larger than zero",
    ),
    (
        "ops.profile.empty_loop",
        "the profile has an outline with no curves; draw a closed outline",
    ),
    (
        "ops.profile.too_many_curves",
        "the profile has more than {limit} curves; simplify the sketch",
    ),
    (
        "ops.profile.open",
        "the profile is not closed: curve {first} ends {gap} away from curve {second}; join them in the sketch",
    ),
    (
        "ops.profile.no_area",
        "an outline of the profile encloses no area; redraw it",
    ),
    (
        "ops.profile.hole_outside",
        "inner outline {hole} (counted from 0) is not inside the outer one; move it inside or make a separate feature",
    ),
    (
        "ops.profile.hole_in_hole",
        "inner outline {hole} lies inside inner outline {other}; remove one of them",
    ),
    (
        "ops.profile.curves_cross",
        "profile curves {first} and {second} cross, touch or lie on each other; trim them in the sketch",
    ),
    (
        "ops.profile.curve_empty",
        "profile curve {curve} has no extent; delete or redraw it",
    ),
    (
        "ops.profile.curve_over_one_turn",
        "profile curve {curve} goes round more than once; trim it",
    ),
    (
        "ops.profile.curve_outside_domain",
        "profile curve {curve} is trimmed beyond its own ends; redraw it",
    ),
    (
        "ops.profile.curve_no_length",
        "profile curve {curve} has no length; delete it",
    ),
    (
        "ops.profile.curve_not_finite",
        "profile curve {curve} has a point that is not a finite position; redraw it",
    ),
    (
        "ops.extrude.no_depth",
        "there is no depth to extrude: the end limit ({end}) must lie beyond the start limit ({start}); increase the length",
    ),
    (
        "ops.extrude.draft_angle",
        "the draft angle {angle} must be smaller than a right angle; reduce it",
    ),
    (
        "ops.extrude.direction",
        "the extrude direction has no length; give a direction",
    ),
    (
        "ops.extrude.direction_in_plane",
        "the extrude direction lies in the sketch plane; pick a direction that leaves it",
    ),
    (
        "ops.extrude.draft_oblique",
        "draft is not available with a slanted direction; remove the draft or extrude square to the sketch",
    ),
    (
        "ops.extrude.draft_collapses",
        "the draft angle closes up the profile; reduce the angle or the length ({cause})",
    ),
    (
        "ops.draft.curve_kind",
        "draft needs a profile of lines and circular arcs; replace the other curves or remove the draft",
    ),
    (
        "ops.draft.sharp_arc_corner",
        "draft cannot follow the sharp corner between curves {first} and {second} and an arc; round the corner or make it tangent",
    ),
    (
        "ops.draft.cusp",
        "draft cannot follow a profile that doubles back on itself; remove the cusp",
    ),
    (
        "ops.draft.collapses_curve",
        "the draft angle makes profile curve {curve} vanish; reduce the angle or the length",
    ),
    (
        "ops.internal.profile_curve",
        "this profile could not be built; redraw it with simpler curves and report the problem",
    ),
    (
        "ops.internal.no_vertex",
        "this profile could not be built; redraw it with simpler curves and report the problem",
    ),
    (
        "ops.internal.no_meridian",
        "this profile could not be built; redraw it with simpler curves and report the problem",
    ),
    (
        "ops.internal.ellipse_edge",
        "ellipses cannot be swept here yet; replace the ellipse with arcs or a spline",
    ),
    (
        "ops.revolve.axis",
        "the revolution axis has no length; pick a line or an axis",
    ),
    (
        "ops.revolve.angles",
        "the angles {start} to {end} are not usable; the second must be above the first by at most one full turn",
    ),
    (
        "ops.revolve.crosses_axis",
        "profile curve {curve} crosses the axis; keep the whole profile on one side of it",
    ),
    (
        "ops.revolve.touches_axis",
        "the profile touches the axis at one point only; move it off the axis or give it a straight side along the axis",
    ),
    (
        "ops.mass.accuracy",
        "the measuring accuracy {accuracy} must lie between 0 and 1; change the setting",
    ),
    (
        "ops.mass.no_edge",
        "the solid has no edge {edge}; pick an edge again",
    ),
    ("ops.mass.sheet", "a surface has no volume; measure a solid"),
    (
        "ops.blend.vertex_in_the_way",
        "another edge runs into corner {vertex}, which the blend would remove; reduce the radius or setback or select that edge as well",
    ),
    (
        "ops.blend.too_large",
        "the radius or setback is too large for the neighbouring faces; reduce the radius or setback ({cause})",
    ),
    (
        "ops.blend.edge_used_up",
        "edge {edge} would be used up completely",
    ),
    (
        "ops.blend.trim_line_gone",
        "the blend of edge {edge} has no length left",
    ),
    (
        "ops.blend.trim_curve",
        "the edge of the blend could not be traced on a neighbouring face; change the radius or setback slightly",
    ),
    (
        "ops.blend.end_not_resolved",
        "an end of the blend at edge {edge} could not be finished; reduce the radius or setback or select the neighbouring edges",
    ),
    (
        "ops.blend.result_invalid",
        "the radius or setback is too large for the neighbouring faces, or the blend runs into another feature; reduce the radius or setback ({cause})",
    ),
    (
        "ops.blend.no_corner_sphere",
        "the three fillets do not meet in one rounded corner; give them the same radius",
    ),
    (
        "ops.blend.no_edge",
        "edge {edge} is not part of this solid; select the edges again",
    ),
    (
        "ops.blend.singular_end",
        "edge {edge} ends at the tip of a face, which cannot be blended; leave it out",
    ),
    (
        "ops.blend.vertex_valence",
        "{count} edges meet at corner {vertex} and only {expected} can be handled there; select fewer of them",
    ),
    (
        "ops.blend.on_edge",
        "edge {edge} between {first} and {second}: {cause}",
    ),
    (
        "ops.blend.mixed_convexity",
        "outside and inside edges meet at corner {vertex}; blend them in separate features",
    ),
    (
        "ops.blend.closed_edge_shares_vertex",
        "the circular edge {edge} starts at the same point as edge {beside}, which cannot be blended yet; leave one out",
    ),
    (
        "ops.blend.seam_not_square",
        "the blend of edge {edge} does not end cleanly on {face}; reduce the radius or setback",
    ),
    (
        "ops.blend.sharp_cross",
        "two edges cross sharply at corner {vertex}; leave one of them out",
    ),
    (
        "ops.blend.chain_not_selected",
        "edge {edge} runs smoothly on into edge {next}; select the whole chain or turn tangency propagation on",
    ),
    (
        "ops.blend.edge_split",
        "the edge is split in two at point {vertex}; merge the faces first or leave this edge out",
    ),
    (
        "ops.blend.several_faces_close",
        "several faces close the end of edge {edge} at corner {vertex}, which cannot be blended yet; leave the edge out",
    ),
    (
        "ops.blend.vertex_faces",
        "the faces round corner {vertex} are arranged in a way that cannot be blended yet; leave that corner out",
    ),
    (
        "ops.blend.face_open",
        "the face at corner {vertex} would not close; reduce the radius or setback",
    ),
    (
        "ops.blend.unused_corner_curve",
        "the rounded corner could not be built; reduce the radius or setback or blend fewer edges at once",
    ),
    (
        "ops.blend.corner_patch_open",
        "the rounded corner could not be closed; reduce the radius or setback or blend fewer edges at once",
    ),
    (
        "ops.blend.cuts_through",
        "the blend of edge {edge} would cut through edge {other}; reduce the radius or setback",
    ),
    (
        "ops.blend.overlap",
        "the {blends} of edges {first} and {second} overlap by {over} on {face}; reduce the radius or setback",
    ),
    (
        "ops.blend.face_used_up",
        "the {blends} of edges {first} and {second} would use up the whole of {face}, which is not supported; make them slightly smaller",
    ),
    (
        "ops.blend.not_smooth",
        "the blends of edges {first} and {second} do not run smoothly into each other at corner {vertex}; give them the same size",
    ),
    (
        "ops.blend.no_shared_face",
        "the selected edges do not lie on a common face; blend them in separate features",
    ),
    (
        "ops.blend.unequal_mitre",
        "the blends of edges {first} and {second} reach the edge at corner {vertex} at different points; give them equal setbacks",
    ),
    (
        "ops.blend.not_three_faces",
        "corner {vertex} is not where exactly three faces meet; leave one of its edges out",
    ),
    (
        "ops.blend.unequal_corner",
        "the three blends at corner {vertex} do not close; give them equal setbacks",
    ),
    (
        "ops.blend.trim_never_reaches",
        "the blend never reaches the neighbouring face; reduce the radius or setback",
    ),
    (
        "ops.blend.trims_do_not_meet",
        "neighbouring blends do not meet; give them the same size or reduce it",
    ),
    (
        "ops.blend.not_one_arc",
        "the blend does not cross the neighbouring face cleanly; reduce the radius or setback",
    ),
    (
        "ops.blend.not_positive",
        "{name} is {value}; enter a value above the document tolerance",
    ),
    (
        "ops.blend.chamfer_angle",
        "the chamfer angle {angle} must lie between zero and a half turn; correct it",
    ),
    (
        "ops.blend.no_edges",
        "no edge is selected; pick at least one edge",
    ),
    (
        "ops.blend.too_many_edges",
        "more than {limit} edges are selected; select fewer or raise the limit",
    ),
    (
        "ops.blend.closed_edge_at_corner",
        "the circular edge {edge} ends at a blended corner, which is not supported; leave one edge out",
    ),
    (
        "ops.blend.trim_misses",
        "the blend misses edge {edge} next to corner {vertex}: the radius is too large or the faces there cannot be blended",
    ),
    (
        "ops.blend.unequal_shortening",
        "two blends cut edge {edge} to different lengths; give them equal setbacks",
    ),
    (
        "ops.blend.end_curve_split",
        "the end of the blend could not be cut; change the radius or setback slightly",
    ),
    (
        "ops.blend.curvature",
        "radius {radius} is too large for a neighbouring face that curves with radius {curvature}; reduce the radius or setback",
    ),
    (
        "ops.blend.no_rolling_ball",
        "radius {radius} is too large: it cannot touch both faces; reduce it",
    ),
    (
        "ops.blend.ball_off_faces",
        "radius {radius} is too large: it reaches past the faces beside the edge; reduce it",
    ),
    (
        "ops.blend.chamfer_never_meets",
        "a chamfer at this angle never reaches the second face; change the angle",
    ),
    (
        "ops.blend.seam_edge",
        "edge {edge} only joins a face to itself and is not a corner; pick another edge",
    ),
    (
        "ops.blend.edge_shape",
        "edge {edge} between {first} and {second} is neither straight nor circular, which cannot be blended yet; leave it out",
    ),
    (
        "ops.blend.surface_pair",
        "edge {edge} joins {first} and {second}, a pair that cannot be blended yet; leave it out",
    ),
    (
        "ops.blend.tangent_faces",
        "the faces at edge {edge} already run smoothly into each other, so there is nothing to blend; leave it out",
    ),
    (
        "ops.blend.surface_refused",
        "the blend of edge {edge} could not be built; change the radius or setback ({cause})",
    ),
    (
        "ops.blend.shrinks_to_axis",
        "the radius is too large: the blend shrinks to the axis; reduce it",
    ),
    (
        "ops.blend.close_to_axis",
        "a radius of {radius} is too large this close to the axis (its centre line is {distance} from it); reduce it",
    ),
    (
        "ops.blend.chamfer_reaches_axis",
        "the chamfer reaches the axis; reduce the setback",
    ),
    (
        "ops.blend.flat_ring",
        "a chamfer that comes out as a flat ring is not supported; change the angle or setbacks",
    ),
    (
        "ops.boolean.not_solids",
        "only solids can be combined; pick two solid bodies",
    ),
    (
        "ops.boolean.no_pcurve",
        "an edge could not be traced on {face}; move or resize one of the features slightly",
    ),
    (
        "ops.boolean.degenerate_side",
        "a tip of a face could not be divided; move or resize one of the features slightly",
    ),
    (
        "ops.boolean.non_manifold_edge",
        "the result would have faces meeting along a single line ({uses} at once: {faces}); move or resize a feature so that they overlap or stay apart",
    ),
    (
        "ops.boolean.result_invalid",
        "the combined solid would not be sound ({cause}), at {faces}; move or resize a feature slightly",
    ),
    (
        "ops.boolean.cavity_touches",
        "an enclosed cavity would touch the outer wall at one point on {face}; move it or change its size",
    ),
    (
        "ops.boolean.volume",
        "the volume came out wrong ({volume}, expected between {low} and {high} cubic millimetres); move or resize a feature slightly",
    ),
    (
        "ops.boolean.touches_not_coincide",
        "part of a face touches {face} without lying on it; move or resize a feature slightly",
    ),
    (
        "ops.boolean.face_undecidable",
        "it cannot be told whether part of {face} is inside the other solid; move or resize a feature slightly",
    ),
    (
        "ops.boolean.piece_too_thin",
        "a piece of {face} is too thin to work with; move or resize a feature slightly",
    ),
    (
        "ops.boolean.undecidable",
        "it cannot be told what is inside and what is outside; move or resize a feature slightly",
    ),
    (
        "ops.boolean.classify_differs",
        "{first} and {second} give contradicting answers about what is inside; move or resize a feature slightly",
    ),
    (
        "ops.boolean.carried_not_outside",
        "an unchanged face turned out to lie inside the other solid; move or resize a feature slightly",
    ),
    (
        "ops.boolean.touching_outside",
        "the two solids only touch each other; make them overlap or keep them apart",
    ),
    (
        "ops.boolean.lumps_invalid",
        "keeping the touching pieces apart does not give a sound solid ({cause})",
    ),
    (
        "ops.boolean.zero_wall",
        "a wall of no thickness would remain where {first} and {second} touch; overlap them or leave a gap",
    ),
    (
        "ops.boolean.too_many_face_pairs",
        "more than {limit} pairs of faces come near each other; raise the limit or simplify the part",
    ),
    ("ops.boolean.face_pair", "{first} and {second}: {cause}"),
    (
        "ops.boolean.nothing_left",
        "nothing would be left; make the feature smaller or move it",
    ),
    (
        "ops.boolean.curve_leaves_face",
        "the line where two faces cross leaves {face} unexpectedly; move or resize a feature slightly",
    ),
    (
        "ops.boolean.tangent_along_curve",
        "{first} and {second} only touch along a line; move or resize a feature so that they cross or stay apart",
    ),
    (
        "ops.boolean.no_intersection_pcurve",
        "a crossing line could not be traced on {face}; move or resize a feature slightly",
    ),
    (
        "ops.boolean.loops_tangential",
        "the outline of {face} cannot be followed where edges touch; move or resize a feature slightly",
    ),
    (
        "ops.boolean.loops_untraceable",
        "the outline of {face} cannot be followed; move or resize a feature slightly",
    ),
    (
        "ops.boolean.loop_no_area",
        "an outline on {face} encloses no area; move or resize a feature slightly",
    ),
    (
        "ops.boolean.hole_without_outer",
        "a hole on {face} lies outside every outline; move or resize a feature slightly",
    ),
    (
        "ops.offset.edge_vanishes",
        "the offset or angle is too large: an edge would vanish or turn over (the wall is thicker than the part allows, or a face would disappear); reduce it",
    ),
    (
        "ops.offset.faces_part",
        "two neighbouring faces would no longer meet: reduce the change, or move tangent faces together",
    ),
    (
        "ops.offset.self_intersects",
        "faces {first} and {second} would run into each other; reduce the thickness or angle",
    ),
    (
        "ops.offset.no_face_in_body",
        "face {face} is not part of this solid; select the faces again",
    ),
    (
        "ops.offset.zero_thickness",
        "the thickness must not be zero (it is {thickness}); enter a thickness",
    ),
    (
        "ops.offset.no_faces",
        "no face is selected; pick at least one face",
    ),
    (
        "ops.offset.face_twice",
        "face {face} is selected twice; remove one entry",
    ),
    (
        "ops.offset.draft_angle",
        "the draft angle {angle} must be smaller than a right angle; reduce it",
    ),
    (
        "ops.offset.pull",
        "the pulling direction is zero or has no usable length; give a direction",
    ),
    (
        "ops.offset.vertex_parts",
        "the faces at corner {vertex} would no longer meet in one point: reduce the change",
    ),
    (
        "ops.offset.edge_not_followed",
        "a moved edge could not be traced on its face; change the value slightly",
    ),
    (
        "ops.offset.result_invalid",
        "the change is too large for the part ({cause}); reduce it",
    ),
    (
        "ops.shell.thickness",
        "the wall thickness is {thickness}; enter a value above zero",
    ),
    (
        "ops.shell.all_open",
        "every face is open, so no wall would remain; keep at least one face",
    ),
    (
        "ops.shell.open_face",
        "face {face} is open and cannot have a thickness; remove it from one of the lists",
    ),
    (
        "ops.shell.wall_not_cut",
        "the wall could not be cut ({cause}); the thickness may be too large for the part",
    ),
    (
        "ops.shell.result_invalid",
        "the shelled solid would not be sound ({cause}); reduce the thickness",
    ),
    (
        "ops.offset.beyond_radius",
        "the offset is larger than the radius of face {face} (the radius would be {radius}); reduce it",
    ),
    (
        "ops.offset.torus_crosses_axis",
        "the offset ring face {face} would cross its own axis; reduce the offset",
    ),
    (
        "ops.offset.freeform",
        "face {face} is a freeform surface, which cannot be offset yet; leave it out",
    ),
    (
        "ops.draft.parallel_to_neutral",
        "face {face} is parallel to the neutral plane and cannot be drafted; pick another face or plane",
    ),
    (
        "ops.draft.angle_impossible",
        "face {face} cannot make this angle with the pulling direction; change the angle",
    ),
    (
        "ops.draft.neutral_frame",
        "the neutral line could not be set up; pick another neutral plane",
    ),
    (
        "ops.draft.cylinder_axis",
        "face {face}: only cylinders along the pulling direction can be drafted; leave it out",
    ),
    (
        "ops.draft.cylinder_neutral",
        "face {face}: drafting a cylinder needs a neutral plane square to the pulling direction",
    ),
    (
        "ops.draft.tangent_neighbour",
        "face {face} runs smoothly into face {neighbour}; draft that one too",
    ),
    (
        "ops.draft.tangent_not_upright",
        "the tangent faces {first} and {second} can only be drafted if they stand along the pulling direction",
    ),
    (
        "ops.draft.face_kind",
        "face {face} (near {near}) is neither flat nor cylindrical and cannot be drafted; leave it out",
    ),
    ("ops.face.plane", "flat face {id}"),
    ("ops.face.cylinder", "cylindrical face {id}"),
    ("ops.face.cone", "conical face {id}"),
    ("ops.face.sphere", "spherical face {id}"),
    ("ops.face.torus", "ring face {id}"),
    ("ops.face.freeform", "freeform face {id}"),
    ("ops.face.other", "face {id}"),
    ("ops.face.first_body", "face {id} of the first solid"),
    ("ops.face.second_body", "face {id} of the second solid"),
    ("ops.quantity.radius", "the radius"),
    ("ops.quantity.distance", "the distance"),
    ("ops.quantity.first_distance", "the first distance"),
    ("ops.quantity.second_distance", "the second distance"),
    ("ops.quantity.height", "the height"),
    ("ops.quantity.width", "the length along x"),
    ("ops.quantity.depth", "the length along y"),
    ("ops.quantity.tall", "the length along z"),
    ("ops.quantity.bottom_radius", "the bottom radius"),
    ("ops.quantity.top_radius", "the top radius"),
    ("ops.quantity.minor_radius", "the minor radius"),
    ("ops.quantity.major_radius", "the major radius"),
    (
        "ops.quantity.ring_opening",
        "the major radius less the minor radius",
    ),
    ("ops.quantity.sphere_radius", "the radius"),
    ("ops.blends.fillets", "fillets"),
    ("ops.blends.chamfers", "chamfers"),
];
