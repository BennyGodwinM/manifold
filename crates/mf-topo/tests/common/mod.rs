//! Bodies built by hand through `BodyBuilder`, shared by the tests.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::TAU;

use mf_geom::{Circle2, Circle3, Curve2, Curve3, Cylinder, Line2, Line3, Plane, Surface};
use mf_math::{DQuat, DVec2, DVec3, Frame, Interval, Tol};
use mf_topo::{
    Body, BodyBuilder, BodyData, BodyKind, CoedgeSpec, DefectKind, EdgeId, TopoError, VertexId,
};

pub fn tol() -> Tol {
    Tol::default()
}

pub fn frame(origin: [f64; 3], q: [f64; 4]) -> Frame {
    let mut q = DQuat::from_xyzw(q[0], q[1], q[2], q[3]);
    q = if q.length() > 0.1 {
        q.normalize()
    } else {
        DQuat::IDENTITY
    };
    let x = (q * DVec3::X).normalize();
    let y0 = q * DVec3::Y;
    let y = (y0 - x * y0.dot(x)).normalize();
    Frame {
        origin: DVec3::from_array(origin),
        x,
        y,
        z: x.cross(y),
    }
}

pub fn span(lo: f64, hi: f64) -> Interval {
    Interval { lo, hi }
}

pub fn line2(a: DVec2, b: DVec2) -> (Curve2, Interval) {
    (
        Curve2::Line(Line2::through(a, b).unwrap()),
        span(0.0, a.distance(b)),
    )
}

pub fn circle2(c: DVec2, r: f64, clockwise: bool) -> (Curve2, Interval) {
    (
        Curve2::Circle(Circle2::new(c, DVec2::X, r, clockwise).unwrap()),
        span(0.0, TAU),
    )
}

pub fn use_edge(edge: EdgeId, reversed: bool, (pcurve, range): (Curve2, Interval)) -> CoedgeSpec {
    CoedgeSpec::Edge {
        edge,
        reversed,
        pcurve,
        range,
    }
}

fn line_edge(b: &mut BodyBuilder, a: (VertexId, DVec3), z: (VertexId, DVec3)) -> EdgeId {
    let l = Line3::through(a.1, z.1).unwrap();
    b.edge(Curve3::Line(l), span(0.0, a.1.distance(z.1)), a.0, z.0)
}

