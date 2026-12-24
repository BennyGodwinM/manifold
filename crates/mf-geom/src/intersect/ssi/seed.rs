//! Cells of the parameter rectangles that can hold part of the intersection,
//! subdivided until the normals in each are known well enough to say whether
//! they can be parallel there. A closed loop cannot lie in a cell where they
//! cannot.

use std::f64::consts::{FRAC_PI_2, PI};

use mf_math::{DVec2, DVec3, Interval};

use super::super::patch::{Patch, extent, patches};
use super::pair::Pair;
use super::side::Side;
use crate::error::GeomError;
use crate::limits::SolveOptions;
use crate::reasons::Reason;
use crate::surface::{ParamSurface, Surface};

/// Angle in radians by which normal cones must clear each other before the
/// surfaces are taken to cross transversely; a margin over the cone estimate.
const CONE_MARGIN: f64 = 0.05;

#[derive(Clone)]
enum Cell {
    Grid {
        u: Interval,
        v: Interval,
    },
    Patch(Box<Patch>),
    /// An analytic second operand is not subdivided.
    Whole,
}

struct Shape {
    center: DVec3,
    radius: f64,
    normal: DVec3,
    spread: f64,
}

/// A cell that may hold part of the intersection.
pub(crate) struct Leaf {
    /// Parameter rectangle on the first surface.
    pub u: Interval,
    pub v: Interval,
    /// Parameter rectangle on the second, if it was subdivided.
    pub other: Option<(Interval, Interval)>,
    /// Holds at most one arc.
    pub simple: bool,
    /// The normals may be parallel somewhere in it.
    pub may_touch: bool,
}

fn shape(side: &Side, cell: &Cell) -> Shape {
    match cell {
        Cell::Patch(q) => Shape {
            center: q.bounds.center(),
            radius: 0.5 * q.size(),
            normal: q.normal,
            spread: q.spread,
        },
        Cell::Whole => Shape {
            center: DVec3::ZERO,
            radius: 0.0,
            normal: DVec3::ZERO,
            spread: 0.0,
        },
        Cell::Grid { u, v } => {
            let (um, vm) = (u.mid(), v.mid());
            let (du, dv) = (0.5 * u.length(), 0.5 * v.length());
            let (a, b) = extents(side, *u, *v);
            let spread = match side.surface {
                Surface::Plane(_) => 0.0,
                Surface::Cylinder(_) | Surface::Cone(_) => du,
                _ => du + dv,
            };
            Shape {
                center: side.surface.eval(um, vm),
                radius: match side.surface {
                    Surface::Plane(_) => a.hypot(b),
                    _ => a + b,
                },
                normal: side.surface.normal(um, vm),
                spread,
            }
        }
    }
}

/// Half lengths in space of a grid cell in the two directions.
fn extents(side: &Side, u: Interval, v: Interval) -> (f64, f64) {
    let (du, dv) = (0.5 * u.length(), 0.5 * v.length());
    match &side.surface {
        Surface::Cylinder(c) => (c.radius() * du, dv),
        Surface::Cone(c) => {
            let r = c.radius_at(v.lo).abs().max(c.radius_at(v.hi).abs());
            (r * du, dv / c.half_angle().cos())
        }
        Surface::Sphere(s) => (s.radius() * du, s.radius() * dv),
        Surface::Torus(t) => ((t.major() + t.minor()) * du, t.minor() * dv),
        _ => (du, dv),
    }
}

fn split(side: &Side, cell: &Cell) -> Vec<Cell> {
    match cell {
        Cell::Patch(q) => q
            .split()
            .into_iter()
            .map(|p| Cell::Patch(Box::new(p)))
            .collect(),
        Cell::Whole => vec![Cell::Whole],
        Cell::Grid { u, v } => {
            let (a, b) = extents(side, *u, *v);
            let halves = |i: Interval| {
                [
                    Interval {
                        lo: i.lo,
                        hi: i.mid(),
                    },
                    Interval {
                        lo: i.mid(),
                        hi: i.hi,
                    },
                ]
            };
            if a >= b {
                halves(*u).map(|u| Cell::Grid { u, v: *v }).to_vec()
            } else {
                halves(*v).map(|v| Cell::Grid { u: *u, v }).to_vec()
            }
        }
    }
}

