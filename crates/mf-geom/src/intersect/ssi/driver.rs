//! Ordering of the operands, choice of method and the general method.

use mf_math::{DVec2, DVec3, Interval, Tol};

use super::clip::finish;
use super::coaxial::{self, Closed};
use super::output::{fit, pieces};
use super::pair::{Mode, Pair};
use super::seed::{Leaf, leaves, start_at};
use super::side::{Side, make_finite};
use super::touch::Contact;
use super::tracer::Tracer;
use super::{Coincidence, ContactPoint, SurfaceSurface, plane};
use crate::curve::Curve3;
use crate::error::GeomError;
use crate::limits::SolveOptions;
use crate::reasons::Reason;
use crate::surface::{ParamSurface, Surface};

/// Largest sine of the angle between the normals of two surfaces that lie on
/// each other; coarse because the points only agree to the tolerance.
const SAME_NORMAL: f64 = 1e-4;
/// Rounding allowance on the edge of a cell, relative to the parameter.
const CELL_EDGE_SLACK: f64 = 1e-9;
/// Grid points per direction of the coincidence test; a fixed probe whose
/// answer is confirmed by the marching.
const COINCIDENCE_SAMPLES: u32 = 9;

type Operand<'a> = (&'a Surface, (Interval, Interval));

pub(crate) fn intersect(
    a: Operand,
    b: Operand,
    tol: &Tol,
    opts: &SolveOptions,
    closed: bool,
) -> Result<SurfaceSurface, GeomError> {
    let a = Side::new(a.0, a.1, tol)?;
    let b = Side::new(b.0, b.1, tol)?;
    // A fixed order makes swapping the operands give the same curves.
    let key = |s: &Side| format!("{:?}{:?}{:?}", s.surface, s.u, s.v);
    let swapped = (b.rank(), key(&b)) > (a.rank(), key(&a));
    let sides = if swapped { [b, a] } else { [a, b] };
    let mut out = match closed_form(&sides, tol, closed)? {
        Some(found) => assemble(&sides, found, tol, opts)?,
        None => general(sides, tol, opts)?,
    };
    if swapped {
        for c in &mut out.curves {
            std::mem::swap(&mut c.pcurve_a, &mut c.pcurve_b);
            std::mem::swap(&mut c.range_a, &mut c.range_b);
        }
        for p in &mut out.points {
            std::mem::swap(&mut p.uv_a, &mut p.uv_b);
        }
    }
    Ok(out)
}

fn closed_form(sides: &[Side; 2], tol: &Tol, closed: bool) -> Result<Option<Closed>, GeomError> {
    if !closed {
        return Ok(None);
    }
    let [a, b] = sides;
    // The plane, if any, sorts second.
    match (&b.surface, &a.surface) {
        (Surface::Plane(p), other) => plane::solve(p, other, sides, tol),
        (x, y) => coaxial::solve(x, y, tol),
    }
}

fn contact(sides: &[Side; 2], p: DVec3) -> Option<ContactPoint> {
    let uv = |s: &Side| s.place(s.params(p)).map(|u| (u.x, u.y));
    Some(ContactPoint {
        point: p,
        uv_a: uv(&sides[0])?,
        uv_b: uv(&sides[1])?,
    })
}

fn assemble(
    sides: &[Side; 2],
    found: Closed,
    tol: &Tol,
    opts: &SolveOptions,
) -> Result<SurfaceSurface, GeomError> {
    let mut out = SurfaceSurface {
        coincidence: found.coincident,
        ..Default::default()
    };
    for exact in &found.curves {
        finish(sides, exact, tol, opts, &mut out.curves)?;
    }
    out.points = found
        .points
        .iter()
        .filter_map(|&p| contact(sides, p))
        .collect();
    Ok(out)
}

/// Whether the first patch lies on the second surface wherever they overlap.
fn coincidence(sides: &[Side; 2], tol: &Tol) -> Result<Option<Coincidence>, GeomError> {
    let [a, b] = sides;
    let (mut over, mut on, mut same) = (0, 0, 0);
    for i in 0..COINCIDENCE_SAMPLES {
        for j in 0..COINCIDENCE_SAMPLES {
            let uv = DVec2::new(
                a.u.lerp((i as f64 + 0.5) / f64::from(COINCIDENCE_SAMPLES)),
                a.v.lerp((j as f64 + 0.5) / f64::from(COINCIDENCE_SAMPLES)),
            );
            let p = a.eval(uv);
            let foot = b.surface.closest_point(p, tol);
            let inside = b.place(DVec2::new(foot.u, foot.v));
            let Some(other) = inside else { continue };
            // A foot clamped to an edge is not over the patch.
            let normal = b.normal(other);
            let off = p - foot.point;
            if off.cross(normal).length() > tol.linear {
                continue;
            }
            over += 1;
            let n = a.normal(uv);
            if off.length() <= tol.linear && n.cross(normal).length() <= SAME_NORMAL {
                on += 1;
                same += usize::from(n.dot(normal) > 0.0);
            }
        }
    }
    if on < 4 {
        return Ok(None);
    }
    if on == over {
        return Ok(Some(Coincidence {
            same_orientation: 2 * same > on,
        }));
    }
    if 3 * on > over {
        return Err(GeomError::Undecided(Reason::PartialCoincidence));
    }
    Ok(None)
}

