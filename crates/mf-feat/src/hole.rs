//! Hole (as CATIA's): a turned tool about an axis normal to a planar face,
//! removed from the solid before it.
//!
//! The hole starts in the plane of the support face. `depth` is the length of
//! its full-diameter part (a counterbore or countersink included); the point of
//! a V bottom comes on top of it. Side faces are named after the feature with
//! the elements 1 (bottom), 2 (wall), 3 (counterbore floor), 4 (counterbore
//! wall) and 5 (countersink).

use std::f64::consts::{FRAC_PI_2, PI};

use mf_doc::{Inputs, Value};
use mf_geom::{Curve2, Line2};
use mf_math::{DVec2, DVec3, Frame, Tol};
use mf_ops::sweep::{Profile, ProfileCurve, revolve};
use mf_sketch::Geometry;
use mf_topo::{Body, SubShapeId};

use crate::combine::CombineMode;
use crate::kinds::{Kind, Params, combined, solid_of};
use crate::limits;
use crate::refs;
use crate::registry::FeatureOutput;
use crate::schema::{ParamSpec, Produces, angle, choice, length, offset};
use crate::schema::{optional, sketch_ref, support};

/// Hole in a planar face.
pub const HOLE: &str = "part.hole";

const SIMPLE: &str = "simple";
const COUNTERBORED: &str = "counterbored";
const COUNTERSUNK: &str = "countersunk";
const TAPERED: &str = "tapered";
const BLIND: &str = "blind";
const UP_TO_NEXT: &str = "up_to_next";
const FLAT: &str = "flat";
const V_BOTTOM: &str = "v_bottom";
const REVERSED: &str = "reversed";

/// The plane of the support face, its normal pointing out of the material.
fn support_frame(value: &Value, inputs: &Inputs, margin: f64, tol: &Tol) -> Result<Frame, String> {
    let wrong = "the support of a hole must be a planar face";
    let Value::SubShape(r) = value else {
        return Err(wrong.into());
    };
    let Some(FeatureOutput::Solid(body)) = inputs.get_as::<FeatureOutput>(r.node) else {
        return Err(format!("the support feature {} has no solid", r.node));
    };
    let SubShapeId::Face(face) = refs::resolve(body, r, margin, tol)?.id else {
        return Err(wrong.into());
    };
    refs::face_frame(body, face, tol)
}

/// Where the axis meets the support: the one free point of the positioning
/// sketch, or `u`, `v` in the frame of the face.
fn position(p: &Params<'_>, inputs: &Inputs, tol: &Tol, face: &Frame) -> Result<DVec3, String> {
    let Value::Ref(id) = p.value("position")? else {
        return Ok(face.origin + face.x * p.number("u")? + face.y * p.number("v")?);
    };
    let Some(FeatureOutput::Sketch(out)) = inputs.get_as::<FeatureOutput>(*id) else {
        return Err(format!("the position {id} is not a sketch"));
    };
    // Construction geometry only dimensions the point.
    let used: std::collections::BTreeSet<_> = out
        .sketch
        .entities()
        .filter(|(_, e)| !e.construction)
        .flat_map(|(_, e)| e.geometry.points())
        .collect();
    let points: Vec<DVec2> = out
        .sketch
        .entities()
        .filter(|(id, e)| !e.construction && !used.contains(id))
        .filter_map(|(_, e)| match e.geometry {
            Geometry::Point { at } => Some(at),
            _ => None,
        })
        .collect();
    let [at] = points[..] else {
        let name = inputs.name(*id).unwrap_or("?");
        return Err(format!(
            "the positioning sketch '{name}' must hold exactly one point that is not \
             construction geometry, not {}",
            points.len()
        ));
    };
    let at = out.frame.point_to_world(DVec3::new(at.x, at.y, 0.0));
    if (at - face.origin).dot(face.z).abs() > tol.linear {
        return Err("the positioning point does not lie on the support face".into());
    }
    Ok(at)
}

