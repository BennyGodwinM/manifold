//! One edge graph for both bodies: every edge split at every vertex on it, the
//! intersection curves split the same way, and equal pieces merged.

use std::collections::{BTreeMap, BTreeSet};

use mf_geom::{Curve3, IntersectionCurve, ParamCurve};
use mf_math::{DVec3, Interval};

use super::Cx;
use super::contact::non_crossing;
use super::cuts::{Cuts, ends};
use super::input::Model;
use super::pcurve::{Pcurve, in_window, pcurve};
use super::region::{Place, curve_distance};
use crate::error::OpsError;

/// An edge of the result graph.
pub(crate) struct GraphEdge {
    pub curve: Curve3,
    pub range: Interval,
    pub ends: [usize; 2],
}

/// An input edge piece: the graph edge and whether it runs against it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Piece {
    pub edge: usize,
    pub flipped: bool,
    /// Fractions of the input edge's range.
    pub from: f64,
    pub to: f64,
}

/// A graph edge lying across the inside of a face.
pub(crate) struct Imprint {
    pub edge: usize,
    /// Pcurve in the direction of the graph edge, if already known.
    pub pcurve: Option<Pcurve>,
}

pub(crate) struct Graph {
    pub edges: Vec<GraphEdge>,
    /// Pieces of each input edge in its own direction.
    pub pieces: Vec<Vec<Piece>>,
    /// Per face, the graph edges to imprint on it.
    pub imprints: Vec<Vec<Imprint>>,
    /// Face pairs on one surface.
    pub coincident: Vec<[usize; 2]>,
    /// Curves along which two faces touch without crossing; no edge is made.
    pub contacts: Vec<(Curve3, Interval)>,
    /// Points where the two bodies meet.
    pub touch: Vec<DVec3>,
    /// Per face, whether its box meets that of any face of the other body.
    pub near: Vec<bool>,
}

#[derive(Default)]
struct Store {
    edges: Vec<GraphEdge>,
    by_ends: BTreeMap<[usize; 2], Vec<usize>>,
}

impl Store {
    /// The graph edge equal to this curve piece, if there is one.
    fn find(&self, cx: &Cx, curve: &Curve3, range: Interval, ends: [usize; 2]) -> Option<usize> {
        let key = [ends[0].min(ends[1]), ends[0].max(ends[1])];
        let near = 4.0 * cx.tol.linear;
        let list = self.by_ends.get(&key).into_iter().flatten();
        list.copied().find(|&i| {
            let e = &self.edges[i];
            [0.25, 0.5, 0.75].iter().all(|&f| {
                curve_distance(&e.curve, e.range, curve.eval(range.lerp(f)), cx.tol).0 <= near
            })
        })
    }

    /// The graph edge equal to this curve piece, adding it if there is none,
    /// and whether the piece runs against it.
    fn insert(
        &mut self,
        cx: &Cx,
        curve: &Curve3,
        range: Interval,
        ends: [usize; 2],
    ) -> (usize, bool) {
        let key = [ends[0].min(ends[1]), ends[0].max(ends[1])];
        if let Some(i) = self.find(cx, curve, range, ends) {
            let e = &self.edges[i];
            let flipped = if ends[0] != ends[1] {
                ends[0] != e.ends[0]
            } else {
                let mid = range.mid();
                let t = curve_distance(&e.curve, e.range, curve.eval(mid), cx.tol).1;
                curve.derivs(mid)[1].dot(e.curve.derivs(t)[1]) < 0.0
            };
            return (i, flipped);
        }
        self.edges.push(GraphEdge {
            curve: curve.clone(),
            range,
            ends,
        });
        self.by_ends
            .entry(key)
            .or_default()
            .push(self.edges.len() - 1);
        (self.edges.len() - 1, false)
    }
}

