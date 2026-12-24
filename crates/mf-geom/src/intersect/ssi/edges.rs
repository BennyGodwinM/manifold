//! Borders of the rectangles met between two points of a march: seams, edges
//! and singular points.

use mf_math::DVec2;

use super::pair::{Mode, Pair, Point};
use super::side::full_period;
use super::trace::Node;
use crate::error::GeomError;
use crate::reasons::Reason;

/// Bisection steps: enough to halve the unit interval down to `f64`
/// resolution.
const BISECTIONS: usize = 60;
/// Share of a side's parameter slack at which a crossing is located.
const LOCATED: f64 = 1e-3;
/// Smallest ratio of the metric determinant to the product of its diagonal
/// for which a surface point is not singular (rounding noise).
const DEGENERATE_METRIC: f64 = 1e-12;
/// Parameter slack of a tangent curve, which is located less sharply.
const TOUCH_SLACK: f64 = 1e-6;
/// A singular point this close to an end of a chord, as a share of it, is the
/// end itself.
const CHORD_END: f64 = 1e-6;

impl Pair {
    /// Point where parameter `k` of side `i` takes the value `c` between two
    /// curve points.
    pub fn crossing(
        &self,
        (a, b): (&Point, &Point),
        (i, k): (usize, usize),
        c: f64,
        mode: Mode,
    ) -> Option<(f64, Point)> {
        let (mut lo, mut hi) = (0.0, 1.0);
        let start = a.uv[i][k] - c;
        let mut best = None;
        for _ in 0..BISECTIONS {
            let t = 0.5 * (lo + hi);
            let m = self.between(a, b, t, mode)?;
            let value = m.uv[i][k] - c;
            best = Some((t, m));
            if value.abs() <= LOCATED * self.sides[i].slack(k) {
                break;
            }
            if (value > 0.0) == (start > 0.0) {
                lo = t;
            } else {
                hi = t;
            }
        }
        let (t, mut m) = best?;
        m.uv[i][k] = c;
        if self.sides[i].is_nurbs() {
            m.x[2 * i + k] = c;
        }
        Some((t, m))
    }

    /// The point of a step where a parameter goes past a border of its
    /// rectangle and comes back, which the ends of the step do not show.
    pub fn excursion(&self, a: &Node, b: &Node, mode: Mode) -> Option<Node> {
        let chord = b.at.p.distance(a.at.p);
        for i in 0..2 {
            let side = &self.sides[i];
            let slope = |n: &Node| {
                let (_, du, dv) = side.extended(n.at.uv[i]);
                let (e, f, g) = (du.dot(du), du.dot(dv), dv.dot(dv));
                let det = e * g - f * f;
                if det <= DEGENERATE_METRIC * e * g {
                    return None;
                }
                let (x, y) = (n.dir.dot(du), n.dir.dot(dv));
                Some(DVec2::new((g * x - f * y) / det, (e * y - f * x) / det))
            };
            let (Some(sa), Some(sb)) = (slope(a), slope(b)) else {
                continue;
            };
            for k in 0..2 {
                let (d0, d1) = (sa[k] * chord, sb[k] * chord);
                if d0 * d1 >= 0.0 {
                    continue;
                }
                // Furthest point of the cubic through both ends.
                let (p0, p1) = (a.at.uv[i][k], b.at.uv[i][k]);
                let cubic = |t: f64| {
                    let (t2, t3) = (t * t, t * t * t);
                    (2.0 * t3 - 3.0 * t2 + 1.0) * p0
                        + (t3 - 2.0 * t2 + t) * d0
                        + (3.0 * t2 - 2.0 * t3) * p1
                        + (t3 - t2) * d1
                };
                let t = (1..16).map(|j| f64::from(j) / 16.0).max_by(|&x, &y| {
                    (d0.signum() * cubic(x)).total_cmp(&(d0.signum() * cubic(y)))
                })?;
                let Some(m) = self.between(&a.at, &b.at, t, mode) else {
                    continue;
                };
                let slack = side.slack(k);
                let r = side.range(k);
                let past = |c: f64| {
                    let out = |v: f64| (v - c) * d0.signum();
                    out(m.uv[i][k]) > slack && out(p0) < -slack && out(p1) < -slack
                };
                let bound = if d0 > 0.0 { r.hi } else { r.lo };
                let beyond = match side.periods()[k] {
                    None => past(bound),
                    Some(period) => [r.lo, r.hi]
                        .into_iter()
                        .any(|c| past(c + ((m.uv[i][k] - c) / period).round() * period)),
                };
                if beyond
                    && !(side.periods()[k].is_some() && full_period(r) && mode == Mode::Touching)
                {
                    let dir = self.tangent(&m, a.dir).unwrap_or(a.dir);
                    return Some(Node {
                        at: m,
                        dir,
                        cut: false,
                    });
                }
            }
        }
        None
    }

