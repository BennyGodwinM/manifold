//! Signed areas, containment and orientation of loops.

use mf_geom::ParamCurve;
use mf_math::DVec2;
use mf_math::quad::gauss_legendre_rule;

use super::{Loop, Profile, ProfileEdge};

/// Order of the area quadrature: exact for the cubic splines and lines, and
/// accurate to rounding for quarter turns of conics.
const AREA_ORDER: usize = 12;
/// Polyline fineness for containment tests, relative to the loop size.
const CHORD_FRACTION: f64 = 1e-4;
const TURN_LIMIT: f64 = 0.2;
const MAX_SAMPLES: usize = 512;

/// `½∮(x dy − y dx)` over the loop, about `origin` to keep rounding small.
fn area(edges: &[ProfileEdge], origin: DVec2) -> f64 {
    let Ok((nodes, weights)) = gauss_legendre_rule(AREA_ORDER) else {
        return 0.0;
    };
    let mut total = 0.0;
    for e in edges {
        let mut part = 0.0;
        for w in e.curve.breaks(e.range).windows(2) {
            let (mid, half) = (0.5 * (w[0] + w[1]), 0.5 * (w[1] - w[0]));
            for (&n, &g) in nodes.iter().zip(weights) {
                let d = e.curve.derivs(mid + half * n);
                part += g * half * (d[0] - origin).perp_dot(d[1]);
            }
        }
        total += if e.reversed { -part } else { part };
    }
    0.5 * total
}

struct Shape {
    edges: Vec<ProfileEdge>,
    polygon: Vec<DVec2>,
    lo: DVec2,
    hi: DVec2,
    area: f64,
}

fn shape(edges: Vec<ProfileEdge>) -> Shape {
    let size = edges.iter().fold(0.0f64, |m, e| {
        let a = e.curve.eval(e.range.lo);
        let b = e.curve.eval(0.5 * (e.range.lo + e.range.hi));
        m.max(a.distance(b))
    });
    let mut polygon = Vec::new();
    for e in &edges {
        let mut t = e
            .curve
            .sample(e.range, size * CHORD_FRACTION, TURN_LIMIT, MAX_SAMPLES);
        if e.reversed {
            t.reverse();
        }
        t.pop();
        polygon.extend(t.iter().map(|&t| e.curve.eval(t)));
    }
    let origin = polygon.first().copied().unwrap_or_default();
    let lo = polygon.iter().fold(origin, |m, p| m.min(*p));
    let hi = polygon.iter().fold(origin, |m, p| m.max(*p));
    let area = area(&edges, origin);
    Shape {
        edges,
        polygon,
        lo,
        hi,
        area,
    }
}

/// Even-odd ray crossing test.
fn inside(polygon: &[DVec2], p: DVec2) -> bool {
    let mut odd = false;
    let Some(&last) = polygon.last() else {
        return false;
    };
    let mut a = last;
    for &b in polygon {
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            odd = !odd;
        }
        a = b;
    }
    odd
}

fn contains(outer: &Shape, inner: &Shape) -> bool {
    if outer.area.abs() <= inner.area.abs()
        || inner.lo.cmplt(outer.lo).any()
        || inner.hi.cmpgt(outer.hi).any()
    {
        return false;
    }
    // Majority of a few points of the inner loop, in case one touches.
    let probes: Vec<DVec2> = inner
        .edges
        .iter()
        .take(3)
        .flat_map(|e| {
            [0.31, 0.5, 0.73].map(|f| e.curve.eval(e.range.lo + f * (e.range.hi - e.range.lo)))
        })
        .collect();
    2 * probes
        .iter()
        .filter(|&&p| inside(&outer.polygon, p))
        .count()
        > probes.len()
}

/// Turns a loop the other way round if its sense is wrong.
fn oriented(mut s: Shape, ccw: bool) -> Loop {
    if (s.area > 0.0) != ccw {
        s.edges.reverse();
        for e in &mut s.edges {
            e.reversed = !e.reversed;
        }
        s.area = -s.area;
    }
    Loop {
        edges: s.edges,
        area: s.area,
    }
}

/// A loop in the sense it was chained.
pub(super) fn as_is(edges: Vec<ProfileEdge>) -> Loop {
    let s = shape(edges);
    Loop {
        edges: s.edges,
        area: s.area,
    }
}

pub(super) fn nest(loops: Vec<Vec<ProfileEdge>>) -> Vec<Profile> {
    let mut shapes: Vec<Shape> = loops.into_iter().map(shape).collect();
    shapes.sort_by_key(|s| s.edges.iter().map(|e| e.source).min());
    // Containers of each loop; the depth is their number and the parent the
    // smallest of them.
    let around: Vec<Vec<usize>> = shapes
        .iter()
        .map(|inner| {
            (0..shapes.len())
                .filter(|&o| contains(&shapes[o], inner))
                .collect()
        })
        .collect();
    let parent: Vec<Option<usize>> = around
        .iter()
        .map(|a| {
            a.iter()
                .copied()
                .min_by(|&i, &j| shapes[i].area.abs().total_cmp(&shapes[j].area.abs()))
        })
        .collect();
    let mut slot = vec![usize::MAX; shapes.len()];
    let mut outers = Vec::new();
    let mut holes = Vec::new();
    for (i, s) in shapes.into_iter().enumerate() {
        if around[i].len().is_multiple_of(2) {
            slot[i] = outers.len();
            outers.push(Profile {
                outer: oriented(s, true),
                holes: Vec::new(),
            });
        } else {
            holes.push((parent[i], oriented(s, false)));
        }
    }
    for (p, hole) in holes {
        if let Some(out) = p.and_then(|p| outers.get_mut(slot[p])) {
            out.holes.push(hole);
        }
    }
    outers
}
