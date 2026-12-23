//! Triangulation of one face in its parameter space.

use std::collections::BTreeMap;
use std::f64::consts::TAU;

use mf_geom::{ParamCurve, ParamSurface, Surface};
use mf_math::{DVec2, DVec3, Interval};
use mf_topo::{Body, FaceId, LoopId};

use crate::cdt;
use crate::edges::{EdgeSamples, segments, steps_spanned};
use crate::error::TessError;
use crate::options::TessOptions;
use crate::to_f32;

/// Largest grid chord limit of a torus, as a share of its tube radius.
const TORUS_CHORD: f64 = 0.25;
/// Fewest grid cells round either way of a torus.
const TORUS_MIN_SEGMENTS: u32 = 6;
/// Share of the chord limit given to the surface grid.
const GRID_CHORD: f64 = 0.5;
/// Grid points closer than this many cells to the boundary are left out.
const CLEARANCE: f64 = 0.3;
/// Largest offset given to a grid point, in cells. A perfect grid is full of
/// cocircular points, which the exact predicates can only settle slowly.
const JITTER: f64 = 1.0 / 64.0;
/// Resolution of the scaled parameter plane, in cells. Snapping to it makes
/// points meant to be collinear exactly so.
const SNAP: f64 = (1u64 << 30) as f64;

/// Sampling density of a face.
pub(crate) struct FacePlan {
    /// Largest parameter step in `u` and `v`; `None` if the face is flat that
    /// way and needs no subdivision.
    pub step: [Option<f64>; 2],
    /// Whether the point cap made the grid coarser than asked.
    pub capped: bool,
}

/// Triangles of one face with local indices.
pub(crate) struct FaceMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

/// Parameter box of a loop with period shifts applied.
fn loop_box(body: &Body, id: LoopId) -> Option<(Interval, Interval)> {
    let mut u = Interval::EMPTY;
    let mut v = Interval::EMPTY;
    for (c, shift) in body.loop_uv(id).0 {
        let c = body.coedge(c)?;
        let b = c.pcurve.bounding_box(c.pcurve_range).ok()?;
        u = u.union(&Interval::new(b.min.x + shift.x, b.max.x + shift.x));
        v = v.union(&Interval::new(b.min.y + shift.y, b.max.y + shift.y));
    }
    (!u.is_empty() && !v.is_empty()).then_some((u, v))
}

/// Longest `du` and `dv` over a few points of the box.
fn speeds(surface: &Surface, u: Interval, v: Interval) -> DVec2 {
    let mut out = DVec2::ZERO;
    for i in 0..=4 {
        for j in 0..=4 {
            let d = surface.derivs(u.lerp(f64::from(i) / 4.0), v.lerp(f64::from(j) / 4.0));
            out = out.max(DVec2::new(d.du.length(), d.dv.length()));
        }
    }
    out
}

