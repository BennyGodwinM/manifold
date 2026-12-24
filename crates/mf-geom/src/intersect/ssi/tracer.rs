//! Collecting the branches of the general method.

use mf_math::{DVec2, DVec3, Interval};

use super::driver::{near_parts, reaching};
use super::pair::{Mode, Pair, Point};
use super::seed::{Leaf, start_at};
use super::touch::{Contact, Touch, apex_rays, around_near_miss, classify, collinear};
use super::trace::{End, Node, Stop};
use crate::error::GeomError;
use crate::limits::SolveOptions;
use crate::reasons::Reason;
use crate::surface::{ParamSurface, Surface};

/// Smallest distance, in linear tolerances, at which a point belongs to a
/// contact.
const CONTACT_REACH: f64 = 20.0;
/// Pieces shorter than this many linear tolerances are not kept.
const SHORTEST_PIECE: f64 = 10.0;
/// Zone, in linear tolerances, of a contact found without one of its own.
const BARE_ZONE: f64 = 10.0;

/// Contacts closer than this share of the marching step are one.
const SAME_CONTACT: f64 = 1e-4;
/// Smallest capture radius of a branch point, as a share of the step.
const SMALLEST_CAPTURE: f64 = 2e-3;
/// Share of the step within which a node is at a stop.
const AT_STOP: f64 = 1e-3;
/// Sine of the angle between the normals above which the surfaces cross.
const CROSSING: f64 = 1e-6;
pub(super) struct Branch {
    pub nodes: Vec<Node>,
    pub closed: bool,
    pub mode: Mode,
}

pub(super) struct Tracer<'a> {
    pub pair: Pair,
    pub opts: &'a SolveOptions,
    pub touches: Vec<Touch>,
    pub stops: Vec<Stop>,
    /// Touch index of each stop, and which of its rays are traced.
    pub rays: Vec<(Vec<DVec3>, Vec<bool>)>,
    pub branches: Vec<Branch>,
}

