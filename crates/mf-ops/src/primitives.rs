//! Primitive solids.
//!
//! Every primitive is a checked solid built in `frame`. Every face is named
//! with feature 0 (set it with [`Body::with_feature`]), role
//! [`Role::Primitive`] and the element index listed on each function.

use std::f64::consts::{FRAC_PI_2, TAU};

use mf_geom::{
    Circle2, Circle3, Cone, Curve2, Curve3, Cylinder, Line2, Line3, Plane, Sphere, Surface, Torus,
};
use mf_math::{DVec2, DVec3, Frame, Interval, Sign, Tol, orient2d};
use mf_topo::{Body, BodyBuilder, BodyKind, CoedgeSpec, EdgeId, FaceName, Role, VertexId};

use crate::error::OpsError;

use crate::reason::{Quantity, Reason};
use mf_geom::Mm;

/// Most vertices accepted for a prism polygon.
pub const MAX_POLYGON: usize = 10_000;

pub(crate) fn bad(operation: &'static str, reason: Reason) -> OpsError {
    OpsError::InvalidInput { operation, reason }
}

pub(crate) fn geom<T>(op: &'static str, r: Result<T, mf_geom::GeomError>) -> Result<T, OpsError> {
    r.map_err(|source| OpsError::Geometry {
        operation: op,
        source,
    })
}

/// Validates a frame and returns it orthonormal to rounding, so that the
/// geometry built in it survives reloading bit for bit.
pub(crate) fn check_frame(op: &'static str, f: &Frame, tol: &Tol) -> Result<Frame, OpsError> {
    if !(tol.linear > 0.0 && tol.angular > 0.0) {
        return Err(bad(op, Reason::BadTolerance));
    }
    let unit = [f.x, f.y, f.z]
        .iter()
        .all(|a| (a.length() - 1.0).abs() <= tol.angular);
    let square = f.x.dot(f.y).abs() <= tol.angular && f.x.cross(f.y).distance(f.z) <= tol.angular;
    if unit && square && f.origin.is_finite() {
        Frame::from_origin_zx(f.origin, f.z, f.x, tol).map_err(|_| bad(op, Reason::BadFrame))
    } else {
        Err(bad(op, Reason::BadFrame))
    }
}

fn size(op: &'static str, name: Quantity, x: f64, tol: &Tol) -> Result<(), OpsError> {
    if x.is_finite() && x > tol.linear {
        Ok(())
    } else {
        Err(bad(op, Reason::MustExceedTolerance { name, value: Mm(x) }))
    }
}

fn name(element: usize) -> Option<FaceName> {
    let element = u64::try_from(element).unwrap_or(u64::MAX);
    Some(FaceName::new(0, Role::Primitive, element))
}

pub(crate) fn span(lo: f64, hi: f64) -> Interval {
    Interval { lo, hi }
}

/// Straight pcurve from `a` to `b` with length as parameter.
pub(crate) fn line2(op: &'static str, a: DVec2, b: DVec2) -> Result<(Curve2, Interval), OpsError> {
    let l = geom(op, Line2::through(a, b))?;
    Ok((Curve2::Line(l), span(0.0, a.distance(b))))
}

pub(crate) fn line3(
    op: &'static str,
    b: &mut BodyBuilder,
    (va, a): (VertexId, DVec3),
    (vb, z): (VertexId, DVec3),
) -> Result<EdgeId, OpsError> {
    let line = geom(op, Line3::through(a, z))?;
    Ok(b.edge(Curve3::Line(line), span(0.0, a.distance(z)), va, vb))
}

pub(crate) fn use_edge(
    edge: EdgeId,
    reversed: bool,
    (pcurve, range): (Curve2, Interval),
) -> CoedgeSpec {
    CoedgeSpec::Edge {
        edge,
        reversed,
        pcurve,
        range,
    }
}

pub(crate) fn degenerate(vertex: VertexId, (pcurve, range): (Curve2, Interval)) -> CoedgeSpec {
    CoedgeSpec::Degenerate {
        vertex,
        pcurve,
        range,
    }
}