pub(crate) fn plan(body: &Body, id: FaceId, options: &TessOptions) -> Result<FacePlan, TessError> {
    let fail = |reason| TessError::Face { face: id, reason };
    let face = body.face(id).ok_or(fail("unknown face"))?;
    let outer = *face.loops.first().ok_or(fail("face has no loop"))?;
    let (u, v) = loop_box(body, outer).ok_or(fail("face has no parameter extent"))?;
    let extent = DVec2::new(u.length(), v.length());
    if !extent.is_finite() {
        return Err(fail("face has an unbounded parameter range"));
    }
    let surface = &face.surface;
    let flat = matches!(surface, Surface::Plane(_));
    let (mut nu, mut nv) = if flat {
        (1, 1)
    } else {
        let mut chord = GRID_CHORD * options.chord_tol;
        if let Surface::Torus(t) = surface {
            // A facet sagging further than the tube radius faces the wrong
            // way, however coarse the mesh is meant to be.
            chord = chord.min(TORUS_CHORD * t.minor());
        }
        surface.sample_counts(u, v, chord, options.angle_tol)
    };
    let turn_of = |segments: u32, sweep: f64| {
        (f64::from(segments) * sweep / TAU * (1.0 - 1e-9)).ceil() as usize
    };
    let turn = |sweep: f64| turn_of(options.min_segments_per_circle, sweep);
    match surface {
        Surface::Cylinder(_) | Surface::Cone(_) => nu = nu.max(turn(extent.x)),
        Surface::Sphere(_) | Surface::Torus(_) => {
            nu = nu.max(turn(extent.x));
            nv = nv.max(turn(extent.y));
        }
        Surface::Plane(_) | Surface::Nurbs(_) => {}
    }
    if let Some(limit) = options.max_edge_len {
        // Cell diagonals of 0.7 limit cells stay at about the limit.
        let s = speeds(surface, u, v) * extent / (0.7 * limit);
        nu = nu.max(segments(s.x, options.max_points_per_face));
        nv = nv.max(segments(s.y, options.max_points_per_face));
    }
    let cap = options.max_points_per_face as f64;
    let total = nu.max(1) as f64 * nv.max(1) as f64;
    let capped = total > cap;
    if capped {
        let shrink = (cap / total).sqrt();
        nu = ((nu as f64 * shrink) as usize).max(1);
        nv = ((nv as f64 * shrink) as usize).max(1);
        nu = nu.min(options.max_points_per_face / nv);
        nv = nv.min(options.max_points_per_face / nu.max(1));
    }
    if matches!(surface, Surface::Torus(_)) {
        // Fewer cells make facets that face away from their own normals.
        nu = nu.max(turn_of(TORUS_MIN_SEGMENTS, extent.x));
        nv = nv.max(turn_of(TORUS_MIN_SEGMENTS, extent.y));
    }
    let subdivide = !flat || options.max_edge_len.is_some();
    let step =
        |extent: f64, n: usize| (subdivide && extent > 0.0).then(|| extent / n.max(1) as f64);
    Ok(FacePlan {
        step: [step(extent.x, nu), step(extent.y, nv)],
        capped,
    })
}

/// What a boundary point is, so that coincident uses become one vertex.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Vertex(u32),
    Edge(u32, u32),
}

#[derive(Default)]
struct Points {
    /// Parameter points, boundary first.
    uv: Vec<DVec2>,
    /// Mesh vertex of each parameter point.
    vertex: Vec<u32>,
    positions: Vec<[f32; 3]>,
    /// Parameters at which the vertex normal is taken.
    at: Vec<DVec2>,
    /// Sum of parameters on collapsed sides, for pole vertices.
    pole: BTreeMap<u32, Vec<DVec2>>,
    keys: BTreeMap<Key, u32>,
    /// Loop segments as pairs of parameter point indices.
    constraints: Vec<[u32; 2]>,
}

impl Points {
    fn keyed(&mut self, key: Key, position: [f32; 3], uv: DVec2) -> u32 {
        let next = self.positions.len() as u32;
        let v = *self.keys.entry(key).or_insert(next);
        if v == next {
            self.positions.push(position);
            self.at.push(uv);
        }
        v
    }

    fn push(&mut self, uv: DVec2, vertex: u32) {
        self.uv.push(uv);
        self.vertex.push(vertex);
    }
}

