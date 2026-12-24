//! Marching along an intersection curve.

use mf_math::DVec3;

use super::newton::Vector;
use super::pair::{Mode, Pair, Point};
use crate::error::GeomError;
use crate::limits::SolveOptions;
use crate::reasons::Reason;

/// Smallest marching step in linear tolerances, below which it has collapsed.
const SMALLEST_STEP: f64 = 0.2;

/// Rounding allowance on a parameter at a seam or edge value.
const ON_LINE: f64 = 1e-9;
/// Share of the linear tolerance within which a cut end closes a loop exactly.
const SAME_NODE: f64 = 1e-3;

/// Cosine of the largest turn of the tangent in one step.
const COS_TURN: f64 = 0.98;
#[derive(Debug, Clone, Copy)]
pub(crate) struct Node {
    pub at: Point,
    /// Unit tangent in the direction of travel.
    pub dir: DVec3,
    /// The curve is split here: seam, rectangle edge or singular point.
    pub cut: bool,
}

/// A point on the curves where rays end: branch point or apex.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Stop {
    pub at: Point,
    /// Rays ending within this distance are joined to the point.
    pub capture: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    Edge,
    Stop(usize),
    Closed,
}

impl Pair {
    /// Where a step of length `reach` would cross a crease: the point on the
    /// crease, leaving it on the far side.
    fn crease(&self, cur: &Node, x0: Vector, reach: f64) -> Option<Node> {
        let (fraction, index, value) = self
            .creases
            .iter()
            .filter_map(|&(i, c)| {
                let (from, to) = (cur.at.x[i], x0[i]);
                let crosses = (from - c).abs() > ON_LINE && (from - c) * (to - c) < 0.0;
                crosses.then(|| ((c - from) / (to - from), i, c))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
        let mut start = cur.at.x;
        for i in 0..4 {
            start[i] += (x0[i] - cur.at.x[i]) * fraction;
        }
        let x = self.correct_held(start, (index, value))?;
        let mut at = self.point(x, Some(cur.at.uv));
        let step = at.p - cur.at.p;
        if step.length() > 1.5 * reach || step.dot(cur.dir) <= 0.0 {
            return None;
        }
        let sense = cur.dir.dot(cur.at.n[0].cross(cur.at.n[1])).signum();
        let mut beyond = x;
        beyond[index] += ON_LINE * (x0[index] - cur.at.x[index]).signum();
        at.n = self.normals(beyond);
        let dir = (at.n[0].cross(at.n[1]) * sense).try_normalize()?;
        Some(Node { at, dir, cut: true })
    }

    /// Whether no periodic parameter turns so far in one step that its whole
    /// turns could be miscounted (near a pole it turns fast).
    fn unwraps(&self, a: &Point, b: &Point) -> bool {
        let chord = b.p - a.p;
        (0..2).all(|i| {
            let side = &self.sides[i];
            let turned = (0..2)
                .any(|k| side.periods()[k].is_some() && (b.uv[i][k] - a.uv[i][k]).abs() > 1.0);
            // Through a pole the jump is real and the curve is cut there.
            !turned
                || side.singular_points().iter().any(|&s| {
                    let t = ((s - a.p).dot(chord) / chord.length_squared()).clamp(0.0, 1.0);
                    self.between(a, b, t, Mode::Crossing)
                        .is_some_and(|m| m.p.distance(s) <= self.tol.linear)
                })
        })
    }

    /// Follows the curve from `first` until it leaves a rectangle, reaches a
    /// stop or returns to the start. `origin` is the stop it starts from.
    pub fn march(
        &self,
        first: Node,
        mode: Mode,
        stops: &[Stop],
        origin: Option<usize>,
        opts: &SolveOptions,
    ) -> Result<(Vec<Node>, End), GeomError> {
        let mut out = vec![first];
        let start = first;
        let mut h = 0.25 * self.step;
        let minimum = SMALLEST_STEP * self.tol.linear;
        let mut travelled = 0.0;
        let limit = self.max_nodes.min(opts.max_cells);
        loop {
            let cur = out[out.len() - 1];
            let mut reach = h;
            for (k, stop) in stops.iter().enumerate() {
                let away = stop.at.p - cur.at.p;
                let dist = away.length();
                if origin == Some(k) && travelled < 4.0 * stop.capture.max(dist) {
                    continue;
                }
                let ahead = away.dot(cur.dir) > 0.8 * dist;
                if dist <= stop.capture && (away.dot(cur.dir) >= 0.0 || dist <= self.tol.linear) {
                    let mut end = stop.at;
                    for i in 0..2 {
                        end.uv[i] = self.sides[i].unwrap(end.uv[i], cur.at.uv[i]);
                    }
                    let mut node = Node {
                        at: end,
                        dir: away.try_normalize().unwrap_or(cur.dir),
                        cut: true,
                    };
                    self.edges(&cur.at, &mut node, mode, &mut out).ok();
                    out.push(node);
                    return Ok((out, End::Stop(k)));
                }
                if ahead && dist < 2.0 * reach {
                    reach = 0.5 * dist;
                }
            }
            let pred = cur.at.p + cur.dir * reach;
            let x0 = self.predict(&cur.at, cur.dir * reach);
            if mode == Mode::Crossing
                && let Some(mut node) = self.crease(&cur, x0, reach)
            {
                if self.edges(&cur.at, &mut node, mode, &mut out)? {
                    return Ok((out, End::Edge));
                }
                travelled += node.at.p.distance(cur.at.p);
                out.push(node);
                continue;
            }
            let next = self
                .correct(x0, mode, Some((pred, cur.dir)), Some(cur.at.uv))
                .and_then(|q| {
                    let step = q.p - cur.at.p;
                    let dir = match mode {
                        Mode::Crossing => self.tangent(&q, cur.dir)?,
                        Mode::Touching => step.try_normalize()?,
                    };
                    let good = q.p.distance(pred) <= 0.1 * reach
                        && dir.dot(cur.dir) >= COS_TURN
                        && step.dot(cur.dir) > 0.0
                        && self.unwraps(&cur.at, &q)
                        // The turning sense of `n_a x n_b` along a branch does
                        // not change; it does on the branch across a near miss.
                        && (mode == Mode::Touching || sense(&q, dir) == sense(&cur.at, cur.dir));
                    good.then_some(Node {
                        at: q,
                        dir,
                        cut: false,
                    })
                });
            let Some(mut node) = next else {
                h = 0.5 * reach;
                if h < minimum {
                    return Err(GeomError::Undecided(Reason::MarchStalled));
                }
                continue;
            };
            if let Some(turn) = self.excursion(&cur, &node, mode) {
                node = turn;
            }
            let chord = node.at.p - cur.at.p;
            // Back at the start?
            if origin.is_none() && travelled > 3.0 * chord.length() {
                let t = (start.at.p - cur.at.p).dot(chord) / chord.length_squared();
                if t > -ON_LINE
                    && t <= 1.0
                    && (cur.at.p + chord * t).distance(start.at.p) <= 0.1 * chord.length()
                    && start.dir.dot(cur.dir) > 0.9
                {
                    let mut last = start;
                    for i in 0..2 {
                        last.at.uv[i] = self.sides[i].unwrap(last.at.uv[i], cur.at.uv[i]);
                    }
                    if self.edges(&cur.at, &mut last, mode, &mut out)? {
                        return Ok((out, End::Edge));
                    }
                    // A cut just short of the start stays: it is where a
                    // seam or an edge is.
                    let tail = out[out.len() - 1];
                    let gap = tail.at.p.distance(start.at.p);
                    if gap <= self.tol.linear && !(tail.cut && gap > SAME_NODE * self.tol.linear) {
                        out.pop();
                    }
                    out.push(last);
                    return Ok((out, End::Closed));
                }
            }
            if self.edges(&cur.at, &mut node, mode, &mut out)? {
                return Ok((out, End::Edge));
            }
            travelled += chord.length();
            let turn = node.dir.dot(cur.dir);
            out.push(node);
            h = if turn > 0.995 {
                (reach * 1.4).min(self.step)
            } else {
                reach
            };
            if out.len() > limit {
                return Err(GeomError::Undecided(Reason::MarchNodeLimit { limit }));
            }
        }
    }
}

/// Whether travel along `dir` follows `n_a x n_b` or runs against it.
fn sense(at: &Point, dir: DVec3) -> bool {
    at.n[0].cross(at.n[1]).dot(dir) >= 0.0
}
