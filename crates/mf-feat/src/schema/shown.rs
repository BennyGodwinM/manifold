//! Which parameters apply: the "shown when" rules of the built-in kinds. A
//! user interface hides a parameter whose rule does not hold; its value is
//! kept and evaluation ignores or checks it as before.

use super::ParamSpec;

/// One condition: another parameter holds one of these words. A switch holds
/// `true` or `false`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ShownWhen {
    /// The other parameter.
    pub param: &'static str,
    /// The values for which this one applies.
    pub values: &'static [&'static str],
}

const fn when(param: &'static str, values: &'static [&'static str]) -> ShownWhen {
    ShownWhen { param, values }
}

/// All of these must hold; none means always shown.
fn rules(kind: &str, name: &str) -> &'static [ShownWhen] {
    const DIMENSION: ShownWhen = when("limit", &["dimension"]);
    const UP_TO_PLANE: ShownWhen = when("limit", &["up_to_plane"]);
    const BLIND: ShownWhen = when("extent", &["blind"]);
    const ONE_WAY: ShownWhen = when("mirrored", &["false"]);
    const V: ShownWhen = when("bottom", &["v_bottom"]);
    const COUNTERBORE: ShownWhen = when("type", &["counterbored"]);
    const COUNTERSINK: ShownWhen = when("type", &["countersunk"]);
    const TAPER: ShownWhen = when("type", &["tapered"]);
    const TWO: ShownWhen = when("mode", &["two_distances"]);
    const AT_ANGLE: ShownWhen = when("mode", &["distance_angle"]);
    const SPACING: ShownWhen = when("definition", &["angular_spacing"]);
    const TOTAL: ShownWhen = when("definition", &["total_angle"]);
    match (kind, name) {
        ("part.pad" | "part.pocket", "second_length") => &[DIMENSION, ONE_WAY],
        ("part.pad" | "part.pocket", "length" | "mirrored" | "draft") => &[DIMENSION],
        ("part.pad" | "part.pocket", "limit_plane" | "offset") => &[UP_TO_PLANE],
        ("part.hole", "depth" | "bottom") => &[BLIND],
        ("part.hole", "bottom_angle") => &[BLIND, V],
        ("part.hole", "counterbore_diameter" | "counterbore_depth") => &[COUNTERBORE],
        ("part.hole", "countersink_diameter" | "countersink_angle") => &[COUNTERSINK],
        ("part.hole", "taper_angle") => &[TAPER],
        ("part.chamfer", "second_distance") => &[TWO],
        ("part.chamfer", "angle") => &[AT_ANGLE],
        ("part.circ_pattern", "angular_spacing") => &[SPACING],
        ("part.circ_pattern", "total_angle") => &[TOTAL],
        _ => &[],
    }
}

/// Puts the rules of `kind` on its parameters.
pub(crate) fn declare(kind: &str, params: &mut [ParamSpec]) {
    for param in params {
        param.shown_when = rules(kind, &param.name);
    }
}
