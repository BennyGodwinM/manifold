//! Meshing (`mf-tess`) and drawing (`mf-render`).

pub(super) const ENGLISH: &[(&str, &str)] = &[
    (
        "tess.boundary_encloses_no_area",
        "boundary encloses no area",
    ),
    ("tess.boundary_is_not_finite", "boundary is not finite"),
    ("tess.data.bad_range", "bad range"),
    ("tess.data.ids_out_of_order", "ids out of order"),
    (
        "tess.data.incomplete_triangle_or_line",
        "incomplete triangle or line",
    ),
    ("tess.data.index_out_of_range", "index out of range"),
    (
        "tess.data.length_does_not_match_the_counts",
        "length does not match the counts",
    ),
    ("tess.data.non_finite_number", "non-finite number"),
    ("tess.data.not_mesh_data", "not mesh data"),
    (
        "tess.data.ranges_do_not_cover_the_data",
        "ranges do not cover the data",
    ),
    ("tess.data.truncated", "truncated"),
    ("tess.data.unsupported_version", "unsupported version"),
    (
        "tess.edge_curve_cannot_be_sampled",
        "edge curve cannot be sampled",
    ),
    (
        "tess.edge_point_is_not_representable",
        "edge point is not representable",
    ),
    (
        "tess.face_has_an_unbounded_parameter_range",
        "face has an unbounded parameter range",
    ),
    ("tess.face_has_no_loop", "face has no loop"),
    (
        "tess.face_has_no_parameter_extent",
        "face has no parameter extent",
    ),
    (
        "tess.loop_has_no_parameter_extent",
        "loop has no parameter extent",
    ),
    (
        "tess.loop_refers_to_missing_data",
        "loop refers to missing data",
    ),
    (
        "tess.option.a_lod_set_needs_a_level",
        "a LOD set needs a level",
    ),
    (
        "tess.option.levels_order",
        "LOD levels must be finest first",
    ),
    (
        "tess.option.angle_tol_must_lie_in_0_pi",
        "angle_tol must lie in (0, pi]",
    ),
    (
        "tess.option.chord_tol_must_be_positive_and_finite",
        "chord_tol must be positive and finite",
    ),
    (
        "tess.option.max_edge_len_must_be_positive_and_finite",
        "max_edge_len must be positive and finite",
    ),
    (
        "tess.option.max_points_per_face_must_lie_in_16_40000",
        "max_points_per_face must lie in 16..=4000000",
    ),
    (
        "tess.option.min_segments_per_circle_must_lie_in_3_40",
        "min_segments_per_circle must lie in 3..=4096",
    ),
    (
        "tess.option.reference_size_must_be_positive_and_fini",
        "reference_size must be positive and finite",
    ),
    (
        "tess.surface_point_is_not_representable",
        "surface point is not representable",
    ),
    ("tess.unknown_edge", "unknown edge"),
    ("tess.unknown_face", "unknown face"),
    ("tess.unknown_vertex", "unknown vertex"),
    ("tess.error.option", "invalid tessellation option: {cause}"),
    ("tess.error.edge", "cannot tessellate edge {edge}: {cause}"),
    ("tess.error.face", "cannot tessellate face {face}: {cause}"),
    (
        "tess.error.triangulate",
        "cannot triangulate face {face}: {cause}",
    ),
    ("tess.error.too_large", "mesh exceeds 32-bit index range"),
    ("tess.error.decode", "invalid mesh data: {cause}"),
    ("tess.cdt.not_finite", "point coordinates must be finite"),
    ("tess.cdt.bad_index", "constraint index out of range"),
    ("tess.cdt.crossing", "constraint segments cross each other"),
    ("tess.cdt.too_large", "too many points"),
    ("tess.cdt.failed", "triangulation failed to converge"),
    (
        "render.no_adapter",
        "no graphics adapter is available: {reason}",
    ),
    (
        "render.device",
        "could not create a graphics device: {reason}",
    ),
    ("render.poll", "waiting for the GPU failed: {reason}"),
    ("render.map", "could not map a readback buffer: {reason}"),
    (
        "render.map_range",
        "could not access a mapped buffer: {reason}",
    ),
    (
        "render.readback_lost",
        "the GPU did not report the result of a readback",
    ),
];