/// The meridian `(radius, depth)` of the tool from the axis at the support to
/// the axis at the bottom, each segment with the element of its face.
fn meridian(p: &Params<'_>, tol: &Tol, through: Option<f64>) -> Result<Vec<(DVec2, u64)>, String> {
    let positive = |name: &str| {
        let v = p.number(name)?;
        if v > tol.linear {
            Ok(v)
        } else {
            Err(format!("{name} must be positive"))
        }
    };
    let radius = positive("diameter")? / 2.0;
    let depth = match through {
        Some(far) => far,
        None => positive("depth")?,
    };
    let deeper = |than: f64, what: &str| {
        if depth > than + tol.linear {
            Ok(())
        } else {
            Err(format!("the {what} is as deep as the hole or deeper"))
        }
    };
    let wider = |d: f64, what: &str| {
        if d / 2.0 > radius + tol.linear {
            Ok(d / 2.0)
        } else {
            Err(format!("the {what} diameter must exceed the hole diameter"))
        }
    };
    // Points with the element of the segment that ends there.
    let mut points = vec![(DVec2::ZERO, 0)];
    let mut end = radius;
    match p.text("type")? {
        COUNTERBORED => {
            let wide = wider(positive("counterbore_diameter")?, "counterbore")?;
            let floor = positive("counterbore_depth")?;
            deeper(floor, "counterbore")?;
            points.extend([
                (DVec2::new(wide, 0.0), 0),
                (DVec2::new(wide, floor), 4),
                (DVec2::new(radius, floor), 3),
                (DVec2::new(radius, depth), 2),
            ]);
        }
        COUNTERSUNK => {
            let wide = wider(positive("countersink_diameter")?, "countersink")?;
            let half = p.number("countersink_angle")? / 2.0;
            if half <= tol.angular || half >= FRAC_PI_2 - tol.angular {
                return Err("the countersink angle must be between 0 and 180 degrees".into());
            }
            let sunk = (wide - radius) / half.tan();
            deeper(sunk, "countersink")?;
            points.extend([
                (DVec2::new(wide, 0.0), 0),
                (DVec2::new(radius, sunk), 5),
                (DVec2::new(radius, depth), 2),
            ]);
        }
        TAPERED => {
            end = radius - depth * p.number("taper_angle")?.tan();
            if end <= tol.linear {
                return Err("the taper closes the hole before its end".into());
            }
            points.extend([(DVec2::new(radius, 0.0), 0), (DVec2::new(end, depth), 2)]);
        }
        _ => points.extend([(DVec2::new(radius, 0.0), 0), (DVec2::new(radius, depth), 2)]),
    }
    let tip = if through.is_none() && p.text("bottom")? == V_BOTTOM {
        let half = p.number("bottom_angle")? / 2.0;
        if half <= tol.angular || half >= FRAC_PI_2 - tol.angular {
            return Err("the bottom angle must be between 0 and 180 degrees".into());
        }
        end / half.tan()
    } else {
        0.0
    };
    points.push((DVec2::new(0.0, depth + tip), 1));
    Ok(points)
}

/// The turned tool in the frame whose y axis is the drilling direction.
fn turned(points: &[(DVec2, u64)], frame: Frame, tol: &Tol) -> Result<Body, String> {
    let closing = points.first().map(|&(at, _)| (at, 0));
    let mut outer = Vec::with_capacity(points.len());
    let mut from = None;
    for &(to, element) in points.iter().chain(closing.iter()) {
        if let Some(a) = from {
            let line = Line2::through(a, to).map_err(|e| e.to_string())?;
            outer.push(ProfileCurve {
                curve: Curve2::Line(line),
                range: mf_math::Interval {
                    lo: 0.0,
                    hi: a.distance(to),
                },
                reversed: false,
                element,
            });
        }
        from = Some(to);
    }
    let profile = Profile {
        outer,
        holes: Vec::new(),
    };
    revolve(&profile, frame, DVec2::ZERO, DVec2::Y, 0.0, 2.0 * PI, tol).map_err(|e| e.to_string())
}

fn evaluate(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, String> {
    let previous = solid_of(inputs, inputs.previous())?.ok_or("there is no solid to drill")?;
    let face = support_frame(p.value("support")?, inputs, p.margin, tol)?;
    let at = position(p, inputs, tol, &face)?;
    let direction = if p.text("direction")? == REVERSED {
        face.z
    } else {
        -face.z
    };
    let frame = Frame::from_origin_zx(at, face.x.cross(direction), face.x, tol)
        .map_err(|e| e.to_string())?;
    let extent = p.text("extent")?;
    let through = match extent {
        BLIND => None,
        _ => Some(limits::beyond(&previous, at, direction, tol)?),
    };
    let points = meridian(p, tol, through)?;
    let mut tool = turned(&points, frame, tol)?.with_feature(p.node.id.0);
    if extent == UP_TO_NEXT {
        let no_prism = |_: f64, _: f64| Err("a hole is not a prism".to_owned());
        let sweep = limits::Sweep {
            origin: at,
            direction,
            prism: &no_prism,
        };
        let parts = limits::up_to_next_material(p, tol, &previous, tool, &sweep)?;
        tool = limits::together(parts, tol)?;
    }
    combined(p, inputs, tol, tool, CombineMode::Remove)
}

fn params() -> Vec<ParamSpec> {
    let tip = 118_f64.to_radians();
    let taper = 89_f64.to_radians();
    vec![
        support(HOLE, "support"),
        optional(sketch_ref(HOLE, "position")),
        offset(HOLE, "u"),
        offset(HOLE, "v"),
        choice(HOLE, "type", &[SIMPLE, COUNTERBORED, COUNTERSUNK, TAPERED]),
        length(HOLE, "diameter", 6.0),
        length(HOLE, "depth", 10.0),
        choice(
            HOLE,
            "extent",
            &[BLIND, "through_all", "up_to_last", UP_TO_NEXT],
        ),
        choice(HOLE, "bottom", &[FLAT, V_BOTTOM]),
        angle(HOLE, "bottom_angle", tip, 0.0, PI),
        length(HOLE, "counterbore_diameter", 11.0),
        length(HOLE, "counterbore_depth", 3.0),
        length(HOLE, "countersink_diameter", 11.0),
        angle(HOLE, "countersink_angle", FRAC_PI_2, 0.0, PI),
        angle(HOLE, "taper_angle", 5_f64.to_radians(), -taper, taper),
        choice(HOLE, "direction", &["normal", REVERSED]),
    ]
}

pub(crate) fn kind() -> Kind {
    Kind {
        kind: HOLE,
        english: "Hole",
        icon: "hole",
        category: "sketch based",
        produces: Produces::Solid,
        params: params(),
        function: Some(evaluate),
    }
}
