//! What is known about one edge being blended before its ends are looked at:
//! its two faces, convexity, sweep and cross section.

use std::f64::consts::TAU;

use mf_geom::{Curve3, ParamCurve, ParamSurface, Surface};
use mf_math::{DVec2, DVec3, Frame, Interval, Tol};
use mf_topo::{Body, CoedgeId, EdgeId, FaceId};

use super::section::{self, Profile, Section, Side};
use super::sweep::Sweep;
use super::{ChamferSpec, Cx, Shape};
use crate::error::OpsError;

use crate::reason::Reason;
use mf_geom::Mm;

/// Least angular slack of the profile tests: below it the unit vectors of two
/// faces differ by rounding alone.
const LEAST_ANGLE: f64 = 1e-9;
/// Sine of the angle between the faces of an edge below which they are tangent
/// and there is no corner to blend: the blend would be thinner than rounding.
const TANGENT_SINE: f64 = 1e-7;

pub(crate) struct Strip {
    pub edge: EdgeId,
    /// The face whose coedge runs along the edge, then the other.
    pub faces: [FaceId; 2],
    pub coedges: [CoedgeId; 2],
    pub sweep: Sweep,
    pub section: Section,
    pub corner: DVec2,
    pub profiles: [Profile; 2],
    pub convex: bool,
    pub surface: Surface,
    pub reversed: bool,
    pub rails: [Curve3; 2],
    /// Sweep parameters of the edge's start and end vertex.
    pub t: Interval,
}

impl Strip {
    pub fn closed(&self, body: &Body) -> bool {
        body.edge(self.edge).is_some_and(|e| e.start == e.end)
    }

    /// Which of the two sides is on `face`.
    pub fn side(&self, face: FaceId) -> Option<usize> {
        self.faces.iter().position(|&f| f == face)
    }
}

/// The two faces of an edge with their coedges, forward use first.
pub(crate) fn uses(body: &Body, edge: EdgeId) -> Option<([FaceId; 2], [CoedgeId; 2])> {
    let mut found: [Option<CoedgeId>; 2] = [None; 2];
    for id in body.coedge_ids() {
        let c = body.coedge(id)?;
        if c.edge == Some(edge) {
            found[usize::from(c.reversed)] = Some(id);
        }
    }
    let coedges = [found[0]?, found[1]?];
    let faces = [
        body.face_of_coedge(coedges[0])?,
        body.face_of_coedge(coedges[1])?,
    ];
    Some((faces, coedges))
}

/// Outward normal of the face of a coedge at the fraction `f` of its pcurve.
pub(crate) fn normal(body: &Body, coedge: CoedgeId, f: f64) -> Option<DVec3> {
    let c = body.coedge(coedge)?;
    let face = body.face(body.face_of_coedge(coedge)?)?;
    let uv = c.pcurve.eval(c.pcurve_range.lerp(f));
    let n = face.surface.normal(uv.x, uv.y);
    Some(if face.reversed { -n } else { n })
}

/// Whether the two faces of an edge meet without a crease.
pub(crate) fn smooth(body: &Body, edge: EdgeId, angle: f64) -> bool {
    let Some((_, [a, b])) = uses(body, edge) else {
        return false;
    };
    match (normal(body, a, 0.5), normal(body, b, 0.5)) {
        (Some(a), Some(b)) => a.cross(b).length() <= angle && a.dot(b) > 0.0,
        _ => false,
    }
}

/// The sweep along an edge, or `None` for a curve that has none.
fn sweep_of(
    cx: &Cx,
    body: &Body,
    edge: EdgeId,
) -> Result<Option<(Sweep, Interval, DVec2)>, OpsError> {
    let e = body.edge(edge).ok_or_else(|| cx.no_edge(edge))?;
    match &e.curve {
        Curve3::Line(_) => {
            let (a, b) = (e.curve.eval(e.range.lo), e.curve.eval(e.range.hi));
            let z = (b - a).normalize_or_zero();
            let x = z.any_orthonormal_vector();
            let frame = Frame {
                origin: a,
                x,
                y: z.cross(x),
                z,
            };
            Ok(Some((
                Sweep::Linear(frame),
                Interval::new(0.0, a.distance(b)),
                DVec2::ZERO,
            )))
        }
        Curve3::Circle(c) => {
            let range = if e.start == e.end {
                Interval::new(e.range.lo, e.range.lo + TAU)
            } else {
                e.range
            };
            Ok(Some((
                Sweep::Revolved(c.frame()),
                range,
                DVec2::new(c.radius(), 0.0),
            )))
        }
        _ => Ok(None),
    }
}