    /// Splits and stops between two accepted points. Returns whether the
    /// march left a rectangle.
    pub fn edges(
        &self,
        a: &Point,
        b: &mut Node,
        mode: Mode,
        out: &mut Vec<Node>,
    ) -> Result<bool, GeomError> {
        let mut found: Vec<(f64, Node, bool)> = Vec::new();
        for i in 0..2 {
            let side = &self.sides[i];
            for k in 0..2 {
                let r = side.range(k);
                // A tangent curve is located less sharply across itself.
                let slack = match mode {
                    Mode::Crossing => side.slack(k),
                    Mode::Touching => side.slack(k).max(TOUCH_SLACK),
                };
                let (from, to) = (a.uv[i][k], b.at.uv[i][k]);
                let mut values: Vec<(f64, bool)> = Vec::new();
                match side.periods()[k] {
                    None => {
                        if to < r.lo - slack {
                            values.push((r.lo, true));
                        } else if to > r.hi + slack {
                            values.push((r.hi, true));
                        }
                    }
                    Some(period) => {
                        let mut bounds = vec![r.lo];
                        if !full_period(r) {
                            bounds.push(r.hi);
                        }
                        for bound in bounds {
                            let shift = ((to - bound) / period).round() * period;
                            let c = bound + shift;
                            if (to - c).abs() <= slack && (from - c).abs() > slack {
                                b.cut = true;
                            } else if (to - c).abs() > slack
                                && (from - c).abs() > slack
                                && (from - c) * (to - c) < 0.0
                            {
                                values.push((c, false));
                            }
                        }
                    }
                }
                for (c, leaves) in values {
                    let (t, m) = if (from - c).abs() <= slack {
                        (0.0, *a)
                    } else {
                        self.crossing((a, &b.at), (i, k), c, mode)
                            .ok_or(GeomError::Undecided(Reason::EdgeNotLocated))?
                    };
                    let dir = self.tangent(&m, b.dir).unwrap_or(b.dir);
                    found.push((
                        t,
                        Node {
                            at: m,
                            dir,
                            cut: true,
                        },
                        leaves,
                    ));
                }
            }
        }
        found.extend(self.singular(a, b, mode));
        found.sort_by(|x, y| x.0.total_cmp(&y.0));
        for (t, node, leaves) in found {
            if t > 0.0 {
                out.push(node);
            } else if let Some(last) = out.last_mut() {
                last.cut = true;
            }
            if leaves {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Poles and apexes passed between two points.
    pub fn singular(&self, a: &Point, b: &Node, mode: Mode) -> Vec<(f64, Node, bool)> {
        let mut out = Vec::new();
        let chord = b.at.p - a.p;
        let len2 = chord.length_squared();
        if len2 == 0.0 {
            return out;
        }
        for i in 0..2 {
            for s in self.sides[i].singular_points() {
                let t = (s - a.p).dot(chord) / len2;
                if !(t > CHORD_END && t < 1.0 - CHORD_END)
                    || (a.p + chord * t).distance(s) > 0.25 * len2.sqrt()
                {
                    continue;
                }
                let Some(m) = self.between(a, &b.at, t, mode) else {
                    continue;
                };
                if m.p.distance(s) > self.tol.linear {
                    continue;
                }
                let dir = self.tangent(&m, b.dir).unwrap_or(b.dir);
                out.push((
                    t,
                    Node {
                        at: m,
                        dir,
                        cut: true,
                    },
                    false,
                ));
            }
        }
        out
    }
}
