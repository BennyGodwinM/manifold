//! From marched branches to curve records: pieces, parameters and fits.

use mf_math::{DVec2, DVec3, Interval};

use super::IntersectionCurve;
use super::fit::{Knot, Values, refine, spline};
use super::pair::{ALIGNED, Mode, Pair, Point};
use super::side::full_period;
use super::trace::Node;
use super::tracer::Branch;
use crate::curve::{Curve2, Curve3, NurbsCurve2, NurbsCurve3};
use crate::error::GeomError;
use crate::limits::SolveOptions;
use crate::reasons::Reason;

/// Pieces shorter than this many linear tolerances are dropped.
const SHORTEST_PIECE: f64 = 10.0;

/// Smallest parameter slack when closing a loop: as sharp as a march places a
/// node that closes it.
const CLOSING_SLACK: f64 = 1e-6;
/// Share of a chord at which the point next to a singular or creased end is
/// taken, to get the direction of travel there.
const BESIDE_END: f64 = 1e-5;
/// Smallest metric determinant and diagonal for which a parameter direction
/// can be solved for (rounding noise).
const METRIC_FLOOR: f64 = 1e-6;
/// Share of a chord stepped inward from a crease to read its parameters.
const INSIDE_CREASE: f64 = 1e-7;
/// Splits a branch at its cuts and keeps what is inside both rectangles.
/// Cuts at nodes lying on a seam that the curve goes through. A march passes
/// over a border between two nodes; a seed may sit on one.
fn cut_at_seams(pair: &Pair, nodes: &mut [Node], closed: bool) {
    let n = nodes.len();
    if n < 3 {
        return;
    }
    for i in 0..n {
        let (before, after) = match i {
            0 if closed => (n - 2, 1),
            0 => continue,
            _ if i + 1 < n => (i - 1, i + 1),
            _ if closed => (n - 2, 1),
            _ => continue,
        };
        for (s, side) in pair.sides.iter().enumerate() {
            for (k, period) in side.periods().into_iter().enumerate() {
                let Some(period) = period else { continue };
                let at = nodes[i].at.uv[s][k];
                // As sharp as a march places a node that closes a loop.
                let slack = side.slack(k).max(CLOSING_SLACK);
                let range = side.range(k);
                let mut bounds = vec![range.lo];
                if !full_period(range) {
                    bounds.push(range.hi);
                }
                for bound in bounds {
                    // Offsets from the seam, on the turn nearest each node.
                    let c = bound + ((at - bound) / period).round() * period;
                    let off = |j: usize| {
                        let d = nodes[j].at.uv[s][k] - c;
                        d - (d / period).round() * period
                    };
                    if (at - c).abs() <= slack && off(before) * off(after) < -slack * slack {
                        nodes[i].cut = true;
                    }
                }
            }
        }
    }
}

pub(super) fn pieces(pair: &Pair, branch: &Branch) -> Vec<Vec<Node>> {
    let mut nodes = branch.nodes.clone();
    cut_at_seams(pair, &mut nodes, branch.closed);
    if branch.closed {
        // Start a loop at a cut so that no piece wraps around.
        let n = nodes.len();
        if let Some(i) = (0..n).find(|&i| nodes[i].cut)
            && i > 0
            && i + 1 < n
        {
            let mut turned = nodes[i..].to_vec();
            turned.extend_from_slice(&nodes[1..=i]);
            // Keep analytic parameters continuous across the old start.
            for k in n - i..turned.len() {
                let before = turned[k - 1].at.uv;
                for s in 0..2 {
                    turned[k].at.uv[s] = pair.sides[s].unwrap(turned[k].at.uv[s], before[s]);
                }
            }
            nodes = turned;
        }
    }
    let mut out = Vec::new();
    let mut run: Vec<Node> = Vec::new();
    let last = nodes.len().saturating_sub(1);
    for (i, &node) in nodes.iter().enumerate() {
        run.push(node);
        if (node.cut && run.len() > 1) || i == last {
            out.push(std::mem::replace(&mut run, vec![node]));
        }
    }
    out.retain(|p| {
        let length: f64 = p.windows(2).map(|w| w[0].at.p.distance(w[1].at.p)).sum();
        if p.len() < 2 || length <= SHORTEST_PIECE * pair.tol.linear {
            return false;
        }
        let w = &p[(p.len() - 1) / 2..][..2];
        pair.between(&w[0].at, &w[1].at, 0.5, branch.mode)
            .is_some_and(|m| pair.inside(&m))
    });
    out
}

