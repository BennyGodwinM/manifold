//! The faces of one profile ring turned about the axis.

use std::f64::consts::{PI, TAU};

use mf_geom::{
    Circle3, Cone, Curve2, Curve3, Cylinder, Line2, Line3, NurbsCurve2, NurbsCurve3, Sphere,
    Surface, Torus,
};
use mf_math::{DVec2, Frame, Tol};
use mf_topo::{BodyBuilder, Role, VertexId};

use super::revolve::{OP, Turn, on_axis};
use super::seg::{Ring, Seg};
use super::surfaces::{circle_pcurve, revolved_nurbs};
use super::{Placed, name, oriented, planar_face};
use crate::error::OpsError;
use crate::primitives::{bad, degenerate, geom, line2, span};

use crate::reason::Reason;

/// How a profile curve becomes a face.
enum Kind {
    /// Lies on the axis: no face.
    Axis,
    /// Line square to the axis.
    Disc,
    /// Any other face, with the surface and the meridian parameters `v` at the
    /// two ends of the curve.
    Band { surface: Surface, v: [f64; 2] },
}

/// Classifies a curve, converting arcs that have no analytic surface to NURBS.
fn classify(turn: &Turn, s: &mut Seg, ends: [DVec2; 2], tol: &Tol) -> Result<Kind, OpsError> {
    let [a, z] = ends;
    if on_axis(s, tol)? {
        return Ok(Kind::Axis);
    }
    let axis = turn.axis;
    let at = |h: f64| Frame {
        origin: axis.origin + axis.z * h,
        ..axis
    };
    if s.is_line() {
        let d = z - a;
        if d.y.abs() <= tol.linear {
            return Ok(Kind::Disc);
        }
        let v = [0.0, d.y];
        let surface = if d.x.abs() <= tol.linear {
            Surface::Cylinder(geom(OP, Cylinder::new(at(a.y), a.x))?)
        } else {
            let half = (d.x / d.y).atan();
            Surface::Cone(geom(OP, Cone::new(at(a.y), a.x, half))?)
        };
        return Ok(Kind::Band { surface, v });
    }
    if let Curve2::Circle(c) = &s.curve {
        let (centre, radius) = (c.center(), c.radius());
        let sphere = centre.x.abs() <= tol.linear;
        if sphere || centre.x > radius + tol.linear {
            // Angle of the start of the arc from the radial direction.
            let start = s.start() - centre;
            let mut v0 = start.y.atan2(start.x);
            let length = s.turn() * s.range.length();
            if sphere {
                // Latitudes lie in [-pi/2, pi/2].
                let middle = v0 + 0.5 * length;
                v0 -= ((middle + PI) / TAU).floor() * TAU;
            }
            let v = [v0, v0 + length];
            let surface = if sphere {
                Surface::Sphere(geom(OP, Sphere::new(at(centre.y), radius))?)
            } else {
                Surface::Torus(geom(OP, Torus::new(at(centre.y), centre.x, radius))?)
            };
            return Ok(Kind::Band { surface, v });
        }
        s.make_nurbs(OP)?;
    }
    let Curve2::Nurbs(n) = &s.curve else {
        return Err(bad(OP, Reason::InternalProfileCurve));
    };
    // Put the end control points of a curve reaching the axis exactly on it.
    let mut points = n.points().to_vec();
    let last = points.len() - 1;
    if a.x == 0.0 {
        points[0].x = 0.0;
    }
    if z.x == 0.0 {
        points[last].x = 0.0;
    }
    let meridian = geom(
        OP,
        NurbsCurve2::new(
            n.degree(),
            n.knots().to_vec(),
            points,
            n.weights().map(<[f64]>::to_vec),
        ),
    )?;
    let surface = revolved_nurbs(&axis, &meridian, turn.angles)?;
    let v = [s.range.lo, s.range.hi];
    s.curve = Curve2::Nurbs(meridian);
    Ok(Kind::Band { surface, v })
}