pub(crate) fn finish(op: &'static str, b: BodyBuilder, tol: &Tol) -> Result<Body, OpsError> {
    b.build(tol).map_err(|source| OpsError::Topology {
        operation: op,
        source,
    })
}

/// Box with one corner at the frame origin, extending along the axes. Face
/// elements, by outward normal in the frame: 0 `-x`, 1 `+x`, 2 `-y`, 3 `+y`,
/// 4 `-z`, 5 `+z`.
pub fn block(frame: Frame, dx: f64, dy: f64, dz: f64, tol: &Tol) -> Result<Body, OpsError> {
    const OP: &str = "block";
    size(OP, Quantity::Width, dx, tol)?;
    size(OP, Quantity::Depth, dy, tol)?;
    size(OP, Quantity::Tall, dz, tol)?;
    let rect = [
        DVec2::ZERO,
        DVec2::new(dx, 0.0),
        DVec2::new(dx, dy),
        DVec2::new(0.0, dy),
    ];
    // Bottom, top, then the sides in the order of the rectangle's edges.
    extrude(OP, frame, &rect, dz, &[4, 5, 2, 1, 3, 0], tol)
}

/// Prism of a simple polygon in the frame's `xy` plane, extruded along `+z`.
/// Either winding is accepted. Face elements: 0 bottom, 1 top, `2 + i` the side
/// on polygon edge `i` (from `polygon[i]` to the next point, as given).
pub fn prism(frame: Frame, polygon: &[DVec2], height: f64, tol: &Tol) -> Result<Body, OpsError> {
    const OP: &str = "prism";
    let frame = check_frame(OP, &frame, tol)?;
    size(OP, Quantity::Height, height, tol)?;
    let ccw = simple_polygon(OP, polygon, tol)?;
    let n = ccw.len();
    let turned = ccw.first() != polygon.first();
    // Edge `k` of a turned polygon is edge `2n - 2 - k` (mod n) as given.
    let sides = (0..n).map(|k| 2 + if turned { (2 * n - 2 - k) % n } else { k });
    let elements: Vec<usize> = [0, 1].into_iter().chain(sides).collect();
    extrude(OP, frame, &ccw, height, &elements, tol)
}

/// Validates a polygon and returns it counter-clockwise.
fn simple_polygon(op: &'static str, p: &[DVec2], tol: &Tol) -> Result<Vec<DVec2>, OpsError> {
    let n = p.len();
    if !(3..=MAX_POLYGON).contains(&n) {
        return Err(bad(op, Reason::PolygonCount { limit: MAX_POLYGON }));
    }
    if p.iter().any(|q| !q.is_finite()) {
        return Err(bad(op, Reason::PolygonNotFinite));
    }
    // Every vertex must stand clear of every edge it does not belong to; this
    // covers repeated points, touching edges and edges folding back.
    for i in 0..n {
        let (a, b) = (p[i], p[(i + 1) % n]);
        if a.distance(b) <= tol.linear {
            return Err(bad(op, Reason::PolygonShortEdge { edge: i }));
        }
        for (k, &q) in p.iter().enumerate() {
            if k != i && k != (i + 1) % n && segment_distance(q, a, b) <= tol.linear {
                return Err(bad(op, Reason::PolygonVertexTouches { vertex: k, edge: i }));
            }
        }
        for j in i + 2..n {
            let (c, d) = (p[j], p[(j + 1) % n]);
            if (j + 1) % n != i && crosses(a, b, c, d) {
                return Err(bad(
                    op,
                    Reason::PolygonCross {
                        first: i,
                        second: j,
                    },
                ));
            }
        }
    }
    let area: f64 = (1..n - 1)
        .map(|i| (p[i] - p[0]).perp_dot(p[i + 1] - p[0]))
        .sum();
    let mut out = p.to_vec();
    if area < 0.0 {
        out.reverse();
    }
    Ok(out)
}

/// Proper crossing of two segments (touching is handled by distance).
fn crosses(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let opposite = |x: Sign, y: Sign| x != y && x != Sign::Zero && y != Sign::Zero;
    opposite(orient2d(a, b, c), orient2d(a, b, d)) && opposite(orient2d(c, d, a), orient2d(c, d, b))
}