fn values(p: DVec3, uv: [DVec2; 2]) -> Values {
    [p.x, p.y, p.z, uv[0].x, uv[0].y, uv[1].x, uv[1].y]
}

/// Parameters of the nodes of a piece, inside the rectangles and continuous.
fn parameters(pair: &Pair, mode: Mode, nodes: &[Node]) -> Result<Vec<[DVec2; 2]>, GeomError> {
    let outside = GeomError::Undecided(Reason::PieceLeftPatch);
    let mut uv: Vec<[DVec2; 2]> = nodes.iter().map(|n| n.at.uv).collect();
    let n = nodes.len();
    let mid = (n - 1) / 2;
    let middle = pair
        .between(&nodes[mid].at, &nodes[mid + 1].at, 0.5, mode)
        .ok_or(outside.clone())?;
    for s in 0..2 {
        let side = &pair.sides[s];
        // Ends on a singular point take the collapsed parameter from nearby.
        for (end, next) in [(0, 1), (n - 1, n - 2)] {
            let p = nodes[end].at.p;
            if side
                .singular_points()
                .iter()
                .any(|q| q.distance(p) <= pair.tol.linear)
                && let Some(m) = pair.between(&nodes[end].at, &nodes[next].at, BESIDE_END, mode)
            {
                uv[end][s].x = m.uv[s].x;
            }
        }
        let shift = side.shift_into(middle.uv[s]).ok_or(outside.clone())?;
        uv[mid][s] = side.unwrap(uv[mid][s], middle.uv[s] + shift);
        for i in mid + 1..n {
            uv[i][s] = side.unwrap(uv[i][s], uv[i - 1][s]);
        }
        for i in (0..mid).rev() {
            uv[i][s] = side.unwrap(uv[i][s], uv[i + 1][s]);
        }
    }
    Ok(uv)
}

/// Rates of the parameters along unit direction `dir`; `None` where the
/// parametrisation is too close to singular.
fn rates(pair: &Pair, uv: [DVec2; 2], dir: DVec3) -> [Option<DVec2>; 2] {
    let one = |s: usize| {
        let (_, du, dv) = pair.sides[s].extended(uv[s]);
        let (a, b, c) = (du.dot(du), du.dot(dv), dv.dot(dv));
        let det = a * c - b * b;
        if !(det > METRIC_FLOOR * a * c && a > METRIC_FLOOR && c > METRIC_FLOOR) {
            return None;
        }
        let (g, h) = (dir.dot(du), dir.dot(dv));
        Some(DVec2::new((c * g - b * h) / det, (a * h - b * g) / det))
    };
    [one(0), one(1)]
}