/// Appends a loop's boundary points, shifted by `offset`, and its segments.
fn add_loop(
    body: &Body,
    id: LoopId,
    offset: DVec2,
    plan: &FacePlan,
    samples: &[EdgeSamples],
    options: &TessOptions,
    points: &mut Points,
) -> Option<()> {
    let first = points.uv.len();
    for (c, shift) in body.loop_uv(id).0 {
        let co = body.coedge(c)?;
        let shift = shift + offset;
        let r = co.pcurve_range;
        let eval = |g: f64| co.pcurve.eval(r.lo + (r.hi - r.lo) * g) + shift;
        if let Some(e) = co.edge {
            let edge = body.edge(e)?;
            let s = samples.get(e.index())?;
            let last = s.fractions.len() - 1;
            // All but the far end, which starts the next coedge.
            for step in 0..last {
                let i = if co.reversed { last - step } else { step };
                let f = s.fractions[i];
                let uv = eval(if co.reversed { 1.0 - f } else { f });
                let key = if i == 0 {
                    Key::Vertex(edge.start.0)
                } else if i == last {
                    Key::Vertex(edge.end.0)
                } else {
                    Key::Edge(e.0, i as u32)
                };
                let v = points.keyed(key, s.points[i], uv);
                points.push(uv, v);
            }
        } else {
            let vertex = co.vertex?;
            let position = to_f32(body.vertex(vertex)?.point);
            let n = segments(
                steps_spanned(eval, 0.0, 1.0, plan.step),
                options.max_points_per_face,
            );
            for i in 0..=n {
                let uv = eval(i as f64 / n as f64);
                let v = points.keyed(Key::Vertex(vertex.0), position, uv);
                if i < n {
                    // Segment midpoints weigh a full turn evenly.
                    let mid = eval((i as f64 + 0.5) / n as f64);
                    points.pole.entry(v).or_default().push(mid);
                }
                if i < n {
                    points.push(uv, v);
                }
            }
        }
    }
    let end = points.uv.len();
    if end - first >= 2 {
        points.constraints.extend((first..end).map(|i| {
            let next = if i + 1 == end { first } else { i + 1 };
            [i as u32, next as u32]
        }));
    }
    Some(())
}

/// Mean parameter of a range of points.
fn centre(uv: &[DVec2]) -> DVec2 {
    let mut lo = DVec2::INFINITY;
    let mut hi = DVec2::NEG_INFINITY;
    for &p in uv {
        lo = lo.min(p);
        hi = hi.max(p);
    }
    (lo + hi) * 0.5
}