fn segment_distance(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let d = b - a;
    let t = ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0);
    p.distance(a + d * t)
}

fn in_plane(f: &Frame, p: DVec3) -> DVec2 {
    let l = f.point_to_local(p);
    DVec2::new(l.x, l.y)
}

fn extrude(
    op: &'static str,
    frame: Frame,
    polygon: &[DVec2],
    height: f64,
    // Name elements of the bottom, the top, then the side on each edge.
    elements: &[usize],
    tol: &Tol,
) -> Result<Body, OpsError> {
    let frame = check_frame(op, &frame, tol)?;
    let n = polygon.len();
    let mut b = BodyBuilder::new(BodyKind::Solid);
    let ring = |z: f64| -> Vec<DVec3> {
        polygon
            .iter()
            .map(|p| frame.point_to_world(DVec3::new(p.x, p.y, z)))
            .collect()
    };
    let (low, high) = (ring(0.0), ring(height));
    let vl: Vec<VertexId> = low.iter().map(|&p| b.vertex(p)).collect();
    let vh: Vec<VertexId> = high.iter().map(|&p| b.vertex(p)).collect();
    let (mut bottom, mut top, mut up) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..n {
        let j = (i + 1) % n;
        bottom.push(line3(op, &mut b, (vl[i], low[i]), (vl[j], low[j]))?);
        top.push(line3(op, &mut b, (vh[i], high[i]), (vh[j], high[j]))?);
        up.push(line3(op, &mut b, (vl[i], low[i]), (vh[i], high[i]))?);
    }
    // Caps. The bottom frame has z down, so its y is the reverse of frame y.
    let bottom_frame = Frame {
        origin: low[0],
        x: frame.x,
        y: -frame.y,
        z: -frame.z,
    };
    let top_frame = Frame {
        origin: high[0],
        ..frame
    };
    for (rank, plane, ring, edges, reversed) in [
        (0, bottom_frame, &low, &bottom, true),
        (1, top_frame, &high, &top, false),
    ] {
        let face = b.face(
            Surface::Plane(Plane::new(plane)),
            false,
            name(elements[rank]),
        );
        let mut loop_ = Vec::with_capacity(n);
        for k in 0..n {
            let i = if reversed { n - 1 - k } else { k };
            let (mut s, mut e) = (ring[i], ring[(i + 1) % n]);
            if reversed {
                std::mem::swap(&mut s, &mut e);
            }
            let pc = line2(op, in_plane(&plane, s), in_plane(&plane, e))?;
            loop_.push(use_edge(edges[i], reversed, pc));
        }
        b.add_loop(face, loop_);
    }
    // Sides, with u along the bottom edge and v up.
    for i in 0..n {
        let j = (i + 1) % n;
        // Taken in the frame, not from world points, to stay square to z.
        let d = (polygon[j] - polygon[i]).normalize();
        let along = frame.x * d.x + frame.y * d.y;
        let side = Frame {
            origin: low[i],
            x: along,
            y: frame.z,
            z: along.cross(frame.z),
        };
        let face = b.face(
            Surface::Plane(Plane::new(side)),
            false,
            name(elements[2 + i]),
        );
        let w = low[i].distance(low[j]);
        let c = [
            DVec2::ZERO,
            DVec2::new(w, 0.0),
            DVec2::new(w, height),
            DVec2::new(0.0, height),
        ];
        let loop_ = vec![
            use_edge(bottom[i], false, line2(op, c[0], c[1])?),
            use_edge(up[j], false, line2(op, c[1], c[2])?),
            use_edge(top[i], true, line2(op, c[2], c[3])?),
            use_edge(up[i], true, line2(op, c[3], c[0])?),
        ];
        b.add_loop(face, loop_);
    }
    finish(op, b, tol)
}

