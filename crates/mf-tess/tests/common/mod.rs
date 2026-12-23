#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::TAU;

use mf_geom::{
    Circle2, Circle3, Curve2, Curve3, Cylinder, Line2, Line3, ParamSurface, Plane, Surface,
};
use mf_math::{DQuat, DVec2, DVec3, Frame, Interval, Tol};
use mf_ops::primitives as prim;
use mf_tess::{Mesh, TessOptions, mesh_stats, tessellate};
use mf_topo::{Body, BodyBuilder, BodyKind, CoedgeSpec, EdgeId, VertexId};

pub fn tol() -> Tol {
    Tol::default()
}

pub fn options(chord: f64) -> TessOptions {
    TessOptions {
        chord_tol: chord,
        ..TessOptions::default()
    }
}

pub fn frame(origin: [f64; 3], q: [f64; 4]) -> Frame {
    let q = DQuat::from_xyzw(q[0], q[1], q[2], q[3]);
    let q = if q.length() > 0.1 {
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

pub fn convex(n: usize, r: f64) -> Vec<DVec2> {
    (0..n)
        .map(|i| DVec2::from_angle(TAU * i as f64 / n as f64) * r)
        .collect()
}

pub fn star(n: usize, r: f64, inner: f64) -> Vec<DVec2> {
    (0..2 * n)
        .map(|i| {
            let radius = if i % 2 == 0 { r } else { r * inner };
            DVec2::from_angle(TAU * i as f64 / (2 * n) as f64) * radius
        })
        .collect()
}

pub fn l_shape(a: f64, b: f64) -> Vec<DVec2> {
    [(0.0, 0.0), (a, 0.0), (a, b), (b, b), (b, a), (0.0, a)]
        .map(|(x, y)| DVec2::new(x, y))
        .to_vec()
}

pub const KINDS: usize = 9;

/// Each primitive, sized by `s` and two ratios in `(0, 1)`.
pub fn primitive(kind: usize, f: Frame, s: f64, a: f64, b: f64) -> Body {
    let t = tol();
    let body = match kind {
        0 => prim::block(f, s, s * (0.1 + a), s * (0.1 + b), &t),
        1 => prim::cylinder(f, s * (0.1 + a), s * (0.1 + 2.0 * b), &t),
        2 => prim::cone(f, s, s * (0.1 + 0.7 * a), s * (0.1 + b), &t),
        3 => prim::cone(f, s * (0.2 + a), 0.0, s * (0.2 + b), &t),
        4 => prim::sphere(f, s * (0.2 + a), &t),
        5 => prim::torus(f, s * (1.0 + a), s * (0.1 + 0.6 * b), &t),
        6 => prim::prism(f, &convex(3 + (a * 12.0) as usize, s), s * (0.1 + b), &t),
        7 => prim::prism(f, &l_shape(s, s * (0.1 + 0.8 * a)), s * (0.1 + b), &t),
        _ => prim::prism(
            f,
            &star(3 + (a * 8.0) as usize, s, 0.2 + 0.6 * b),
            s * (0.1 + a),
            &t,
        ),
    };
    let body = body.unwrap();
    assert!(body.check(&t).is_empty());
    body
}

pub fn points(mesh: &Mesh, t: &[u32]) -> [DVec3; 3] {
    [0, 1, 2].map(|k| {
        let p = mesh.positions[t[k] as usize];
        DVec3::new(p[0].into(), p[1].into(), p[2].into())
    })
}

/// Every integrity property a mesh of a solid must have.
pub fn assert_solid(mesh: &Mesh, body: &Body) {
    let s = mesh_stats(mesh);
    assert!(s.is_watertight(), "not watertight: {s:?}");
    assert!(s.is_oriented(), "not oriented: {s:?}");
    assert_eq!(s.degenerate_triangles, 0, "{s:?}");
    assert!(s.volume > 0.0 && s.min_quality > 0.0, "{s:?}");
    assert_eq!(mesh.positions.len(), mesh.normals.len());
    assert!(
        mesh.indices
            .iter()
            .all(|&i| (i as usize) < mesh.positions.len())
    );
    for n in &mesh.normals {
        let len = DVec3::new(n[0].into(), n[1].into(), n[2].into()).length();
        assert!((len - 1.0).abs() < 1e-5, "normal length {len}");
    }
    for t in mesh.indices.as_chunks::<3>().0 {
        let p = points(mesh, t);
        let face_normal = (p[1] - p[0]).cross(p[2] - p[0]).normalize();
        for &i in t {
            let n = mesh.normals[i as usize];
            let dot = face_normal.dot(DVec3::new(n[0].into(), n[1].into(), n[2].into()));
            assert!(dot > 0.0, "normal against its triangle: {dot} at {p:?}");
        }
    }
    assert_eq!(mesh.face_ranges.len(), body.face_ids().len());
    let mut at = 0;
    for ((id, r), face) in mesh.face_ranges.iter().zip(body.face_ids()) {
        assert_eq!(*id, face);
        assert_eq!(r.start, at);
        assert!(r.end > r.start && (r.end - r.start).is_multiple_of(3));
        at = r.end;
    }
    assert_eq!(at as usize, mesh.indices.len());
    assert_eq!(mesh.edge_ranges.len(), body.edge_ids().len());
}

/// Largest distance from vertices, edge midpoints and centroids to the surface
/// of their face.
pub fn deviation(mesh: &Mesh, body: &Body) -> f64 {
    let mut worst: f64 = 0.0;
    for (id, r) in &mesh.face_ranges {
        let surface = &body.face(*id).unwrap().surface;
        for t in mesh.indices[r.start as usize..r.end as usize]
            .as_chunks::<3>()
            .0
        {
            let [a, b, c] = points(mesh, t);
            let samples = [
                a,
                b,
                c,
                (a + b) / 2.0,
                (b + c) / 2.0,
                (c + a) / 2.0,
                (a + b + c) / 3.0,
            ];
            for p in samples {
                worst = worst.max(surface.closest_point(p, &tol()).distance);
            }
        }
    }
    worst
}

pub fn mesh(body: &Body, o: &TessOptions) -> Mesh {
    tessellate(body, o).unwrap()
}

fn span(lo: f64, hi: f64) -> Interval {
    Interval { lo, hi }
}

fn line2(a: DVec2, b: DVec2) -> (Curve2, Interval) {
    (
        Curve2::Line(Line2::through(a, b).unwrap()),
        span(0.0, a.distance(b)),
    )
}

fn use_edge(edge: EdgeId, reversed: bool, (pcurve, range): (Curve2, Interval)) -> CoedgeSpec {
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

/// Prism of an outer ring (counter-clockwise) with hole rings (clockwise),
/// built by hand so that the caps carry inner loops.
pub fn holed_prism(f: Frame, rings: &[Vec<DVec2>], height: f64) -> Body {
    let mut b = BodyBuilder::new(BodyKind::Solid);
    let bottom_frame = Frame {
        origin: f.origin,
        x: f.x,
        y: -f.y,
        z: -f.z,
    };
    let top_frame = Frame {
        origin: f.origin + f.z * height,
        ..f
    };
    let bottom = b.face(Surface::Plane(Plane::new(bottom_frame)), false, None);
    let top = b.face(Surface::Plane(Plane::new(top_frame)), false, None);
    for ring in rings {
        let n = ring.len();
        let at = |i: usize, z: f64| f.point_to_world(DVec3::new(ring[i].x, ring[i].y, z));
        let low: Vec<_> = (0..n).map(|i| (b.vertex(at(i, 0.0)), at(i, 0.0))).collect();
        let high: Vec<_> = (0..n)
            .map(|i| (b.vertex(at(i, height)), at(i, height)))
            .collect();
        let below: Vec<_> = (0..n)
            .map(|i| line_edge(&mut b, low[i], low[(i + 1) % n]))
            .collect();
        let above: Vec<_> = (0..n)
            .map(|i| line_edge(&mut b, high[i], high[(i + 1) % n]))
            .collect();
        let up: Vec<_> = (0..n).map(|i| line_edge(&mut b, low[i], high[i])).collect();
        let flat = |i: usize| DVec2::new(ring[i].x, -ring[i].y);
        let loop_ = (0..n)
            .rev()
            .map(|i| use_edge(below[i], true, line2(flat((i + 1) % n), flat(i))))
            .collect();
        b.add_loop(bottom, loop_);
        let loop_ = (0..n)
            .map(|i| use_edge(above[i], false, line2(ring[i], ring[(i + 1) % n])))
            .collect();
        b.add_loop(top, loop_);
        for i in 0..n {
            let j = (i + 1) % n;
            let d = (ring[j] - ring[i]).normalize();
            let along = f.x * d.x + f.y * d.y;
            let side = Frame {
                origin: low[i].1,
                x: along,
                y: f.z,
                z: along.cross(f.z),
            };
            let face = b.face(Surface::Plane(Plane::new(side)), false, None);
            let w = ring[i].distance(ring[j]);
            let c =
                [(0.0, 0.0), (w, 0.0), (w, height), (0.0, height)].map(|(x, y)| DVec2::new(x, y));
            b.add_loop(
                face,
                vec![
                    use_edge(below[i], false, line2(c[0], c[1])),
                    use_edge(up[j], false, line2(c[1], c[2])),
                    use_edge(above[i], true, line2(c[2], c[3])),
                    use_edge(up[i], true, line2(c[3], c[0])),
                ],
            );
        }
    }
    b.build(&tol()).unwrap()
}

/// A `10 x 8 x 3` plate with a `4 x 2` rectangular through-hole.
pub fn square_holed(f: Frame) -> Body {
    let v = |x, y| DVec2::new(x, y);
    let outer = vec![v(0.0, 0.0), v(10.0, 0.0), v(10.0, 8.0), v(0.0, 8.0)];
    let hole = vec![v(3.0, 3.0), v(3.0, 5.0), v(7.0, 5.0), v(7.0, 3.0)];
    holed_prism(f, &[outer, hole], 3.0)
}

/// A plate `[0, d]` with a round through-hole of radius `r` in its middle: the
/// caps have circular inner loops and the bore is a reversed cylinder face.
pub fn round_holed(f: Frame, d: DVec3, r: f64) -> Body {
    let mut b = BodyBuilder::new(BodyKind::Solid);
    let local = |i: usize| {
        DVec3::new(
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
                let e = line_edge(&mut b, (v[i], p[i]), (v[i | bit], p[i | bit]));
                edges.push((i, i | bit, e));
            }
        }
    }
    let c = f.point_to_world(DVec3::new(d.x / 2.0, d.y / 2.0, 0.0));
    let low = Frame { origin: c, ..f };
    let high = Frame {
        origin: c + f.z * d.z,
        ..f
    };
    let ends = [low, high].map(|fr| {
        let at = fr.origin + fr.x * r;
        let vertex = b.vertex(at);
        let circle = Curve3::Circle(Circle3::new(fr, r).unwrap());
        (b.edge(circle, span(0.0, TAU), vertex, vertex), vertex, at)
    });
    let seam = line_edge(&mut b, (ends[0].1, ends[0].2), (ends[1].1, ends[1].2));
    let rim = [ends[0].0, ends[1].0];
    let quads = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [1, 3, 7, 5],
        [3, 2, 6, 7],
        [2, 0, 4, 6],
    ];
    for (k, q) in quads.into_iter().enumerate() {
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
        if k < 2 {
            let centre = uv(if k == 0 { low.origin } else { high.origin });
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
    let surface = Surface::Cylinder(Cylinder::new(low, r).unwrap());
    let face = b.face(surface, true, None);
    let at = DVec2::new;
    b.add_loop(
        face,
        vec![
            use_edge(seam, false, line2(at(0.0, 0.0), at(0.0, d.z))),
            use_edge(rim[1], false, line2(at(0.0, d.z), at(TAU, d.z))),
            use_edge(seam, true, line2(at(TAU, d.z), at(TAU, 0.0))),
            use_edge(rim[0], true, line2(at(TAU, 0.0), at(0.0, 0.0))),
        ],
    );
    b.build(&tol()).unwrap()
}

/// A cylinder side (radius 5, height 10) with a window whose pcurves are given
/// one period below the outer loop's.
pub fn windowed_cylinder(a: f64, z: f64) -> Body {
    let (r, h, height) = (5.0, 10.0, z);
    let mut b = BodyBuilder::new(BodyKind::Sheet);
    let world = Frame::world();
    let at_height = |y: f64| Frame {
        origin: DVec3::new(0.0, 0.0, y),
        ..world
    };
    let point = |u: f64, y: f64| DVec3::new(r * u.cos(), r * u.sin(), y);
    let v0 = (b.vertex(point(0.0, 0.0)), point(0.0, 0.0));
    let v1 = (b.vertex(point(0.0, h)), point(0.0, h));
    let circle = |y| Curve3::Circle(Circle3::new(at_height(y), r).unwrap());
    let low = b.edge(circle(0.0), span(0.0, TAU), v0.0, v0.0);
    let high = b.edge(circle(h), span(0.0, TAU), v1.0, v1.0);
    let seam = line_edge(&mut b, v0, v1);
    let surface = Surface::Cylinder(Cylinder::new(world, r).unwrap());
    let face = b.face(surface, false, None);
    let uv = DVec2::new;
    b.add_loop(
        face,
        vec![
            use_edge(low, false, line2(uv(0.0, 0.0), uv(TAU, 0.0))),
            use_edge(seam, false, line2(uv(TAU, 0.0), uv(TAU, h))),
            use_edge(high, true, line2(uv(TAU, h), uv(0.0, h))),
            use_edge(seam, true, line2(uv(0.0, h), uv(0.0, 0.0))),
        ],
    );
    let (u0, u1, y0, y1) = (a, a + 0.8, height, height + 3.0);
    let corner =
        [(u0, y0), (u1, y0), (u0, y1), (u1, y1)].map(|(u, y)| (b.vertex(point(u, y)), point(u, y)));
    let below = b.edge(circle(y0), span(u0, u1), corner[0].0, corner[1].0);
    let above = b.edge(circle(y1), span(u0, u1), corner[2].0, corner[3].0);
    let left = line_edge(&mut b, corner[0], corner[2]);
    let right = line_edge(&mut b, corner[1], corner[3]);
    b.add_loop(
        face,
        vec![
            use_edge(left, false, line2(uv(u0, y0), uv(u0, y1))),
            use_edge(above, false, line2(uv(u0, y1), uv(u1, y1))),
            use_edge(right, true, line2(uv(u1, y1), uv(u1, y0))),
            use_edge(below, true, line2(uv(u1, y0), uv(u0, y0))),
        ],
    );
    b.build(&tol()).unwrap()
}