/// The trace of a face in the section plane of a sweep, if it has one.
fn profile(sweep: &Sweep, surface: &Surface, sense: f64, tol: &Tol) -> Option<Profile> {
    let f = sweep.frame();
    let slack = tol.angular.max(LEAST_ANGLE);
    let along = |a: DVec3| a.cross(f.z).length() <= slack;
    let on_axis = |p: DVec3| (p - f.origin).cross(f.z).length() <= tol.linear;
    match (sweep, surface) {
        (Sweep::Linear(_), Surface::Plane(s)) => {
            let n = s.frame().z;
            (n.dot(f.z).abs() <= slack).then(|| Profile::Line {
                normal: sweep.flat(n * sense, 0.0).normalize_or_zero(),
            })
        }
        (Sweep::Linear(_), Surface::Cylinder(s)) => along(s.frame().z).then(|| Profile::Circle {
            centre: sweep.coords(s.frame().origin, 0.0).1,
            radius: s.radius(),
            sign: sense,
        }),
        (Sweep::Revolved(_), Surface::Plane(s)) => {
            let n = s.frame().z;
            along(n).then(|| Profile::Line {
                normal: DVec2::new(0.0, n.dot(f.z).signum() * sense),
            })
        }
        (Sweep::Revolved(_), Surface::Cylinder(s)) => {
            (along(s.frame().z) && on_axis(s.frame().origin)).then(|| Profile::Line {
                normal: DVec2::new(sense, 0.0),
            })
        }
        (Sweep::Revolved(_), Surface::Cone(s)) => (along(s.frame().z) && on_axis(s.frame().origin))
            .then(|| {
                let up = s.frame().z.dot(f.z).signum();
                let (sin, cos) = s.half_angle().sin_cos();
                Profile::Line {
                    normal: DVec2::new(cos, -up * sin) * sense,
                }
            }),
        (Sweep::Revolved(_), Surface::Sphere(s)) => {
            on_axis(s.frame().origin).then(|| Profile::Circle {
                centre: DVec2::new(0.0, (s.frame().origin - f.origin).dot(f.z)),
                radius: s.radius(),
                sign: sense,
            })
        }
        (Sweep::Revolved(_), Surface::Torus(s)) => {
            (along(s.frame().z) && on_axis(s.frame().origin)).then(|| Profile::Circle {
                centre: DVec2::new(s.major(), (s.frame().origin - f.origin).dot(f.z)),
                radius: s.minor(),
                sign: sense,
            })
        }
        _ => None,
    }
}

/// A strip without its section, which depends on the chamfer's first face.
pub(crate) struct Draft {
    pub edge: EdgeId,
    pub faces: [FaceId; 2],
    pub coedges: [CoedgeId; 2],
    pub sweep: Sweep,
    pub t: Interval,
    corner: DVec2,
    sides: [Side; 2],
    pub convex: bool,
}