/// Solid cylinder with its base centred at the frame origin and axis `z`.
/// Face elements: 0 side, 1 bottom, 2 top.
pub fn cylinder(frame: Frame, radius: f64, height: f64, tol: &Tol) -> Result<Body, OpsError> {
    const OP: &str = "cylinder";
    let frame = check_frame(OP, &frame, tol)?;
    size(OP, Quantity::SphereRadius, radius, tol)?;
    size(OP, Quantity::Height, height, tol)?;
    let side = Surface::Cylinder(geom(OP, Cylinder::new(frame, radius))?);
    revolved(OP, frame, side, [radius, radius], height, tol)
}

/// Frustum with radius `r_bottom` at the frame origin and `r_top` at `height`
/// along `z`. Either radius may be zero, giving an apex; equal radii give a
/// cylinder. Face elements: 0 side, 1 bottom, 2 top (a cap at
/// an apex is absent).
pub fn cone(
    frame: Frame,
    r_bottom: f64,
    r_top: f64,
    height: f64,
    tol: &Tol,
) -> Result<Body, OpsError> {
    const OP: &str = "cone";
    let frame = check_frame(OP, &frame, tol)?;
    size(OP, Quantity::Height, height, tol)?;
    for (name, r) in [
        (Quantity::BottomRadius, r_bottom),
        (Quantity::TopRadius, r_top),
    ] {
        if r != 0.0 {
            size(OP, name, r, tol)?;
        }
    }
    if r_bottom == 0.0 && r_top == 0.0 {
        return Err(bad(OP, Reason::BothRadiiZero));
    }
    if (r_top - r_bottom).abs() <= tol.linear {
        return cylinder(frame, r_bottom.max(r_top), height, tol);
    }
    let half_angle = (r_top - r_bottom).atan2(height);
    let side = Surface::Cone(geom(OP, Cone::new(frame, r_bottom, half_angle))?);
    revolved(OP, frame, side, [r_bottom, r_top], height, tol)
}

/// Cylinder or cone topology: a seam, up to two rim circles and two caps.
fn revolved(
    op: &'static str,
    frame: Frame,
    side: Surface,
    radii: [f64; 2],
    height: f64,
    tol: &Tol,
) -> Result<Body, OpsError> {
    let mut b = BodyBuilder::new(BodyKind::Solid);
    let heights = [0.0, height];
    let points: [DVec3; 2] =
        std::array::from_fn(|i| frame.origin + frame.x * radii[i] + frame.z * heights[i]);
    let v = points.map(|p| b.vertex(p));
    let rim_frames: [Frame; 2] = std::array::from_fn(|i| Frame {
        origin: frame.origin + frame.z * heights[i],
        ..frame
    });
    let mut rims = [None; 2];
    for i in 0..2 {
        if radii[i] > 0.0 {
            let circle = geom(op, Circle3::new(rim_frames[i], radii[i]))?;
            rims[i] = Some(b.edge(Curve3::Circle(circle), span(0.0, TAU), v[i], v[i]));
        }
    }
    let seam = line3(op, &mut b, (v[0], points[0]), (v[1], points[1]))?;

    let face = b.face(side, false, name(0));
    let at = |u: f64, i: usize| DVec2::new(u, heights[i]);
    let bottom = line2(op, at(0.0, 0), at(TAU, 0))?;
    let top = line2(op, at(TAU, 1), at(0.0, 1))?;
    let loop_ = vec![
        match rims[0] {
            Some(e) => use_edge(e, false, bottom),
            None => degenerate(v[0], bottom),
        },
        use_edge(seam, false, line2(op, at(TAU, 0), at(TAU, 1))?),
        match rims[1] {
            Some(e) => use_edge(e, true, top),
            None => degenerate(v[1], top),
        },
        use_edge(seam, true, line2(op, at(0.0, 1), at(0.0, 0))?),
    ];
    b.add_loop(face, loop_);

    for i in 0..2 {
        let Some(edge) = rims[i] else { continue };
        // The bottom cap faces down, so the rim runs clockwise in its plane
        // and the cap uses it reversed.
        let down = i == 0;
        let plane = if down {
            Frame {
                y: -frame.y,
                z: -frame.z,
                ..rim_frames[i]
            }
        } else {
            rim_frames[i]
        };
        let face = b.face(Surface::Plane(Plane::new(plane)), false, name(1 + i));
        let circle = geom(op, Circle2::new(DVec2::ZERO, DVec2::X, radii[i], false))?;
        b.add_loop(
            face,
            vec![use_edge(
                edge,
                down,
                (Curve2::Circle(circle), span(0.0, TAU)),
            )],
        );
    }
    finish(op, b, tol)
}