/// Parameters strictly inside `range` where pool points lie on the curve,
/// with their vertices. Points within tolerance of either end are left out.
fn points_on(
    cx: &Cx,
    m: &Model,
    curve: &Curve3,
    range: Interval,
    ends: [Option<usize>; 2],
) -> Result<Vec<(f64, usize)>, OpsError> {
    let bounds = curve
        .bounding_box(range)
        .map_err(|source| OpsError::Geometry {
            operation: cx.op,
            source,
        })?
        .inflate(4.0 * cx.tol.linear);
    let near = 2.0 * cx.tol.linear;
    let mut out = Vec::new();
    for v in m.pool.within(&bounds) {
        let p = m.pool.points[v];
        if ends.contains(&Some(v)) {
            continue;
        }
        let (d, t) = curve_distance(curve, range, p, cx.tol);
        let inner = t > range.lo && t < range.hi;
        let clear = |x: f64| curve.eval(x).distance(p) > near;
        // A closed curve's ends are one point, clear of it unless it is there.
        if d <= near && inner && clear(range.lo) && clear(range.hi) {
            out.push((t, v));
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    Ok(out)
}

fn split_inputs(cx: &Cx, m: &Model, store: &mut Store) -> Result<Vec<Vec<Piece>>, OpsError> {
    let mut all = Vec::with_capacity(m.edges.len());
    for e in &m.edges {
        let within = m.reach.is_none_or(|r| r.intersects(&e.bounds));
        let cuts = if within {
            points_on(cx, m, &e.curve, e.range, e.ends.map(Some))?
        } else {
            Vec::new()
        };
        let mut stops = vec![(e.range.lo, e.ends[0])];
        stops.extend(cuts);
        stops.push((e.range.hi, e.ends[1]));
        let mut pieces = Vec::new();
        for w in stops.windows(2) {
            let range = Interval {
                lo: w[0].0,
                hi: w[1].0,
            };
            let (edge, flipped) = store.insert(cx, &e.curve, range, [w[0].1, w[1].1]);
            let f = |t: f64| (t - e.range.lo) / e.range.length();
            pieces.push(Piece {
                edge,
                flipped,
                from: f(range.lo),
                to: f(range.hi),
            });
        }
        all.push(pieces);
    }
    Ok(all)
}

/// The pieces of one intersection curve between consecutive vertices. Where an
/// end of an open curve is off a face of the pair, the piece out to it is left
/// out: it lies beyond the boundary crossing before it.
fn curve_pieces(
    cx: &Cx,
    m: &mut Model,
    faces: [usize; 2],
    c: &IntersectionCurve,
) -> Result<Vec<(Interval, [usize; 2])>, OpsError> {
    let period = c.curve.period();
    let whole = period.is_some_and(|p| c.range.length() >= p - 1e-9);
    m.pool.index();
    let mut stops;
    if whole {
        // Closed: run from one vertex round to itself.
        stops = points_on(cx, m, &c.curve, c.range, [None, None])?;
        let start = c.curve.eval(c.range.lo);
        let near = 2.0 * cx.tol.linear;
        let at_start = m.pool.first_near(start, near);
        if let Some(v) = at_start {
            stops.insert(0, (c.range.lo, v));
        }
        if stops.is_empty() {
            stops.push((c.range.lo, m.pool.add(start)));
        }
        let first = stops[0];
        stops.push((first.0 + c.range.length(), first.1));
    } else {
        let [first, last] = ends(cx, m, faces, c).map(|p| p.map(|p| m.pool.add(p)));
        stops = points_on(cx, m, &c.curve, c.range, [first, last])?;
        if let Some(v) = first {
            stops.insert(0, (c.range.lo, v));
        }
        if let Some(v) = last {
            stops.push((c.range.hi, v));
        }
    }
    let mut out = Vec::new();
    for w in stops.windows(2) {
        let range = Interval {
            lo: w[0].0,
            hi: w[1].0,
        };
        let mid = c.curve.eval(range.mid());
        let short = w[0].1 == w[1].1 && mid.distance(m.pool.points[w[0].1]) <= 4.0 * cx.tol.linear;
        if !short && range.hi > range.lo {
            out.push((range, [w[0].1, w[1].1]));
        }
    }
    Ok(out)
}

/// Whether a curve piece lies on both faces of a pair, inside or on their
/// boundaries. It is looked at in three places: a piece that changes sides of a
/// boundary between two vertices means that a crossing was missed, unless it is
/// wholly off the other face.
fn covered(cx: &Cx, m: &Model, faces: [usize; 2], points: [DVec3; 3]) -> Result<bool, OpsError> {
    let mut mixed = None;
    for f in faces {
        let on = points.map(|p| m.place(&m.faces[f], p, cx.tol) != Place::Out);
        if on == [false; 3] {
            return Ok(false);
        }
        if on != [true; 3] {
            mixed = Some(f);
        }
    }
    match mixed {
        None => Ok(true),
        Some(f) => Err(cx.unsupported(format!(
            "an intersection curve leaves {} between two vertices",
            m.faces[f].describe()
        ))),
    }
}

pub(crate) fn split(cx: &Cx, m: &mut Model, cuts: Cuts) -> Result<Graph, OpsError> {
    let mut store = Store::default();
    m.pool.index();
    let pieces = split_inputs(cx, m, &mut store)?;
    // Only faces meeting the other body are ever asked for their boundary.
    let boundary: Vec<BTreeSet<usize>> = m
        .faces
        .iter()
        .zip(&cuts.near)
        .map(|(f, &near)| {
            let edges = f.edges.iter().filter(|_| near);
            edges
                .flat_map(|&(e, _)| pieces[e].iter().map(|p| p.edge))
                .collect()
        })
        .collect();
    let mut imprints: Vec<Vec<Imprint>> = m.faces.iter().map(|_| Vec::new()).collect();
    let mut taken = boundary.clone();
    let mut contacts = Vec::new();
    let mut touch = cuts.touch;

    for pair in &cuts.curves {
        for c in &pair.curves {
            for (range, ends) in curve_pieces(cx, m, pair.faces, c)? {
                let probe = [0.5, 0.25, 0.75].map(|f| c.curve.eval(range.lerp(f)));
                if !covered(cx, m, pair.faces, probe)? {
                    continue;
                }
                if c.tangent {
                    touch.extend(probe);
                    let on_both = |e: usize| pair.faces.iter().all(|&f| boundary[f].contains(&e));
                    // An edge both faces already have needs nothing.
                    if store.find(cx, &c.curve, range, ends).is_some_and(on_both) {
                        continue;
                    }
                    let [a, b] = pair.faces.map(|f| &m.faces[f]);
                    if !non_crossing(&a.surface, &b.surface, &c.curve, range, cx.tol) {
                        return Err(cx.unsupported(format!(
                            "{} and {} are tangent along a curve",
                            a.describe(),
                            b.describe()
                        )));
                    }
                    contacts.push((c.curve.clone(), range));
                    continue;
                }
                let edge = store.insert(cx, &c.curve, range, ends).0;
                for f in pair.faces {
                    if taken[f].insert(edge) {
                        imprints[f].push(Imprint { edge, pcurve: None });
                    }
                }
            }
        }
    }

    // On coincident faces each takes the boundary of the other that crosses it.
    for &[a, b] in &cuts.coincident {
        for (f, other) in [(a, b), (b, a)] {
            for &edge in &boundary[other] {
                let e = &store.edges[edge];
                let p = e.curve.eval(e.range.mid());
                if m.place(&m.faces[f], p, cx.tol) == Place::In && taken[f].insert(edge) {
                    imprints[f].push(Imprint { edge, pcurve: None });
                }
            }
        }
    }

    // Curves found by the pieces of one face may still lack a pcurve.
    for (f, list) in imprints.iter_mut().enumerate() {
        let face = &m.faces[f];
        for i in list {
            if i.pcurve.is_none() {
                let e = &store.edges[i.edge];
                let found = pcurve(&face.surface, &e.curve, e.range, cx.tol)
                    .and_then(|pc| in_window(&face.surface, face.window, pc, cx.tol));
                i.pcurve = Some(found.ok_or_else(|| {
                    cx.unsupported(format!(
                        "no parameter-space curve on {} for an intersection edge",
                        face.describe()
                    ))
                })?);
            }
        }
    }
    Ok(Graph {
        edges: store.edges,
        pieces,
        imprints,
        coincident: cuts.coincident,
        contacts,
        touch,
        near: cuts.near,
    })
}
