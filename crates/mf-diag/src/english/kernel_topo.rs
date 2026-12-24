//! English text of `mf-topo`: what the B-rep checks report.

pub(super) const ENGLISH: &[(&str, &str)] = &[
    (
        "topo.structure.too_many_entities",
        "the solid came out inconsistent: it has more parts than can be numbered. Change a size slightly and try again.",
    ),
    (
        "topo.structure.point_not_finite",
        "the solid came out inconsistent: a corner point is not a finite number. Change a size slightly and try again.",
    ),
    (
        "topo.structure.vertex_missing",
        "the solid came out inconsistent: a corner that is referred to does not exist. Change a size slightly and try again.",
    ),
    (
        "topo.structure.edge_range",
        "the solid came out inconsistent: an edge has an impossible extent. Change a size slightly and try again.",
    ),
    (
        "topo.structure.edge_missing",
        "the solid came out inconsistent: an edge that is referred to does not exist. Change a size slightly and try again.",
    ),
    (
        "topo.structure.edge_or_vertex",
        "the solid came out inconsistent: a piece of a face outline is neither an edge nor a corner. Change a size slightly and try again.",
    ),
    (
        "topo.structure.outline_missing",
        "the solid came out inconsistent: a face outline that is referred to does not exist. Change a size slightly and try again.",
    ),
    (
        "topo.structure.outline_piece_missing",
        "the solid came out inconsistent: a piece of a face outline does not exist. Change a size slightly and try again.",
    ),
    (
        "topo.structure.partner_missing",
        "the solid came out inconsistent: the other side of an edge does not exist. Change a size slightly and try again.",
    ),
    (
        "topo.structure.outline_range",
        "the solid came out inconsistent: a piece of a face outline has an impossible extent. Change a size slightly and try again.",
    ),
    (
        "topo.structure.outline_order",
        "the solid came out inconsistent: a face outline is out of order. Change a size slightly and try again.",
    ),
    (
        "topo.structure.outline_crosses",
        "the solid came out inconsistent: a face outline runs into another one. Change a size slightly and try again.",
    ),
    (
        "topo.structure.face_missing",
        "the solid came out inconsistent: a face that is referred to does not exist. Change a size slightly and try again.",
    ),
    (
        "topo.structure.outline_start",
        "the solid came out inconsistent: a face outline starts in another one. Change a size slightly and try again.",
    ),
    (
        "topo.structure.outline_stray",
        "the solid came out inconsistent: there are stray pieces of face outlines. Change a size slightly and try again.",
    ),
    (
        "topo.structure.shell_missing",
        "the solid came out inconsistent: a closed surface that is referred to does not exist. Change a size slightly and try again.",
    ),
    (
        "topo.structure.face_no_outline",
        "the solid came out inconsistent: a face has no outline. Change a size slightly and try again.",
    ),
    (
        "topo.structure.outline_other_face",
        "the solid came out inconsistent: a face outline belongs to another face. Change a size slightly and try again.",
    ),
    (
        "topo.structure.outline_twice",
        "the solid came out inconsistent: a face outline is listed twice. Change a size slightly and try again.",
    ),
    (
        "topo.structure.outline_orphan",
        "the solid came out inconsistent: a face outline belongs to no face. Change a size slightly and try again.",
    ),
    (
        "topo.structure.shell_empty",
        "the solid came out inconsistent: a closed surface has no face. Change a size slightly and try again.",
    ),
    (
        "topo.structure.face_other_shell",
        "the solid came out inconsistent: a face belongs to another closed surface. Change a size slightly and try again.",
    ),
    (
        "topo.structure.face_twice",
        "the solid came out inconsistent: a face is listed twice. Change a size slightly and try again.",
    ),
    (
        "topo.structure.face_orphan",
        "the solid came out inconsistent: a face belongs to no closed surface. Change a size slightly and try again.",
    ),
    (
        "topo.structure.outline_empty",
        "the solid came out inconsistent: a face outline is empty or has no face. Change a size slightly and try again.",
    ),
    (
        "topo.structure.outline_not_found",
        "the solid came out inconsistent: a face outline that should be kept is not there. Change a size slightly and try again.",
    ),
    (
        "topo.structure.edge_not_kept",
        "the solid came out inconsistent: an edge of a kept face was not kept. Change a size slightly and try again.",
    ),
    (
        "topo.defect.vertex_off_edge",
        "a corner lies {gap} from the end of edge {edge}. Change the sizes so that the edges meet, or loosen the document tolerance.",
    ),
    (
        "topo.defect.edge_no_length",
        "an edge has no length. Change the sizes so that no edge shrinks to a point.",
    ),
    (
        "topo.defect.vertex_unused",
        "a corner belongs to no face. Change a size slightly and try again.",
    ),
    (
        "topo.defect.edge_use_count",
        "an edge is shared by {uses} face sides instead of two. Change the sizes so that faces do not touch along a line.",
    ),
    (
        "topo.defect.pole_partner",
        "a face has a faulty tip or pole. Change a size slightly and try again.",
    ),
    (
        "topo.defect.same_way",
        "two faces disagree about which side of an edge is material. Change a size slightly and try again.",
    ),
    (
        "topo.defect.partner_missing",
        "two faces that share an edge are not joined there. Change a size slightly and try again.",
    ),
    (
        "topo.defect.partner_wrong",
        "the two faces at edge {edge} are not joined correctly. Change a size slightly and try again.",
    ),
    (
        "topo.defect.partners_same_way",
        "two faces disagree about which side of their shared edge is material. Change a size slightly and try again.",
    ),
    (
        "topo.defect.outline_bounds",
        "the extent of a face cannot be found. Change a size slightly and try again.",
    ),
    (
        "topo.defect.outline_winds_far",
        "a face wraps round its surface too many times. Keep the angle within one turn.",
    ),
    (
        "topo.defect.outline_self_crossing",
        "a face outline crosses or touches itself. Change the sizes so that no edge runs into another.",
    ),
    (
        "topo.defect.outlines_crossing",
        "two outlines of one face cross or touch. Move holes and cuts apart or away from the edges.",
    ),
    (
        "topo.defect.hole_outside",
        "a hole does not lie inside its face. Move the hole inwards or make it smaller.",
    ),
    (
        "topo.defect.name_taken",
        "two faces carry the same name. Change a size slightly and try again.",
    ),
    (
        "topo.defect.corner_pinched",
        "faces touch only at a point ({fans} separate groups meet there). Change the sizes so that they overlap or stay apart.",
    ),
    (
        "topo.defect.outline_no_seam",
        "a face goes all the way round its surface without being closed properly. Change a size slightly and try again.",
    ),
    (
        "topo.defect.outline_gap_corner",
        "a face outline jumps between two corners. Change a size slightly and try again.",
    ),
    (
        "topo.defect.outline_gap",
        "a face outline has a gap of {gap}. Change the sizes so that the edges meet, or loosen the document tolerance.",
    ),
    (
        "topo.defect.outer_direction",
        "the outside outline of a face turns the wrong way or encloses nothing. Change the profile so that it does not cross itself.",
    ),
    (
        "topo.defect.hole_direction",
        "a hole outline turns the wrong way or encloses nothing. Change the size of the hole.",
    ),
    (
        "topo.defect.off_surface",
        "an edge lies {gap} off its face. Change the sizes slightly, or loosen the document tolerance.",
    ),
    (
        "topo.defect.past_surface_end",
        "a face reaches {excess} past the end of its surface. Make the feature smaller.",
    ),
    (
        "topo.defect.faces_apart",
        "the faces of one solid piece are not joined along their edges. Make the parts overlap or keep them apart.",
    ),
    (
        "topo.defect.outline_count",
        "the faces, edges and corners do not form a closed solid. Change a size slightly and try again.",
    ),
    (
        "topo.defect.volume_failed",
        "the volume of the solid cannot be computed. Change a size slightly and try again.",
    ),
    (
        "topo.defect.void_direction",
        "an inner cavity is inside out. Change a size slightly and try again.",
    ),
    (
        "topo.defect.solid_direction",
        "the solid is inside out. Check the direction and the sign of the sizes.",
    ),
    (
        "topo.defect.cavity_outside",
        "a cavity does not lie inside the solid. Make the cut or wall thickness smaller.",
    ),
    (
        "topo.defect.no_faces",
        "nothing would be left. Make the cut smaller or check the profile.",
    ),
    (
        "topo.defect.no_outside",
        "the solid has no outside (it is inside out). Check the direction and the sign of the sizes.",
    ),
    (
        "topo.name.face_shape",
        "the file is damaged: a face name has the wrong form. Open an earlier version of the file.",
    ),
    (
        "topo.name.piece_shape",
        "the file is damaged: a face piece name has the wrong form. Open an earlier version of the file.",
    ),
    (
        "topo.name.face_short",
        "the file is damaged: a face name is incomplete. Open an earlier version of the file.",
    ),
    (
        "topo.name.face_long",
        "the file is damaged: a face name has extra entries. Open an earlier version of the file.",
    ),
    (
        "topo.name.unknown_role",
        "the file is damaged: a face name has an unknown kind; it may come from a newer version. Update the program or open an earlier version of the file.",
    ),
    (
        "topo.name.edge_order",
        "the file is damaged: an edge name is out of order. Open an earlier version of the file.",
    ),
    (
        "topo.name.corner_order",
        "the file is damaged: a corner name is out of order or empty. Open an earlier version of the file.",
    ),
    // The errors of `TopoError` that carry no reason.
    (
        "topo.invalid",
        "the result would not be a sound solid ({count} faults found). Change the sizes so that faces do not touch along a line or at a point.",
    ),
    (
        "topo.not_similarity",
        "a solid can only be moved, rotated, mirrored or scaled evenly. Correct the placement.",
    ),
    (
        "topo.nothing_to_merge",
        "there is nothing to build. Check the profile.",
    ),
    (
        "topo.mixed_kinds",
        "a solid and a surface cannot be joined. Use bodies of one kind.",
    ),
    (
        "topo.integration",
        "the solid could not be measured. Change a size slightly and try again.",
    ),
];