pub(super) fn fit(
    pair: &Pair,
    mode: Mode,
    nodes: &[Node],
    opts: &SolveOptions,
) -> Result<IntersectionCurve, GeomError> {
    let tol = pair.tol.linear;
    let uv = parameters(pair, mode, nodes)?;
    let mut s = vec![0.0];
    for w in nodes.windows(2) {
        let chord = w[0].at.p.distance(w[1].at.p);
        s.push(s[s.len() - 1] + chord.max(f64::MIN_POSITIVE));
    }
    let knot = |s: f64, p: DVec3, uv: [DVec2; 2], dir: DVec3, other: Option<(f64, [DVec2; 2])>| {
        let rate = rates(pair, uv, dir);
        let mut duv = [DVec2::ZERO; 2];
        for i in 0..2 {
            duv[i] = match rate[i] {
                Some(r) => r,
                None => other.map_or(DVec2::ZERO, |(t, o)| (o[i] - uv[i]) / (t - s)),
            };
        }
        Knot {
            s,
            y: values(p, uv),
            dy: [dir.x, dir.y, dir.z, duv[0].x, duv[0].y, duv[1].x, duv[1].y],
        }
    };
    let n = nodes.len();
    let seeds: Vec<Knot> = (0..n)
        .map(|i| {
            let j = if i + 1 < n { i + 1 } else { i - 1 };
            // Travel direction, turned to the order of the piece.
            let chord = (nodes[j].at.p - nodes[i].at.p) * if j > i { 1.0 } else { -1.0 };
            // At a crease only the side inside the piece counts.
            let mut inner = uv[i];
            let mut travel = nodes[i].dir;
            if (i == 0 || i + 1 == n) && !pair.creases.is_empty() {
                for s in 0..2 {
                    inner[s] = uv[i][s].lerp(uv[j][s], INSIDE_CREASE);
                }
                if let Some(q) = pair.between(&nodes[i].at, &nodes[j].at, BESIDE_END, mode)
                    && let Some(d) = (q.p - nodes[i].at.p).try_normalize()
                {
                    travel = d;
                }
            }
            let dir = if travel.dot(chord) < 0.0 {
                -travel
            } else {
                travel
            };
            let mut k = knot(s[i], nodes[i].at.p, inner, dir, Some((s[j], uv[j])));
            k.y = values(nodes[i].at.p, uv[i]);
            k
        })
        .collect();
    let pair_uv = |y: &Values| [DVec2::new(y[3], y[4]), DVec2::new(y[5], y[6])];
    let point = |y: &Values| {
        let p = DVec3::new(y[0], y[1], y[2]);
        Point {
            x: pair.unknowns_at(p, pair_uv(y)),
            p,
            uv: pair_uv(y),
            n: [DVec3::ZERO; 2],
        }
    };
    let middle = |a: &Knot, b: &Knot| {
        let (pa, pb) = (point(&a.y), point(&b.y));
        let fail = GeomError::Undecided(Reason::FitLost);
        let m = pair.between(&pa, &pb, 0.5, mode).ok_or(fail.clone())?;
        let chord = pb.p - pa.p;
        let dir = match mode {
            Mode::Crossing => pair.tangent(&m, chord),
            Mode::Touching => None,
        };
        let dir = match dir {
            Some(d) => d,
            None => {
                let q = pair.between(&pa, &pb, 0.501, mode).ok_or(fail.clone())?;
                (q.p - m.p).try_normalize().ok_or(fail)?
            }
        };
        let t = 0.5 * (a.s + b.s);
        Ok(knot(t, m.p, m.uv, dir, Some((b.s, pb.uv))))
    };
    let good = |_: f64, y: &Values| {
        let p = DVec3::new(y[0], y[1], y[2]);
        let uv = pair_uv(y);
        // Across a tangent curve the distance alone says little.
        let aligned = mode == Mode::Crossing || {
            let [a, b] = pair.normals(pair.unknowns_at(p, uv));
            a.cross(b).length() <= ALIGNED
        };
        aligned
            && (0..2).all(|i| {
                let side = &pair.sides[i];
                side.field(p).is_none_or(|f| f.g.abs() <= 0.25 * tol)
                    && side.extended(uv[i]).0.distance(p) <= 0.5 * tol
            })
    };
    let knots = refine(seeds, middle, good, opts.max_cells)?;
    let (k, controls) = spline(&knots);
    let range = Interval {
        lo: k.first().copied().unwrap_or(0.0),
        hi: k.last().copied().unwrap_or(0.0),
    };
    let space: Vec<DVec3> = controls
        .iter()
        .map(|y| DVec3::new(y[0], y[1], y[2]))
        .collect();
    let closed = space[0].distance(space[space.len() - 1]) <= tol;
    let pcurve = |i: usize| -> Result<Curve2, GeomError> {
        let points = controls.iter().map(|y| pair_uv(y)[i]).collect();
        Ok(Curve2::Nurbs(NurbsCurve2::new(3, k.clone(), points, None)?))
    };
    let tangent = mode == Mode::Touching;
    Ok(IntersectionCurve {
        pcurve_a: pcurve(0)?,
        range_a: range,
        pcurve_b: pcurve(1)?,
        range_b: range,
        curve: Curve3::Nurbs(NurbsCurve3::new(3, k, space, None)?),
        range,
        closed,
        tangent,
    })
}
