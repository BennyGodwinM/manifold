//! Puts the built-in kinds into the registry, with their English strings.

use std::sync::Arc;

use crate::context::Context;
use crate::kinds::{Builtin, builtins};
use crate::registry::{FeatureEval, FeatureRegistry};
use crate::schema::{FeatureSchema, Produces};

/// English parameter labels, by parameter name.
fn param_label(name: &str) -> &'static str {
    match name {
        "origin" => "Origin",
        "normal" => "Normal",
        "x_direction" => "X direction",
        "z_direction" => "Z direction",
        "dx" => "Length X",
        "dy" => "Length Y",
        "dz" => "Length Z",
        "radius" => "Radius",
        "height" => "Height",
        "bottom_radius" => "Bottom radius",
        "top_radius" => "Top radius",
        "major_radius" => "Major radius",
        "minor_radius" => "Minor radius",
        "profile" => "Profile",
        "placement" => "Placement",
        "support" => "Support",
        "sketch" => "Sketch",
        "loops" => "Loops",
        "length" => "Length",
        "second_length" => "Second length",
        "mirrored" => "Mirrored extent",
        "draft" => "Draft angle",
        "reverse" => "Reverse direction",
        "axis" => "Axis",
        "first_angle" => "First angle",
        "second_angle" => "Second angle",
        "limit" => "Limit",
        "limit_plane" => "Limiting plane or face",
        "offset" => "Offset",
        "reference" => "Offset from plane or face",
        "edges" => "Edges",
        "propagate" => "Propagate along tangent edges",
        "mode" => "Mode",
        "distance" => "Distance",
        "second_distance" => "Second distance",
        "angle" => "Angle",
        "position" => "Positioning sketch",
        "u" => "Position U",
        "v" => "Position V",
        "type" => "Type",
        "diameter" => "Diameter",
        "depth" => "Depth",
        "extent" => "Extent",
        "bottom" => "Bottom",
        "bottom_angle" => "Bottom angle",
        "counterbore_diameter" => "Counterbore diameter",
        "counterbore_depth" => "Counterbore depth",
        "countersink_diameter" => "Countersink diameter",
        "countersink_angle" => "Countersink angle",
        "taper_angle" => "Taper angle",
        "direction" => "Direction",
        "faces_to_remove" => "Faces to remove",
        "thickness" => "Thickness",
        "outside_thickness" => "Outside thickness",
        "other_thickness" => "Other thickness faces",
        "faces" => "Faces",
        "neutral" => "Neutral element",
        "pull" => "Pulling direction",
        other => crate::pattern::param_label(other).unwrap_or("Value"),
    }
}

/// Messages of the built-in features that depend on a number.
const ERRORS: [(&str, &str); 2] = [
    (
        "feat.error.no_profile_one",
        "the sketch has no closed profile (1 problem found)",
    ),
    (
        "feat.error.no_profile_many",
        "the sketch has no closed profile ({count} problems found)",
    ),
];

/// The container of user parameters: a node without a result.
fn register_parameters(registry: &mut FeatureRegistry) {
    let kind = mf_doc::PARAMETERS_KIND;
    let schema = FeatureSchema {
        kind: kind.to_owned(),
        label_key: format!("feat.{kind}.label"),
        icon: "parameters".to_owned(),
        category: "knowledge".to_owned(),
        params: Vec::new(),
        order_dependent: false,
        produces: Produces::Nothing,
    };
    let label = schema.label_key.clone();
    if let Err(e) = registry.register(schema, None, &[(label.as_str(), "Parameters")]) {
        log::error!("{e}");
    }
}

pub(crate) fn register_builtins(registry: &mut FeatureRegistry, context: &Arc<Context>) {
    register_parameters(registry);
    mf_diag::i18n::register(&ERRORS);
    mf_diag::i18n::register(&crate::refs::STRINGS);
    let mut all = builtins();
    all.push(crate::sketch::kind());
    all.extend(crate::sweeps::kinds());
    all.extend(crate::dress::kinds());
    all.extend(crate::dress_faces::kinds());
    all.push(crate::hole::kind());
    all.extend(crate::pattern::kinds());
    for mut k in all {
        crate::schema::declare(k.kind, &mut k.params);
        let schema = FeatureSchema {
            kind: k.kind.to_owned(),
            label_key: format!("feat.{}.label", k.kind),
            icon: k.icon.to_owned(),
            category: k.category.to_owned(),
            params: k.params,
            order_dependent: matches!(k.produces, Produces::Solid | Produces::Body),
            produces: k.produces,
        };
        let mut english = vec![(schema.label_key.clone(), k.english)];
        for p in &schema.params {
            english.push((p.label_key.clone(), param_label(&p.name)));
        }
        let english: Vec<(&str, &str)> = english.iter().map(|(a, b)| (a.as_str(), *b)).collect();
        let eval = k.function.map(|function| {
            Arc::new(Builtin {
                schema: schema.clone(),
                function,
                context: context.clone(),
            }) as Arc<dyn FeatureEval>
        });
        // Built-in kinds are distinct, so this cannot fail.
        if let Err(e) = registry.register(schema, eval, &english) {
            log::error!("{e}");
        }
    }
}
