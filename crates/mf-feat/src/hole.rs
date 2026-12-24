//! Hole (as CATIA's): a turned tool about an axis normal to a planar face,
//! removed from the solid before it.
//!
//! The hole starts in the plane of the support face. `depth` is the length of
//! its full-diameter part (a counterbore or countersink included); the point of
//! a V bottom comes on top of it. Side faces are named after the feature with
//! the elements 1 (bottom), 2 (wall), 3 (counterbore floor), 4 (counterbore
//! wall) and 5 (countersink).

use std::f64::consts::{FRAC_PI_2, PI};

use mf_diag::msg;
use mf_diag::msg::{Arg, Msg};
use mf_doc::{Inputs, Value};
use mf_geom::{Curve2, Line2};
use mf_math::{DVec2, DVec3, Frame, Tol};
use mf_ops::sweep::{Profile, ProfileCurve, revolve};
use mf_sketch::Geometry;
use mf_topo::{Body, SubShapeId};

use crate::combine::CombineMode;
use crate::kernel;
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
fn support_frame(value: &Value, inputs: &Inputs, margin: f64, tol: &Tol) -> Result<Frame, Msg> {
    let wrong = || msg!("feat.hole.support");
    let Value::SubShape(r) = value else {
        return Err(wrong());
    };
    let Some(FeatureOutput::Solid(body)) = inputs.get_as::<FeatureOutput>(r.node) else {
        return Err(msg!("feat.sketch.no_solid", id = r.node.to_string()));
    };
    let SubShapeId::Face(face) = refs::resolve(body, r, margin, tol)?.id else {
        return Err(wrong());
    };
    refs::face_frame(body, face, tol)
}

/// Where the axis meets the support: the one free point of the positioning
/// sketch, or `u`, `v` in the frame of the face.
fn position(p: &Params<'_>, inputs: &Inputs, tol: &Tol, face: &Frame) -> Result<DVec3, Msg> {
    let Value::Ref(id) = p.value("position")? else {
        return Ok(face.origin + face.x * p.number("u")? + face.y * p.number("v")?);
    };
    let Some(FeatureOutput::Sketch(out)) = inputs.get_as::<FeatureOutput>(*id) else {
        return Err(msg!("feat.hole.position_not_sketch", id = id.to_string()));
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
        return Err(msg!(
            "feat.hole.one_point",
            name = name,
            count = points.len()
        ));
    };
    let at = out.frame.point_to_world(DVec3::new(at.x, at.y, 0.0));
    if (at - face.origin).dot(face.z).abs() > tol.linear {
        return Err(msg!("feat.hole.off_face"));
    }
    Ok(at)
}