/// The meridian edge of a curve at longitude `a`.
fn meridian_edge(
    b: &mut BodyBuilder,
    turn: &Turn,
    s: &Seg,
    ends: [(VertexId, DVec2); 2],
    a: f64,
) -> Result<Placed, OpsError> {
    let (curve, range) = match &s.curve {
        Curve2::Circle(c) => {
            let x = turn.vector(c.x_dir(), a);
            let y = turn.vector(c.x_dir().perp() * s.turn(), a);
            let frame = Frame {
                origin: turn.point(c.center(), a),
                x,
                y,
                z: x.cross(y),
            };
            (
                Curve3::Circle(geom(OP, Circle3::new(frame, c.radius()))?),
                s.range,
            )
        }
        Curve2::Nurbs(n) => {
            let points = n.points().iter().map(|&p| turn.point(p, a)).collect();
            let curve = geom(
                OP,
                NurbsCurve3::new(
                    n.degree(),
                    n.knots().to_vec(),
                    points,
                    n.weights().map(<[f64]>::to_vec),
                ),
            )?;
            (Curve3::Nurbs(curve), s.range)
        }
        _ => {
            let (p, q) = (turn.point(ends[0].1, a), turn.point(ends[1].1, a));
            let line = geom(OP, Line3::through(p, q))?;
            (Curve3::Line(line), span(0.0, p.distance(q)))
        }
    };
    Ok(Placed::add(b, curve, range, (ends[0].0, ends[1].0)))
}