/// Adds the faces of a box `[o, o + d]` in `f` coordinates, optionally with a
/// round hole of radius `hole` along `z` through its middle. `inward` turns it
/// into the boundary of a cavity.
pub fn add_box(b: &mut BodyBuilder, f: Frame, o: DVec3, d: DVec3, hole: Option<f64>, inward: bool) {
    // Corner i has x from bit 0, y from bit 1, z from bit 2.
    let local = |i: usize| {
        o + DVec3::new(
            (i & 1) as f64 * d.x,
            ((i >> 1) & 1) as f64 * d.y,
            (i >> 2) as f64 * d.z,
        )
    };
    let p: Vec<DVec3> = (0..8).map(|i| f.point_to_world(local(i))).collect();
    let v: Vec<VertexId> = p.iter().map(|&p| b.vertex(p)).collect();
    let mut edges: Vec<(usize, usize, EdgeId)> = Vec::new();
    for i in 0..8 {
        for bit in [1, 2, 4] {
            if i & bit == 0 {
                let e = line_edge(b, (v[i], p[i]), (v[i | bit], p[i | bit]));
                edges.push((i, i | bit, e));
            }
        }
    }
    let c = f.point_to_world(o + DVec3::new(d.x / 2.0, d.y / 2.0, 0.0));
    let low = Frame { origin: c, ..f };
    let high = Frame {
        origin: c + f.z * d.z,
        ..f
    };
    let rims = hole.map(|r| {
        let ends = [low, high].map(|fr| {
            let at = fr.origin + fr.x * r;
            let vertex = b.vertex(at);
            let circle = Curve3::Circle(Circle3::new(fr, r).unwrap());
            (b.edge(circle, span(0.0, TAU), vertex, vertex), vertex, at)
        });
        let seam = line_edge(b, (ends[0].1, ends[0].2), (ends[1].1, ends[1].2));
        (r, [ends[0].0, ends[1].0], seam)
    });
    // Corners counter-clockwise seen from outside.
    let quads = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [1, 3, 7, 5],
        [3, 2, 6, 7],
        [2, 0, 4, 6],
    ];
    for (k, q) in quads.into_iter().enumerate() {
        let q = if inward { [q[0], q[3], q[2], q[1]] } else { q };
        let x = (p[q[1]] - p[q[0]]).normalize();
        let n = x.cross((p[q[2]] - p[q[0]]).normalize()).normalize();
        let plane = Frame {
            origin: p[q[0]],
            x,
            y: n.cross(x),
            z: n,
        };
        let uv = |w: DVec3| {
            let l = plane.point_to_local(w);
            DVec2::new(l.x, l.y)
        };
        let face = b.face(Surface::Plane(Plane::new(plane)), false, None);
        let loop_ = (0..4)
            .map(|i| {
                let (s, e) = (q[i], q[(i + 1) % 4]);
                let &(a, _, edge) = edges
                    .iter()
                    .find(|&&(a, z, _)| (a == s && z == e) || (a == e && z == s))
                    .unwrap();
                use_edge(edge, a != s, line2(uv(p[s]), uv(p[e])))
            })
            .collect();
        b.add_loop(face, loop_);
        if let Some((r, rim, _)) = rims
            && k < 2
        {
            let centre = uv(if k == 0 { low.origin } else { high.origin });
            // Looking down the normal of the bottom face the rim turns the
            // other way; its plane x is not the circle's, so set it here.
            let dir = DVec2::new(f.x.dot(plane.x), f.x.dot(plane.y)).normalize();
            let reversed = k == 1;
            let clockwise = (f.z.dot(plane.z) < 0.0) != reversed;
            let circle = Circle2::new(centre, dir, r, clockwise).unwrap();
            b.add_loop(
                face,
                vec![use_edge(
                    rim[k],
                    reversed,
                    (Curve2::Circle(circle), span(0.0, TAU)),
                )],
            );
        }
    }
    if let Some((r, rim, seam)) = rims {
        let surface = Surface::Cylinder(Cylinder::new(low, r).unwrap());
        let face = b.face(surface, true, None);
        let h = d.z;
        let at = DVec2::new;
        b.add_loop(
            face,
            vec![
                use_edge(seam, false, line2(at(0.0, 0.0), at(0.0, h))),
                use_edge(rim[1], false, line2(at(0.0, h), at(TAU, h))),
                use_edge(seam, true, line2(at(TAU, h), at(TAU, 0.0))),
                use_edge(rim[0], true, line2(at(TAU, 0.0), at(0.0, 0.0))),
            ],
        );
    }
}

pub fn try_build(f: Frame, d: DVec3, hole: Option<f64>, kind: BodyKind) -> Result<Body, TopoError> {
    let mut b = BodyBuilder::new(kind);
    add_box(&mut b, f, DVec3::ZERO, d, hole, false);
    b.build(&tol())
}

pub fn cube() -> Body {
    try_build(
        Frame::world(),
        DVec3::new(2.0, 3.0, 4.0),
        None,
        BodyKind::Solid,
    )
    .unwrap()
}

pub fn holed() -> Body {
    try_build(
        Frame::world(),
        DVec3::new(6.0, 5.0, 2.0),
        Some(1.5),
        BodyKind::Solid,
    )
    .unwrap()
}

/// A 10-cube with a 2 x 3 x 4 cavity.
pub fn hollow() -> Body {
    let mut b = BodyBuilder::new(BodyKind::Solid);
    let f = Frame::world();
    add_box(&mut b, f, DVec3::ZERO, DVec3::splat(10.0), None, false);
    add_box(
        &mut b,
        f,
        DVec3::splat(3.0),
        DVec3::new(2.0, 3.0, 4.0),
        None,
        true,
    );
    b.build(&tol()).unwrap()
}

/// Loads corrupted contents and returns the kinds of defect found.
pub fn defects(d: BodyData) -> Vec<DefectKind> {
    Body::try_from(d)
        .expect("structure is still sound")
        .check(&tol())
        .into_iter()
        .map(|d| d.kind)
        .collect()
}
