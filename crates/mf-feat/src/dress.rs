//! Dress-up features: Edge Fillet and Chamfer. They have no tool solid: they
//! take the solid before them and return it with the chosen edges blended.

use std::sync::Arc;

use mf_doc::{Inputs, Value};
use mf_math::Tol;
use mf_ops::blend::{BlendOptions, ChamferSpec, chamfer_edges, fillet_edges};
use mf_topo::{Body, EdgeId, SubShapeId};

use crate::kinds::{Kind, Params, solid_of};
use crate::refs::Resolver;
use crate::registry::FeatureOutput;
use crate::schema::{ParamSpec, Produces, angle, choice, edges, length, switched_on};

/// Rounds edges with a constant radius.
pub const FILLET: &str = "part.fillet";
/// Cuts edges off flat.
pub const CHAMFER: &str = "part.chamfer";

const DISTANCE: &str = "distance";
const TWO_DISTANCES: &str = "two_distances";
const DISTANCE_ANGLE: &str = "distance_angle";

/// The solid before the feature and the referenced edges on it.
fn selection<'a>(
    p: &Params<'_>,
    previous: Option<&'a Arc<Body>>,
    tol: &Tol,
    what: &str,
) -> Result<(&'a Body, Vec<EdgeId>), String> {
    let body = previous.ok_or_else(|| format!("there is no solid to {what}"))?;
    let Value::SubShapes(list) = p.value("edges")? else {
        return Err("edges: expected a list of edges".into());
    };
    let count = list.items().len();
    let mut resolver = Resolver::new(body, p.margin, tol);
    let mut ids = Vec::with_capacity(count);
    for (i, r) in list.items().iter().enumerate() {
        let at = |e: String| format!("edge {} of {count}: {e}", i + 1);
        match resolver.find(r)?.id {
            SubShapeId::Edge(edge) => ids.push(edge),
            _ => return Err(at("not an edge".into())),
        }
    }
    Ok((body, ids))
}

fn options(p: &Params<'_>) -> Result<BlendOptions, String> {
    Ok(BlendOptions {
        feature: p.node.id.0,
        propagate: p.flag("propagate")?,
        ..BlendOptions::default()
    })
}

fn result(body: Result<Body, mf_ops::OpsError>) -> Result<FeatureOutput, String> {
    body.map(|b| FeatureOutput::Solid(Arc::new(b)))
        .map_err(|e| e.to_string())
}

fn fillet(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    let previous = solid_of(inputs, inputs.previous())?;
    let (body, ids) = selection(p, previous.as_ref(), tol, "fillet")?;
    let radius = p.number("radius")?;
    result(fillet_edges(body, &ids, radius, tol, &options(p)?))
}

fn chamfer(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    let previous = solid_of(inputs, inputs.previous())?;
    let (body, ids) = selection(p, previous.as_ref(), tol, "chamfer")?;
    let distance = p.number("distance")?;
    let spec = match p.text("mode")? {
        TWO_DISTANCES => ChamferSpec::TwoDistances(distance, p.number("second_distance")?),
        DISTANCE_ANGLE => ChamferSpec::DistanceAngle(distance, p.number("angle")?),
        _ => ChamferSpec::Distance(distance),
    };
    result(chamfer_edges(body, &ids, spec, tol, &options(p)?))
}

fn fillet_params() -> Vec<ParamSpec> {
    vec![
        edges(FILLET, "edges"),
        length(FILLET, "radius", 2.0),
        switched_on(FILLET, "propagate"),
    ]
}

fn chamfer_params() -> Vec<ParamSpec> {
    let half = std::f64::consts::FRAC_PI_4;
    vec![
        edges(CHAMFER, "edges"),
        choice(CHAMFER, "mode", &[DISTANCE, TWO_DISTANCES, DISTANCE_ANGLE]),
        length(CHAMFER, "distance", 1.0),
        length(CHAMFER, "second_distance", 1.0),
        angle(CHAMFER, "angle", half, 0.0, std::f64::consts::PI),
        switched_on(CHAMFER, "propagate"),
    ]
}

pub(crate) fn kinds() -> Vec<Kind> {
    let kind = |kind, english, icon, params, function| Kind {
        kind,
        english,
        icon,
        category: "dress-up",
        produces: Produces::Solid,
        params,
        function: Some(function),
    };
    vec![
        kind(
            FILLET,
            "Edge Fillet",
            "fillet",
            fillet_params(),
            fillet as crate::kinds::Function,
        ),
        kind(CHAMFER, "Chamfer", "chamfer", chamfer_params(), chamfer),
    ]
}