/// Builds the faces swept by one ring. Returns the chains of meridian edges,
/// with their senses, bounding the start and end caps.
pub(super) fn ring_faces(
    b: &mut BodyBuilder,
    turn: &Turn,
    ring: &mut Ring,
    tol: &Tol,
) -> Result<[Vec<(Placed, bool)>; 2], OpsError> {
    let n = ring.segs.len();
    let points = ring.points.clone();
    let mut kinds = Vec::with_capacity(n);
    for (i, s) in ring.segs.iter_mut().enumerate() {
        kinds.push(classify(turn, s, [points[i], points[(i + 1) % n]], tol)?);
    }

    // Vertices are made only where something uses them.
    let [a0, a1] = turn.meridians();
    let used: Vec<bool> = (0..n)
        .map(|i| {
            let p = (i + n - 1) % n;
            let needs = |k: &Kind| match k {
                Kind::Axis => !turn.full,
                Kind::Disc => !turn.full || points[i].x > 0.0,
                Kind::Band { .. } => true,
            };
            needs(&kinds[i]) || needs(&kinds[p])
        })
        .collect();
    let mut vertices: Vec<[Option<VertexId>; 2]> = vec![[None; 2]; n];
    for i in 0..n {
        if !used[i] {
            continue;
        }
        let first = b.vertex(turn.point(points[i], a0));
        let second = if turn.full || points[i].x == 0.0 {
            first
        } else {
            b.vertex(turn.point(points[i], a1))
        };
        vertices[i] = [Some(first), Some(second)];
    }
    let vertex =
        |i: usize, k: usize| vertices[i][k].ok_or_else(|| bad(OP, Reason::InternalNoVertex));

    // Circles (or arcs) swept by the junctions off the axis.
    let mut circles: Vec<Option<Placed>> = Vec::with_capacity(n);
    for i in 0..n {
        let p = points[i];
        if p.x <= 0.0 || !used[i] {
            circles.push(None);
            continue;
        }
        let frame = Frame {
            origin: turn.axis.origin + turn.axis.z * p.y,
            ..turn.axis
        };
        let circle = geom(OP, Circle3::new(frame, p.x))?;
        let ends = (vertex(i, 0)?, vertex(i, 1)?);
        circles.push(Some(Placed::add(
            b,
            Curve3::Circle(circle),
            turn.angles,
            ends,
        )));
    }

    let mut caps: [Vec<(Placed, bool)>; 2] = [Vec::new(), Vec::new()];
    for i in 0..n {
        let j = (i + 1) % n;
        let s = &ring.segs[i];
        // A full disc has no meridian edge.
        let has_meridian = match kinds[i] {
            Kind::Band { .. } => true,
            Kind::Disc | Kind::Axis => !turn.full,
        };
        let mut meridians: Vec<Placed> = Vec::new();
        if has_meridian {
            let count = if turn.full || matches!(kinds[i], Kind::Axis) {
                1
            } else {
                2
            };
            for k in 0..count {
                let ends = [(vertex(i, k)?, points[i]), (vertex(j, k)?, points[j])];
                meridians.push(meridian_edge(b, turn, s, ends, turn.meridians()[k])?);
            }
        }
        if !turn.full
            && let Some(first) = meridians.first()
        {
            caps[0].push((first.clone(), false));
            caps[1].push((meridians.last().unwrap_or(first).clone(), false));
        }
        let face_name = name(Role::Side, s.element);
        match &kinds[i] {
            Kind::Axis => {}
            Kind::Disc => {
                let outward = points[j].x > points[i].x;
                let x = turn.radial(a0);
                let y = if outward {
                    -turn.tangent(a0)
                } else {
                    turn.tangent(a0)
                };
                let plane = Frame {
                    origin: turn.axis.origin + turn.axis.z * points[i].y,
                    x,
                    y,
                    z: x.cross(y),
                };
                let start = circles[i].as_ref().map(|c| (c, false));
                let end = circles[j].as_ref().map(|c| (c, true));
                let loops: Vec<Vec<(&Placed, bool)>> = if turn.full {
                    // Two loops, the larger circle first.
                    let pair = if outward { [end, start] } else { [start, end] };
                    pair.into_iter().flatten().map(|c| vec![c]).collect()
                } else {
                    let chain = [
                        start,
                        meridians.get(1).map(|m| (m, false)),
                        end,
                        meridians.first().map(|m| (m, true)),
                    ];
                    vec![chain.into_iter().flatten().collect()]
                };
                planar_face(OP, b, plane, face_name, &loops)?;
            }
            Kind::Band { surface, v } => {
                let nurbs = matches!(surface, Surface::Nurbs(_));
                let u = turn.angles;
                let face = b.face(surface.clone(), v[1] < v[0], face_name);
                let at = |u: f64, v: f64| DVec2::new(u, v);
                let around = |k: usize, vk: f64, back: bool| {
                    let junction = if k == 0 { i } else { j };
                    match &circles[junction] {
                        Some(c) => {
                            let pcurve = if nurbs {
                                circle_pcurve(u, vk, points[junction].x, tol)?
                            } else {
                                (
                                    Curve2::Line(geom(OP, Line2::new(at(0.0, vk), DVec2::X))?),
                                    u,
                                )
                            };
                            Ok::<_, OpsError>(oriented(c.id, back, pcurve))
                        }
                        None => {
                            let (from, to) = if back { (u.hi, u.lo) } else { (u.lo, u.hi) };
                            Ok(degenerate(
                                vertex(junction, 0)?,
                                line2(OP, at(from, vk), at(to, vk))?,
                            ))
                        }
                    }
                };
                let edge0 = meridians
                    .first()
                    .ok_or_else(|| bad(OP, Reason::InternalNoMeridian))?;
                let edge1 = meridians.last().unwrap_or(edge0);
                let loop_ = vec![
                    around(0, v[0], false)?,
                    oriented(edge1.id, false, line2(OP, at(u.hi, v[0]), at(u.hi, v[1]))?),
                    around(1, v[1], true)?,
                    oriented(edge0.id, true, line2(OP, at(u.lo, v[0]), at(u.lo, v[1]))?),
                ];
                b.add_loop(face, loop_);
            }
        }
    }
    Ok(caps)
}