fn scales(sides: &[Side; 2]) -> (f64, f64) {
    let boxes: Vec<_> = sides.iter().filter_map(Side::bounds).collect();
    let mut scale = boxes
        .iter()
        .map(|b| b.diagonal().length())
        .fold(f64::INFINITY, f64::min);
    if !scale.is_finite() || scale <= 0.0 {
        scale = 1.0;
    }
    let mut radius = scale;
    for side in sides {
        radius = radius.min(match &side.surface {
            Surface::Cylinder(c) => c.radius(),
            Surface::Sphere(s) => s.radius(),
            Surface::Torus(t) => t.minor(),
            _ => f64::INFINITY,
        });
    }
    (scale, (scale / 24.0).min(0.25 * radius))
}

fn general(
    mut sides: [Side; 2],
    tol: &Tol,
    opts: &SolveOptions,
) -> Result<SurfaceSurface, GeomError> {
    let [a, b] = &mut sides;
    if !make_finite(a, b)? {
        return Ok(SurfaceSurface::default());
    }
    if let Some(c) = coincidence(&sides, tol)? {
        return Ok(SurfaceSurface {
            coincidence: Some(c),
            ..Default::default()
        });
    }
    let (scale, step) = scales(&sides);
    let creases = creases(&sides);
    let pair = Pair {
        sides,
        tol: *tol,
        max_iterations: opts.max_iterations,
        max_nodes: opts.max_march_nodes,
        scale,
        step,
        creases,
    };
    let cells = leaves(&pair, opts)?;
    let mut t = Tracer {
        pair,
        opts,
        touches: Vec::new(),
        stops: Vec::new(),
        rays: Vec::new(),
        branches: Vec::new(),
    };
    let near_misses = t.contacts(&cells)?;
    t.trace_stops()?;
    for q in near_misses {
        t.seed(q)?;
    }
    for leaf in &cells {
        if leaf.simple && t.visited(leaf) {
            continue;
        }
        let mut found = false;
        let starts = [(0.5, 0.5), (0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)];
        for (k, (s, u)) in starts.into_iter().enumerate() {
            // Corners only where the middle is not enough.
            if k == 1 && !leaf.may_touch && (found || leaf.simple) {
                break;
            }
            let x = start_at(&t.pair, leaf, s, u);
            if let Some(q) = t.pair.correct(x, Mode::Crossing, None, None) {
                found = true;
                t.seed(q)?;
            }
        }
    }
    t.edge_seeds(&cells)?;
    let mut out = SurfaceSurface::default();
    for b in &t.branches {
        for piece in pieces(&t.pair, b) {
            out.curves.push(fit(&t.pair, b.mode, &piece, opts)?);
        }
    }
    for touch in &t.touches {
        if matches!(touch.contact, Contact::Isolated) {
            out.points.extend(contact(&t.pair.sides, touch.at.p));
        }
    }
    Ok(out)
}

/// The parts of an edge that may come within reach of an analytic surface.
pub(super) fn near_parts(
    edge: &Curve3,
    span: Interval,
    other: &Side,
    tol: f64,
) -> Result<Vec<Interval>, GeomError> {
    use crate::curve::ParamCurve;
    let mut out: Vec<Interval> = Vec::new();
    let mut stack = vec![(span, 0)];
    while let Some((s, depth)) = stack.pop() {
        let b = edge.bounding_box(s)?;
        let reach = 0.5 * b.diagonal().length() + tol;
        match other.field(b.center()) {
            Some(f) if f.g.abs() > reach => continue,
            Some(_) if depth < 6 => {
                let half = |lo, hi| (Interval { lo, hi }, depth + 1);
                stack.extend([half(s.mid(), s.hi), half(s.lo, s.mid())]);
            }
            _ => match out.last_mut() {
                Some(last) if last.hi >= s.lo => last.hi = s.hi,
                _ => out.push(s),
            },
        }
    }
    Ok(out)
}

/// Knot lines across which a NURBS surface is only continuous, as unknowns of
/// the marching.
fn creases(sides: &[Side; 2]) -> Vec<(usize, f64)> {
    let mut out = Vec::new();
    for (i, side) in sides.iter().enumerate() {
        let Surface::Nurbs(s) = &side.surface else {
            continue;
        };
        let (pu, pv) = s.degrees();
        for (k, knots, p) in [(0, s.knots_u(), pu), (1, s.knots_v(), pv)] {
            let r = side.range(k);
            for w in knots.chunk_by(|a, b| a == b) {
                if w.len() >= p && w[0] > r.lo && w[0] < r.hi {
                    out.push((2 * i + k, w[0]));
                }
            }
        }
    }
    out
}

/// The part of the edge of side `i` where parameter `k` is `x` that borders a
/// cell holding intersection points.
pub(super) fn reaching(
    cells: &[Leaf],
    pair: &Pair,
    (i, k): (usize, usize),
    x: f64,
) -> Option<Interval> {
    let side = &pair.sides[i];
    let whole = side.range(1 - k);
    if i == 1 && !side.is_nurbs() {
        return Some(whole);
    }
    let near = CELL_EDGE_SLACK * (1.0 + x.abs());
    cells
        .iter()
        .filter_map(|l| {
            let (u, v) = if i == 0 { (l.u, l.v) } else { l.other? };
            let (at, along) = if k == 0 { (u, v) } else { (v, u) };
            let meets = match side.periods()[k] {
                Some(p) => (x - at.lo + near).rem_euclid(p) <= at.length() + 2.0 * near,
                None => x >= at.lo - near && x <= at.hi + near,
            };
            meets.then_some(along)
        })
        .reduce(|a, b| a.union(&b))
        .map(|s| s.intersect(&whole))
        .filter(|s| s.lo < s.hi)
}