/// The meridian `(radius, depth)` of the tool from the axis at the support to
/// the axis at the bottom, each segment with the element of its face.
fn meridian(p: &Params<'_>, tol: &Tol, through: Option<f64>) -> Result<Vec<(DVec2, u64)>, Msg> {
    let positive = |name: &str| {
        let v = p.number(name)?;
        if v > tol.linear {
            Ok(v)
        } else {
            Err(msg!(
                "feat.not_positive",
                name = name,
                value = Arg::Length(v)
            ))
        }
    };
    let radius = positive("diameter")? / 2.0;
    let depth = match through {
        Some(far) => far,
        None => positive("depth")?,
    };
    let deeper = |than: f64, key: &'static str| {
        if depth > than + tol.linear {
            Ok(())
        } else {
            Err(Msg::new(key))
        }
    };
    let wider = |d: f64, key: &'static str| {
        if d / 2.0 > radius + tol.linear {
            Ok(d / 2.0)
        } else {
            Err(Msg::new(key))
        }
    };
    let between = |key: &'static str| msg!(key, low = Arg::Angle(0.0), high = Arg::Angle(PI));
    // Points with the element of the segment that ends there.
    let mut points = vec![(DVec2::ZERO, 0)];
    let mut end = radius;
    match p.text("type")? {
        COUNTERBORED => {
            let wide = wider(
                positive("counterbore_diameter")?,
                "feat.hole.counterbore_narrow",
            )?;
            let floor = positive("counterbore_depth")?;
            deeper(floor, "feat.hole.counterbore_deep")?;
            points.extend([
                (DVec2::new(wide, 0.0), 0),
                (DVec2::new(wide, floor), 4),
                (DVec2::new(radius, floor), 3),
                (DVec2::new(radius, depth), 2),
            ]);
        }
        COUNTERSUNK => {
            let wide = wider(
                positive("countersink_diameter")?,
                "feat.hole.countersink_narrow",
            )?;
            let half = p.number("countersink_angle")? / 2.0;
            if half <= tol.angular || half >= FRAC_PI_2 - tol.angular {
                return Err(between("feat.hole.countersink_angle"));
            }
            let sunk = (wide - radius) / half.tan();
            deeper(sunk, "feat.hole.countersink_deep")?;
            points.extend([
                (DVec2::new(wide, 0.0), 0),
                (DVec2::new(radius, sunk), 5),
                (DVec2::new(radius, depth), 2),
            ]);
        }
        TAPERED => {
            end = radius - depth * p.number("taper_angle")?.tan();
            if end <= tol.linear {
                return Err(msg!("feat.hole.taper_closes"));
            }
            points.extend([(DVec2::new(radius, 0.0), 0), (DVec2::new(end, depth), 2)]);
        }
        _ => points.extend([(DVec2::new(radius, 0.0), 0), (DVec2::new(radius, depth), 2)]),
    }
    let tip = if through.is_none() && p.text("bottom")? == V_BOTTOM {
        let half = p.number("bottom_angle")? / 2.0;
        if half <= tol.angular || half >= FRAC_PI_2 - tol.angular {
            return Err(between("feat.hole.bottom_angle"));
        }
        end / half.tan()
    } else {
        0.0
    };
    points.push((DVec2::new(0.0, depth + tip), 1));
    Ok(points)
}

/// The turned tool in the frame whose y axis is the drilling direction.
fn turned(points: &[(DVec2, u64)], frame: Frame, tol: &Tol) -> Result<Body, Msg> {
    let closing = points.first().map(|&(at, _)| (at, 0));
    let mut outer = Vec::with_capacity(points.len());
    let mut from = None;
    for &(to, element) in points.iter().chain(closing.iter()) {
        if let Some(a) = from {
            let line = Line2::through(a, to).map_err(|e| kernel::geom(&e))?;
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
    revolve(&profile, frame, DVec2::ZERO, DVec2::Y, 0.0, 2.0 * PI, tol).map_err(|e| kernel::ops(&e))
}

fn evaluate(p: &Params<'_>, inputs: &Inputs, tol: &Tol) -> Result<FeatureOutput, Msg> {
    let previous = solid_of(inputs, inputs.previous())?.ok_or_else(|| msg!("feat.hole.nothing"))?;
    let face = support_frame(p.value("support")?, inputs, p.margin, tol)?;
    let at = position(p, inputs, tol, &face)?;
    let direction = if p.text("direction")? == REVERSED {
        face.z
    } else {
        -face.z
    };
    let frame = Frame::from_origin_zx(at, face.x.cross(direction), face.x, tol)
        .map_err(|e| kernel::frame(&e))?;
    let extent = p.text("extent")?;
    let through = match extent {
        BLIND => None,
        _ => Some(limits::beyond(&previous, at, direction, tol)?),
    };
    let points = meridian(p, tol, through)?;
    let mut tool = turned(&points, frame, tol)?.with_feature(p.node.id.0);
    if extent == UP_TO_NEXT {
        let no_prism = |_: f64, _: f64| Err(msg!("feat.hole.not_prism"));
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

/// Largest taper either way (degrees): at a right angle the wall of the hole
/// would be flat in the face.
const MAX_TAPER_DEGREES: f64 = 89.0;

fn params() -> Vec<ParamSpec> {
    let tip = 118_f64.to_radians();
    let taper = MAX_TAPER_DEGREES.to_radians();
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