/// Solid sphere centred at the frame origin with its poles on the `z` axis.
/// Face element: 0.
pub fn sphere(frame: Frame, radius: f64, tol: &Tol) -> Result<Body, OpsError> {
    const OP: &str = "sphere";
    let frame = check_frame(OP, &frame, tol)?;
    size(OP, Quantity::SphereRadius, radius, tol)?;
    let surface = Surface::Sphere(geom(OP, Sphere::new(frame, radius))?);
    let mut b = BodyBuilder::new(BodyKind::Solid);
    let south = b.vertex(frame.origin - frame.z * radius);
    let north = b.vertex(frame.origin + frame.z * radius);
    let meridian = Frame {
        origin: frame.origin,
        x: frame.x,
        y: frame.z,
        z: -frame.y,
    };
    let circle = geom(OP, Circle3::new(meridian, radius))?;
    let seam = b.edge(
        Curve3::Circle(circle),
        span(-FRAC_PI_2, FRAC_PI_2),
        south,
        north,
    );
    let face = b.face(surface, false, name(0));
    // Seam pcurves use latitude as their parameter (negated going down).
    let up = geom(OP, Line2::new(DVec2::new(TAU, 0.0), DVec2::Y))?;
    let down = geom(OP, Line2::new(DVec2::ZERO, -DVec2::Y))?;
    let latitudes = span(-FRAC_PI_2, FRAC_PI_2);
    let loop_ = vec![
        degenerate(
            south,
            line2(OP, DVec2::new(0.0, -FRAC_PI_2), DVec2::new(TAU, -FRAC_PI_2))?,
        ),
        use_edge(seam, false, (Curve2::Line(up), latitudes)),
        degenerate(
            north,
            line2(OP, DVec2::new(TAU, FRAC_PI_2), DVec2::new(0.0, FRAC_PI_2))?,
        ),
        use_edge(seam, true, (Curve2::Line(down), latitudes)),
    ];
    b.add_loop(face, loop_);
    finish(OP, b, tol)
}

/// Solid ring torus about the frame `z` axis. Face element: 0.
pub fn torus(frame: Frame, major: f64, minor: f64, tol: &Tol) -> Result<Body, OpsError> {
    const OP: &str = "torus";
    let frame = check_frame(OP, &frame, tol)?;
    size(OP, Quantity::MinorRadius, minor, tol)?;
    size(OP, Quantity::MajorRadius, major, tol)?;
    size(OP, Quantity::RingOpening, major - minor, tol)?;
    let surface = Surface::Torus(geom(OP, Torus::new(frame, major, minor))?);
    let mut b = BodyBuilder::new(BodyKind::Solid);
    let v = b.vertex(frame.origin + frame.x * (major + minor));
    let equator = geom(OP, Circle3::new(frame, major + minor))?;
    let tube_frame = Frame {
        origin: frame.origin + frame.x * major,
        x: frame.x,
        y: frame.z,
        z: -frame.y,
    };
    let tube = geom(OP, Circle3::new(tube_frame, minor))?;
    let eu = b.edge(Curve3::Circle(equator), span(0.0, TAU), v, v);
    let ev = b.edge(Curve3::Circle(tube), span(0.0, TAU), v, v);
    let face = b.face(surface, false, name(0));
    let c = [
        DVec2::ZERO,
        DVec2::new(TAU, 0.0),
        DVec2::new(TAU, TAU),
        DVec2::new(0.0, TAU),
    ];
    let loop_ = vec![
        use_edge(eu, false, line2(OP, c[0], c[1])?),
        use_edge(ev, false, line2(OP, c[1], c[2])?),
        use_edge(eu, true, line2(OP, c[2], c[3])?),
        use_edge(ev, true, line2(OP, c[3], c[0])?),
    ];
    b.add_loop(face, loop_);
    finish(OP, b, tol)
}