/// A fixed scattered offset for the grid point `(row, col)`.
fn jitter(row: usize, col: usize) -> DVec2 {
    let h = (row as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((col as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F));
    let h = h ^ (h >> 29);
    let unit = |bits: u64| (bits & 0xFFFF) as f64 / 65536.0 - 0.5;
    DVec2::new(unit(h >> 16), unit(h >> 40)) * (2.0 * JITTER)
}

/// Grid points inside the boundary and clear of it, in cell units.
/// `q` holds the boundary points in cell units, `cells` the grid size.
fn grid_points(
    q: &[DVec2],
    constraints: &[[u32; 2]],
    size: DVec2,
    cells: [usize; 2],
) -> Vec<DVec2> {
    let [nu, nv] = cells;
    if nu < 2 || nv < 2 {
        return Vec::new();
    }
    let pitch = DVec2::new(size.x / nu as f64, size.y / nv as f64);
    let (w, h) = (nu - 1, nv - 1);
    let mut blocked = vec![false; w * h];
    let mut crossings: Vec<Vec<f64>> = vec![Vec::new(); h];
    // Grid lines (1-based, within 1..=n) covered by `lo..=hi`.
    let covered = |lo: f64, hi: f64, pitch: f64, n: usize| {
        let a = (lo / pitch).ceil().max(1.0) as usize;
        let b = (hi / pitch).floor().min(n as f64).max(0.0) as usize;
        a..=b
    };
    for &[i, j] in constraints {
        let (a, b) = (q[i as usize], q[j as usize]);
        let (lo, hi) = (a.min(b), a.max(b));
        for row in covered(lo.y, hi.y, pitch.y, h) {
            let y = row as f64 * pitch.y;
            // Half-open so that a shared end point counts once.
            if (a.y <= y) != (b.y <= y) {
                crossings[row - 1].push(a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y));
            }
        }
        let d = b - a;
        let len2 = d.length_squared();
        for row in covered(lo.y - CLEARANCE, hi.y + CLEARANCE, pitch.y, h) {
            let y = row as f64 * pitch.y;
            // Only the part of the segment near this row can matter.
            let (mut x0, mut x1) = (lo.x, hi.x);
            if d.y != 0.0 {
                let t0 = ((y - CLEARANCE - a.y) / d.y).clamp(0.0, 1.0);
                let t1 = ((y + CLEARANCE - a.y) / d.y).clamp(0.0, 1.0);
                let (p, r) = (a.x + d.x * t0, a.x + d.x * t1);
                (x0, x1) = (p.min(r), p.max(r));
            }
            for col in covered(x0 - CLEARANCE, x1 + CLEARANCE, pitch.x, w) {
                let p = DVec2::new(col as f64 * pitch.x, y);
                let t = if len2 > 0.0 {
                    ((p - a).dot(d) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                if p.distance(a + d * t) < CLEARANCE {
                    blocked[(row - 1) * w + col - 1] = true;
                }
            }
        }
    }
    let mut out = Vec::new();
    for (row, xs) in crossings.iter_mut().enumerate() {
        xs.sort_by(f64::total_cmp);
        let y = (row + 1) as f64 * pitch.y;
        for pair in xs.as_chunks::<2>().0 {
            for col in covered(pair[0], pair[1], pitch.x, w) {
                if !blocked[row * w + col - 1] {
                    out.push(DVec2::new(col as f64 * pitch.x, y) + jitter(row, col));
                }
            }
        }
    }
    out
}

pub(crate) fn mesh_face(
    body: &Body,
    id: FaceId,
    plan: &FacePlan,
    samples: &[EdgeSamples],
    options: &TessOptions,
) -> Result<FaceMesh, TessError> {
    let fail = |reason| TessError::Face { face: id, reason };
    let face = body.face(id).ok_or(fail("unknown face"))?;
    let surface = &face.surface;
    let mut points = Points::default();
    let mut outer_centre = DVec2::ZERO;
    for (k, &l) in face.loops.iter().enumerate() {
        let mut offset = DVec2::ZERO;
        if k > 0 {
            // Bring a hole into the same period as the outer loop.
            let (u, v) = loop_box(body, l).ok_or(fail("loop has no parameter extent"))?;
            let gap = outer_centre - DVec2::new(u.mid(), v.mid());
            let whole = |g: f64, p: Option<f64>| p.map_or(0.0, |p| (g / p).round() * p);
            offset = DVec2::new(
                whole(gap.x, surface.period_u()),
                whole(gap.y, surface.period_v()),
            );
        }
        add_loop(body, l, offset, plan, samples, options, &mut points)
            .ok_or(fail("loop refers to missing data"))?;
        if k == 0 {
            outer_centre = centre(&points.uv);
        }
    }
    let boundary = points.uv.len();
    if points.uv.iter().any(|p| !p.is_finite()) {
        return Err(fail("boundary is not finite"));
    }
    let mut lo = DVec2::INFINITY;
    let mut hi = DVec2::NEG_INFINITY;
    for &p in &points.uv {
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let extent = hi - lo;
    if !(extent.x > 0.0 && extent.y > 0.0) {
        return Err(fail("boundary encloses no area"));
    }
    // Cell units: one grid cell is a unit square, which is the metric in which
    // the approximation error is the same in all directions. Planes keep a
    // uniform scale.
    let flat = matches!(surface, Surface::Plane(_));
    let cells = [0, 1]
        .map(|k| plan.step[k].map_or(1, |s| segments(extent[k] / s, options.max_points_per_face)));
    let pitch = extent / DVec2::new(cells[0] as f64, cells[1] as f64);
    let scale = if !flat {
        pitch
    } else if cells == [1, 1] {
        DVec2::splat(extent.x.max(extent.y))
    } else {
        DVec2::splat(pitch.x.min(pitch.y))
    };
    let snap = |p: DVec2| (p * SNAP).round() / SNAP;
    let mut q: Vec<DVec2> = points.uv.iter().map(|&p| snap((p - lo) / scale)).collect();
    let interior = grid_points(&q, &points.constraints, extent / scale, cells);
    for g in interior {
        let g = snap(g);
        let uv = lo + g * scale;
        let v = points.positions.len() as u32;
        points.positions.push(to_f32(surface.eval(uv.x, uv.y)));
        points.at.push(uv);
        points.push(uv, v);
        q.push(g);
    }
    let cdt = cdt::triangulate_from(&q, &points.constraints, boundary)
        .map_err(|source| TessError::Triangulation { face: id, source })?;
    let mut triangles = Vec::with_capacity(cdt.triangles.len());
    for (t, &inside) in cdt.triangles.iter().zip(&cdt.inside) {
        if !inside {
            continue;
        }
        let mut v = t.map(|i| points.vertex[i as usize]);
        let p = v.map(|i| points.positions[i as usize]);
        // Collapsed by a pole (or by rounding to f32).
        if p[0] == p[1] || p[1] == p[2] || p[2] == p[0] {
            continue;
        }
        if face.reversed {
            v.swap(1, 2);
        }
        triangles.push(v);
    }

    // Keep only vertices that some triangle uses.
    let mut remap = vec![u32::MAX; points.positions.len()];
    let mut positions = Vec::with_capacity(points.positions.len());
    let mut used = Vec::with_capacity(points.positions.len());
    for t in &mut triangles {
        for i in t {
            let old = *i as usize;
            if remap[old] == u32::MAX {
                remap[old] = positions.len() as u32;
                positions.push(points.positions[old]);
                used.push(old as u32);
            }
            *i = remap[old];
        }
    }
    let sign = if face.reversed { -1.0 } else { 1.0 };
    let mut fallback: Option<Vec<DVec3>> = None;
    let normals: Vec<[f32; 3]> = used
        .iter()
        .enumerate()
        .map(|(new, &old)| {
            let n = match points.pole.get(&old) {
                Some(uvs) => pole_normal(surface, uvs, lo + extent * 0.5),
                None => {
                    let uv = points.at[old as usize];
                    surface.normal(uv.x, uv.y)
                }
            };
            let n = (n * sign).try_normalize().unwrap_or_else(|| {
                // No surface normal here: average the triangles around it.
                let sums = fallback.get_or_insert_with(|| triangle_sums(&positions, &triangles));
                sums[new].try_normalize().unwrap_or(DVec3::Z)
            });
            to_f32(n)
        })
        .collect();
    if positions.iter().flatten().any(|x| !x.is_finite()) {
        return Err(fail("surface point is not representable"));
    }
    Ok(FaceMesh {
        positions,
        normals,
        triangles,
    })
}

/// Mean of the limit normals round a collapsed side, each taken a hair inside
/// the face.
fn pole_normal(surface: &Surface, uvs: &[DVec2], inside: DVec2) -> DVec3 {
    const NUDGE: f64 = 1e-6;
    uvs.iter()
        .map(|&p| {
            // Only move across the collapsed side, not along it.
            let q = DVec2::new(p.x, p.y + (inside.y - p.y) * NUDGE);
            surface.normal(q.x, q.y)
        })
        .sum::<DVec3>()
        / uvs.len().max(1) as f64
}

fn triangle_sums(positions: &[[f32; 3]], triangles: &[[u32; 3]]) -> Vec<DVec3> {
    let mut sums = vec![DVec3::ZERO; positions.len()];
    for t in triangles {
        let p = t.map(|i| crate::to_dvec(positions[i as usize]));
        let n = (p[1] - p[0]).cross(p[2] - p[0]);
        for &i in t {
            sums[i as usize] += n;
        }
    }
    sums
}