/// Starting cells covering a side's rectangle.
fn start(side: &Side) -> Result<Vec<Cell>, GeomError> {
    if let Surface::Nurbs(s) = &side.surface {
        let cut = s.sub_patch(side.u, side.v)?;
        return Ok(patches(&cut)
            .into_iter()
            .map(|p| Cell::Patch(Box::new(p)))
            .collect());
    }
    let pieces = |r: Interval, angular: bool| -> Vec<Interval> {
        let n = if angular {
            (r.length() / FRAC_PI_2).ceil().clamp(1.0, 8.0) as usize
        } else {
            2
        };
        let at = |i: usize| r.lo + r.length() * i as f64 / n as f64;
        (0..n)
            .map(|i| Interval {
                lo: at(i),
                hi: at(i + 1),
            })
            .collect()
    };
    let [a, b] = match side.surface {
        Surface::Plane(_) => [false, false],
        Surface::Cylinder(_) | Surface::Cone(_) => [true, false],
        _ => [true, true],
    };
    let mut out = Vec::new();
    for u in pieces(side.u, a) {
        for v in pieces(side.v, b) {
            out.push(Cell::Grid { u, v });
        }
    }
    Ok(out)
}

fn rect(side: &Side, cell: &Cell) -> (Interval, Interval) {
    match cell {
        Cell::Grid { u, v } => (*u, *v),
        Cell::Patch(q) => (q.u, q.v),
        Cell::Whole => (side.u, side.v),
    }
}

fn folded(a: DVec3, b: DVec3) -> f64 {
    a.cross(b).length().atan2(a.dot(b).abs())
}

/// All cells that may hold intersection points.
pub(crate) fn leaves(pair: &Pair, opts: &SolveOptions) -> Result<Vec<Leaf>, GeomError> {
    let [a, b] = [&pair.sides[0], &pair.sides[1]];
    let tol = pair.tol.linear;
    let second = if b.is_nurbs() {
        start(b)?
    } else {
        vec![Cell::Whole]
    };
    let mut stack: Vec<(Cell, Cell, usize)> = Vec::new();
    for p in start(a)?.into_iter().rev() {
        for q in second.iter().rev() {
            stack.push((p.clone(), q.clone(), 0));
        }
    }
    let mut out = Vec::new();
    let mut visited = 0_usize;
    while let Some((p, q, depth)) = stack.pop() {
        visited += 1;
        if visited > opts.max_cells {
            return Err(GeomError::Undecided(Reason::CellLimit {
                limit: opts.max_cells,
            }));
        }
        let s = shape(a, &p);
        let (theta, other, size) = match (&p, &q) {
            (_, Cell::Whole) => {
                let Some(f) = b.field(s.center) else { continue };
                if f.g.abs() > s.radius + tol {
                    continue;
                }
                let bend = f.bend_bound(s.radius);
                let spread = if bend == 0.0 {
                    0.0
                } else {
                    (bend * s.radius).min(PI)
                };
                (folded(s.normal, f.grad), spread, 0.0)
            }
            (Cell::Patch(x), Cell::Patch(y)) => {
                if !x.bounds.inflate(tol).intersects(&y.bounds)
                    || [x.normal, y.normal].into_iter().any(|n| {
                        let (e, f) = (extent(&x.points, n), extent(&y.points, n));
                        n != DVec3::ZERO && (e.0 - f.1 > tol || f.0 - e.1 > tol)
                    })
                {
                    continue;
                }
                (folded(x.normal, y.normal), y.spread, 0.5 * y.size())
            }
            _ => continue,
        };
        let total = s.spread + other;
        let unknown = s.normal == DVec3::ZERO;
        let transverse = !unknown && theta > total + CONE_MARGIN;
        let fine = s.spread <= 0.5 && other <= 0.5;
        let finest = s.spread <= 0.1 && other <= 0.1;
        let tiny = s.radius.max(size) <= 100.0 * tol;
        if (fine && transverse) || finest || tiny {
            let (u, v) = rect(a, &p);
            out.push(Leaf {
                u,
                v,
                other: b.is_nurbs().then(|| rect(b, &q)),
                simple: !unknown && theta > 1.5 * total + CONE_MARGIN,
                may_touch: !transverse,
            });
            continue;
        }
        if depth >= opts.max_depth {
            return Err(GeomError::Undecided(Reason::DepthLimit {
                limit: opts.max_depth,
            }));
        }
        if b.is_nurbs() && (size > s.radius || other > s.spread.max(0.5)) {
            for half in split(b, &q).into_iter().rev() {
                stack.push((p.clone(), half, depth + 1));
            }
        } else {
            for half in split(a, &p).into_iter().rev() {
                stack.push((half, q.clone(), depth + 1));
            }
        }
    }
    Ok(out)
}

/// Starting unknowns for Newton at fractions `(s, t)` of a leaf.
pub(crate) fn start_at(pair: &Pair, leaf: &Leaf, s: f64, t: f64) -> [f64; 4] {
    let uv = DVec2::new(leaf.u.lerp(s), leaf.v.lerp(t));
    let other = leaf
        .other
        .map_or(DVec2::ZERO, |(u, v)| DVec2::new(u.mid(), v.mid()));
    pair.unknowns_at(pair.sides[0].eval(uv), [uv, other])
}