pub(crate) fn draft(cx: &Cx, body: &Body, edge: EdgeId) -> Result<Draft, OpsError> {
    let (faces, coedges) = uses(body, edge).ok_or_else(|| cx.no_edge(edge))?;
    if faces[0] == faces[1] {
        return Err(cx.invalid(Reason::SeamEdge { edge }));
    }
    let Some((sweep, t, corner)) = sweep_of(cx, body, edge)? else {
        return Err(cx.unsupported(Reason::NotLineOrCircle {
            edge,
            first: cx.describe(body, faces[0]),
            second: cx.describe(body, faces[1]),
        }));
    };
    let e = body.edge(edge).ok_or_else(|| cx.no_edge(edge))?;
    let mid = e.curve.tangent(e.range.mid());
    let t_mid = match sweep {
        Sweep::Linear(_) => 0.0,
        Sweep::Revolved(_) => e.range.mid(),
    };
    let mut sides = [Side {
        profile: Profile::Line { normal: DVec2::X },
        into: DVec2::X,
    }; 2];
    let mut normals = [DVec2::X; 2];
    for i in 0..2 {
        let face = body.face(faces[i]).ok_or_else(|| cx.no_edge(edge))?;
        let n3 = normal(body, coedges[i], 0.5).ok_or_else(|| cx.no_edge(edge))?;
        let travel = if i == 0 { mid } else { -mid };
        let sense = if face.reversed { -1.0 } else { 1.0 };
        let Some(profile) = profile(&sweep, &face.surface, sense, cx.tol) else {
            return Err(cx.unsupported(Reason::SurfacePair {
                edge,
                first: cx.describe(body, faces[0]),
                second: cx.describe(body, faces[1]),
            }));
        };
        sides[i] = Side {
            profile,
            into: sweep.flat(n3.cross(travel), t_mid).normalize_or_zero(),
        };
        normals[i] = profile.normal_at(corner);
    }
    let lean = normals[1].dot(sides[0].into);
    if lean.abs() <= TANGENT_SINE {
        return Err(cx.invalid(Reason::TangentFacesNoCorner { edge }));
    }
    Ok(Draft {
        edge,
        faces,
        coedges,
        sweep,
        t,
        corner,
        sides,
        convex: lean < 0.0,
    })
}

/// Completes a draft; `first` is the side that takes `d1` of a chamfer.
pub(crate) fn finish(
    cx: &Cx,
    body: &Body,
    d: Draft,
    shape: Shape,
    first: usize,
) -> Result<Strip, OpsError> {
    let fail = |why: Reason| {
        cx.invalid(Reason::OnEdge {
            edge: d.edge,
            first: cx.describe(body, d.faces[0]),
            second: cx.describe(body, d.faces[1]),
            cause: why.into(),
        })
    };
    let section = match shape {
        Shape::Fillet(r) => section::fillet(d.corner, &d.sides, d.convex, r, cx.tol),
        Shape::Chamfer(ChamferSpec::Distance(a)) => {
            Ok(section::chamfer(d.corner, &d.sides, d.convex, [a, a]))
        }
        Shape::Chamfer(ChamferSpec::TwoDistances(a, b)) => {
            let set = if first == 0 { [a, b] } else { [b, a] };
            Ok(section::chamfer(d.corner, &d.sides, d.convex, set))
        }
        Shape::Chamfer(ChamferSpec::DistanceAngle(a, angle)) => {
            section::chamfer_angle(d.corner, &d.sides, d.convex, first, a, angle, cx.tol)
        }
    }
    .map_err(fail)?;
    if let (Sweep::Revolved(_), section::Cut::Arc { centre, radius, .. }) = (d.sweep, section.cut)
        && centre.x <= cx.tol.linear
    {
        return Err(fail(Reason::CurvatureTooSmall {
            radius: Mm(radius),
            curvature: Mm(d.corner.x),
        }));
    }
    let (surface, reversed) = d.sweep.surface(&section, d.convex, cx.tol).map_err(|e| {
        cx.unsupported(Reason::SurfaceRefused {
            edge: d.edge,
            cause: e.into(),
        })
    })?;
    let rail = |i: usize| d.sweep.rail(section.ends[i], cx.tol).map_err(fail);
    let rails = [rail(0)?, rail(1)?];
    Ok(Strip {
        edge: d.edge,
        faces: d.faces,
        coedges: d.coedges,
        sweep: d.sweep,
        section,
        corner: d.corner,
        profiles: [d.sides[0].profile, d.sides[1].profile],
        convex: d.convex,
        surface,
        reversed,
        rails,
        t: d.t,
    })
}
