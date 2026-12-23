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
        _ => "Value",
    }
}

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
    let mut all = builtins();
    all.push(crate::sketch::kind());
    all.extend(crate::sweeps::kinds());
    for k in all {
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
