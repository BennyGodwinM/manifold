//! The parameter points of a face: its loops and the interior grid.

use super::*;

/// What a boundary point is, so that coincident uses become one vertex.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Key {
    Vertex(u32),
    Edge(u32, u32),
}

#[derive(Default)]
pub(super) struct Points {
    /// Parameter points, boundary first.
    pub(super) uv: Vec<DVec2>,
    /// Mesh vertex of each parameter point.
    pub(super) vertex: Vec<u32>,
    pub(super) positions: Vec<[f32; 3]>,
    /// Parameters at which the vertex normal is taken.
    pub(super) at: Vec<DVec2>,
    /// Sum of parameters on collapsed sides, for pole vertices.
    pub(super) pole: BTreeMap<u32, Vec<DVec2>>,
    pub(super) keys: BTreeMap<Key, u32>,
    /// Loop segments as pairs of parameter point indices.
    pub(super) constraints: Vec<[u32; 2]>,
}

impl Points {
    pub(super) fn keyed(&mut self, key: Key, position: [f32; 3], uv: DVec2) -> u32 {
        let next = self.positions.len() as u32;
        let v = *self.keys.entry(key).or_insert(next);
        if v == next {
            self.positions.push(position);
            self.at.push(uv);
        }
        v
    }

    pub(super) fn push(&mut self, uv: DVec2, vertex: u32) {
        self.uv.push(uv);
        self.vertex.push(vertex);
    }
}

/// Appends a loop's boundary points, shifted by `offset`, and its segments.
pub(super) fn add_loop(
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
pub(super) fn centre(uv: &[DVec2]) -> DVec2 {
    let mut lo = DVec2::INFINITY;
    let mut hi = DVec2::NEG_INFINITY;
    for &p in uv {
        lo = lo.min(p);
        hi = hi.max(p);
    }
    (lo + hi) * 0.5
}

/// A fixed scattered offset for the grid point `(row, col)`.
pub(super) fn jitter(row: usize, col: usize) -> DVec2 {
    let h = (row as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((col as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F));
    let h = h ^ (h >> 29);
    let unit = |bits: u64| (bits & 0xFFFF) as f64 / 65536.0 - 0.5;
    DVec2::new(unit(h >> 16), unit(h >> 40)) * (2.0 * JITTER)
}

/// Grid points inside the boundary and clear of it, in cell units.
/// `q` holds the boundary points in cell units, `cells` the grid size.
pub(super) fn grid_points(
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