impl Tracer<'_> {
    /// Whether `q` lies on a traced branch.
    pub fn covered(&self, q: &Point) -> bool {
        let tol = self.pair.tol.linear;
        let near = |p: DVec3, q: DVec3| p.distance(q) <= 20.0 * tol;
        self.branches.iter().any(|b| {
            b.nodes.windows(2).any(|w| {
                let chord = w[1].at.p - w[0].at.p;
                let len2 = chord.length_squared();
                if len2 == 0.0 {
                    return near(w[0].at.p, q.p);
                }
                let t = ((q.p - w[0].at.p).dot(chord) / len2).clamp(0.0, 1.0);
                if (w[0].at.p + chord * t).distance(q.p) > 0.2 * len2.sqrt() + 20.0 * tol {
                    return false;
                }
                self.pair
                    .between(&w[0].at, &w[1].at, t, b.mode)
                    .is_some_and(|m| near(m.p, q.p))
                    || near(w[0].at.p, q.p)
                    || near(w[1].at.p, q.p)
            })
        })
    }

    /// Whether some traced point has parameters inside the leaf.
    pub fn visited(&self, leaf: &Leaf) -> bool {
        let side = &self.pair.sides[0];
        let within = |x: f64, r: Interval, period: Option<f64>| match period {
            Some(p) => (x - r.lo).rem_euclid(p) <= r.length(),
            None => x >= r.lo && x <= r.hi,
        };
        let inside = |uv: DVec2| {
            within(uv.x, leaf.u, side.periods()[0]) && within(uv.y, leaf.v, side.periods()[1])
        };
        let other = |uv: DVec2| {
            leaf.other
                .is_none_or(|(u, v)| u.contains_exact(uv.x) && v.contains_exact(uv.y))
        };
        self.branches.iter().any(|b| {
            b.nodes
                .iter()
                .any(|n| inside(n.at.uv[0]) && other(n.at.uv[1]))
        })
    }

    pub fn near_touch(&self, p: DVec3) -> bool {
        self.touches
            .iter()
            .any(|t| p.distance(t.at.p) <= (3.0 * t.zone).max(CONTACT_REACH * self.pair.tol.linear))
    }

    /// Traces the whole curve through a regular point.
    pub fn through(&mut self, q: Point, mode: Mode, along: DVec3) -> Result<(), GeomError> {
        let dir = match mode {
            Mode::Crossing => match self.pair.tangent(&q, along) {
                Some(d) => d,
                None => return Ok(()),
            },
            Mode::Touching => along.normalize(),
        };
        let first = Node {
            at: q,
            dir,
            cut: false,
        };
        let stops = self.stops.clone();
        let (mut nodes, end) = self.pair.march(first, mode, &stops, None, self.opts)?;
        let closed = end == End::Closed;
        self.arrive(&nodes, end);
        if !closed {
            let back = Node { dir: -dir, ..first };
            let (mut other, end) = self.pair.march(back, mode, &stops, None, self.opts)?;
            self.arrive(&other, end);
            other.reverse();
            for n in &mut other {
                n.dir = -n.dir;
            }
            other.pop();
            // The two halves measure analytic parameters from the same start.
            other.append(&mut nodes);
            nodes = other;
        }
        self.keep(nodes, closed, mode);
        Ok(())
    }

    pub fn keep(&mut self, nodes: Vec<Node>, closed: bool, mode: Mode) {
        let length: f64 = nodes
            .windows(2)
            .map(|w| w[0].at.p.distance(w[1].at.p))
            .sum();
        if length > SHORTEST_PIECE * self.pair.tol.linear {
            self.branches.push(Branch {
                nodes,
                closed,
                mode,
            });
        }
    }

    /// Marks the ray of a branch point by which a march arrived.
    pub fn arrive(&mut self, nodes: &[Node], end: End) {
        let End::Stop(k) = end else { return };
        let n = nodes.len();
        if n < 2 {
            return;
        }
        let center = self.stops[k].at.p;
        // A point clear of the branch point gives the direction of approach.
        let reach = self.stops[k].capture;
        let from = nodes
            .iter()
            .rev()
            .find(|m| m.at.p.distance(center) > reach)
            .unwrap_or(&nodes[n - 2]);
        let back = (from.at.p - center).normalize_or_zero();
        let (dirs, done) = &mut self.rays[k];
        let best = (0..dirs.len())
            .filter(|&i| !done[i] && dirs[i].dot(back) > 0.7)
            .max_by(|&i, &j| dirs[i].dot(back).total_cmp(&dirs[j].dot(back)));
        if let Some(i) = best {
            done[i] = true;
        }
    }

    pub fn add_touch(&mut self, t: Touch) {
        let close = 3.0 * t.zone + self.pair.tol.linear * CONTACT_REACH;
        if self
            .touches
            .iter()
            .any(|o| o.at.p.distance(t.at.p) <= close.max(SAME_CONTACT * self.pair.step))
        {
            return;
        }
        if let Contact::Branch(rays) = &t.contact {
            self.stops.push(Stop {
                at: t.at,
                capture: (3.0 * t.zone).max(SMALLEST_CAPTURE * self.pair.step),
            });
            self.rays.push((rays.clone(), vec![false; rays.len()]));
        }
        self.touches.push(t);
    }

    pub fn trace_stops(&mut self) -> Result<(), GeomError> {
        for k in 0..self.stops.len() {
            let stop = self.stops[k];
            for i in 0..self.rays[k].0.len() {
                if self.rays[k].1[i] {
                    continue;
                }
                self.rays[k].1[i] = true;
                let dir = self.rays[k].0[i];
                let start = (1..=4)
                    .find_map(|n| {
                        let step = dir * (stop.capture * f64::from(n));
                        self.pair.correct(
                            self.pair.predict(&stop.at, step),
                            Mode::Crossing,
                            Some((stop.at.p + step, dir)),
                            Some(stop.at.uv),
                        )
                    })
                    .ok_or(GeomError::Undecided(Reason::BranchPointStuck))?;
                let Some(tangent) = self.pair.tangent(&start, dir) else {
                    return Err(GeomError::Undecided(Reason::BranchPointStuck));
                };
                let mut head = Node {
                    at: stop.at,
                    dir,
                    cut: true,
                };
                for s in 0..2 {
                    head.at.uv[s] = self.pair.sides[s].unwrap(head.at.uv[s], start.uv[s]);
                }
                let first = Node {
                    at: start,
                    dir: tangent,
                    cut: false,
                };
                let stops = self.stops.clone();
                let (tail, end) =
                    self.pair
                        .march(first, Mode::Crossing, &stops, Some(k), self.opts)?;
                self.arrive(&tail, end);
                let mut nodes = vec![head];
                nodes.extend(tail);
                self.keep(nodes, false, Mode::Crossing);
            }
        }
        Ok(())
    }

    /// Contacts in the cells where the normals can be parallel, and the seeds
    /// of loops around near misses.
    pub fn contacts(&mut self, cells: &[Leaf]) -> Result<Vec<Point>, GeomError> {
        let mut seeds = Vec::new();
        let mut tried: Vec<DVec3> = Vec::new();
        let apexes: Vec<(usize, DVec3)> = (0..2)
            .filter(|&i| matches!(self.pair.sides[i].surface, Surface::Cone(_)))
            .flat_map(|i| {
                self.pair.sides[i]
                    .singular_points()
                    .into_iter()
                    .map(move |p| (i, p))
            })
            .collect();
        for &(i, p) in &apexes {
            let x = self.pair.unknowns_at(p, [DVec2::ZERO; 2]);
            let other = &self.pair.sides[1 - i];
            if self.pair.sides[i].is_nurbs() || other.is_nurbs() {
                continue;
            }
            if other
                .field(p)
                .is_none_or(|f| f.g.abs() > self.pair.tol.linear)
            {
                continue;
            }
            let at = self.pair.point(x, None);
            let rays = apex_rays(&self.pair, i, &at);
            let zone = self.pair.tol.linear * BARE_ZONE;
            self.add_touch(Touch {
                at,
                contact: if rays.is_empty() {
                    Contact::Isolated
                } else {
                    Contact::Branch(rays)
                },
                zone,
            });
        }
        for leaf in cells.iter().filter(|l| l.may_touch) {
            let Some((at, gap)) = collinear(&self.pair, start_at(&self.pair, leaf, 0.5, 0.5))
            else {
                continue;
            };
            let close = AT_STOP * self.pair.step;
            if tried.iter().any(|p| p.distance(at.p) <= close)
                || apexes.iter().any(|a| a.1.distance(at.p) <= close)
            {
                continue;
            }
            tried.push(at.p);
            if gap <= self.pair.tol.linear {
                // Points along a tangent curve need not all be classified.
                if self.near_touch(at.p) || self.covered(&at) {
                    continue;
                }
                let touch = classify(&self.pair, at)?;
                if let Contact::Along(dir) = touch.contact {
                    self.through(at, Mode::Touching, dir)?;
                } else {
                    self.add_touch(touch);
                }
            } else {
                for x in around_near_miss(&self.pair, at, gap) {
                    seeds.extend(self.pair.correct(x, Mode::Crossing, None, None));
                }
            }
        }
        Ok(seeds)
    }

    pub fn seed(&mut self, q: Point) -> Result<(), GeomError> {
        if !self.pair.inside(&q) || self.near_touch(q.p) || self.covered(&q) {
            return Ok(());
        }
        let cross = q.n[0].cross(q.n[1]);
        if cross.length() > CROSSING {
            return self.through(q, Mode::Crossing, cross);
        }
        Ok(())
    }

    /// Seeds where the edges of one patch meet the other surface.
    pub fn edge_seeds(&mut self, cells: &[Leaf]) -> Result<(), GeomError> {
        for i in 0..2 {
            let side = self.pair.sides[i].clone();
            let other = self.pair.sides[1 - i].clone();
            for k in 0..2 {
                let r = side.range(k);
                if side.periods()[k].is_some() && super::side::full_period(r) {
                    continue;
                }
                for x in [r.lo, r.hi] {
                    let edge = if k == 0 {
                        side.surface.iso_curve_v(x)
                    } else {
                        side.surface.iso_curve_u(x)
                    };
                    let edge = match edge {
                        Ok(e) => e,
                        Err(GeomError::Degenerate(_)) => continue,
                        Err(e) => return Err(e),
                    };
                    let Some(mut span) = reaching(cells, &self.pair, (i, k), x) else {
                        continue;
                    };
                    if let Surface::Cone(c) = &side.surface
                        && k == 0
                    {
                        span = Interval {
                            lo: c.iso_v_param(span.lo),
                            hi: c.iso_v_param(span.hi),
                        };
                    }
                    for span in near_parts(&edge, span, &other, self.pair.tol.linear)? {
                        let hits = super::super::curve_surface(
                            &edge,
                            span,
                            &other.surface,
                            (other.u, other.v),
                            &self.pair.tol,
                            self.opts,
                        )?;
                        let mut at: Vec<DVec3> = hits.points.iter().map(|h| h.point).collect();
                        for o in &hits.overlaps {
                            use crate::curve::ParamCurve;
                            at.push(edge.eval(o.mid()));
                        }
                        for p in at {
                            let uv = [self.pair.sides[0].params(p), self.pair.sides[1].params(p)];
                            let x0 = self.pair.unknowns_at(p, uv);
                            if let Some(q) = self.pair.correct(x0, Mode::Crossing, None, None) {
                                self.seed(q)?;
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
