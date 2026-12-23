//! Rebuilds each face from its split boundary and the curves imprinted on it,
//! by tracing the loops of that arrangement in parameter space.

use mf_geom::{Curve2, Line2, ParamCurve, ParamSurface};
use mf_math::{DVec2, Interval};

use super::Cx;
use super::input::{FaceIn, Model, Use};
use super::pcurve::{Pcurve, follows, in_window, pcurve, reversed};
use super::region::param_step;
use super::split::Graph;
use super::trace::trace;
use crate::error::OpsError;

/// Samples per curved pcurve when measuring areas.
const SAMPLES: usize = 48;

/// A directed use of a graph edge (or of a singular vertex) on a face.
#[derive(Debug, Clone)]
pub(crate) struct Half {
    /// Graph edge, or `None` for a degenerate side.
    pub edge: Option<usize>,
    /// Whether it runs against the graph edge.
    pub reversed: bool,
    pub pcurve: Curve2,
    pub range: Interval,
    /// Added to the pcurve to place it in the face's parameter window.
    pub shift: DVec2,
    /// Start and end vertex.
    pub ends: [usize; 2],
}

impl Half {
    pub fn point(&self, f: f64) -> DVec2 {
        self.pcurve.eval(self.range.lerp(f)) + self.shift
    }

    pub fn polyline(&self) -> Vec<DVec2> {
        let n = if matches!(self.pcurve, Curve2::Line(_)) {
            1
        } else {
            SAMPLES
        };
        (0..=n).map(|i| self.point(i as f64 / n as f64)).collect()
    }

    pub fn twin(&self) -> Half {
        let (pcurve, range) = reversed(&(self.pcurve.clone(), self.range));
        Half {
            edge: self.edge,
            reversed: !self.reversed,
            pcurve,
            range,
            shift: self.shift,
            ends: [self.ends[1], self.ends[0]],
        }
    }
}

/// A piece of a face: its outer loop, then its holes.
#[derive(Debug, Clone)]
pub(crate) struct SubFace {
    /// Input face it came from.
    pub face: usize,
    pub loops: Vec<Vec<Half>>,
}

/// The boundary half-edges of a face and which of them are imprinted.
struct Plan {
    halves: Vec<Half>,
    /// Index of the opposite half of an imprinted one.
    twin: Vec<Option<usize>>,
}

fn no_pcurve(cx: &Cx, face: &FaceIn) -> OpsError {
    cx.unsupported(format!(
        "no parameter-space curve for an edge of {}",
        face.describe()
    ))
}

/// The split boundary of one coedge, in loop order.
fn boundary(
    cx: &Cx,
    g: &Graph,
    face: &FaceIn,
    u: &Use,
    edge: usize,
    out: &mut Vec<Half>,
) -> Result<(), OpsError> {
    let mut pieces = g.pieces[edge].clone();
    if u.reversed {
        pieces.reverse();
    }
    for p in pieces {
        let ge = &g.edges[p.edge];
        let (a, b) = if u.reversed {
            (1.0 - p.to, 1.0 - p.from)
        } else {
            (p.from, p.to)
        };
        let range = Interval {
            lo: u.range.lerp(a),
            hi: u.range.lerp(b),
        };
        let against = u.reversed != p.flipped;
        let mut pc: Pcurve = (u.pcurve.clone(), range);
        let mut shift = u.shift;
        // A merged edge may be parametrised differently from this one.
        let forward = if against { reversed(&pc) } else { pc.clone() };
        if !follows(&face.surface, &forward, &ge.curve, ge.range, cx.tol) {
            let found = pcurve(&face.surface, &ge.curve, ge.range, cx.tol)
                .and_then(|x| in_window(&face.surface, face.window, x, cx.tol))
                .ok_or_else(|| no_pcurve(cx, face))?;
            pc = if against { reversed(&found) } else { found };
            // Keep it on the same turn as the coedge it replaces.
            let was = u.pcurve.eval(range.mid()) + u.shift;
            let now = pc.0.eval(pc.1.mid());
            let turn = |d: f64, p: Option<f64>| p.map_or(0.0, |p| (d / p).round() * p);
            shift = DVec2::new(
                turn(was.x - now.x, face.surface.period_u()),
                turn(was.y - now.y, face.surface.period_v()),
            );
        }
        let ends = if against {
            [ge.ends[1], ge.ends[0]]
        } else {
            ge.ends
        };
        out.push(Half {
            edge: Some(p.edge),
            reversed: against,
            pcurve: pc.0,
            range: pc.1,
            shift,
            ends,
        });
    }
    Ok(())
}

/// A degenerate side, split where imprinted curves reach the singular point.
fn degenerate(
    cx: &Cx,
    u: &Use,
    arrivals: &[DVec2],
    eps: DVec2,
    out: &mut Vec<Half>,
) -> Result<(), OpsError> {
    let a = u.pcurve.eval(u.range.lo) + u.shift;
    let b = u.pcurve.eval(u.range.hi) + u.shift;
    let mut stops = vec![0.0, 1.0];
    for p in arrivals {
        let f = (p.x - a.x) / (b.x - a.x);
        let clear = |x: f64| (p.x - x).abs() > eps.x;
        if f > 0.0 && f < 1.0 && clear(a.x) && clear(b.x) && (p.y - a.y).abs() <= eps.y.max(1e-6) {
            stops.push(f);
        }
    }
    stops.sort_by(f64::total_cmp);
    stops.dedup_by(|x, y| (*x - *y).abs() * (b.x - a.x).abs() <= eps.x);
    for w in stops.windows(2) {
        let (p, q) = (a.lerp(b, w[0]), a.lerp(b, w[1]));
        let line = Line2::through(p - u.shift, q - u.shift)
            .map_err(|_| cx.unsupported("a degenerate side cannot be split"))?;
        out.push(Half {
            edge: None,
            reversed: false,
            pcurve: Curve2::Line(line),
            range: Interval {
                lo: 0.0,
                hi: p.distance(q),
            },
            shift: u.shift,
            ends: [u.vertex, u.vertex],
        });
    }
    Ok(())
}

fn plan(cx: &Cx, m: &Model, g: &Graph, f: usize, eps: DVec2) -> Result<Plan, OpsError> {
    let face = &m.faces[f];
    let mut imprinted = Vec::new();
    for i in &g.imprints[f] {
        let e = &g.edges[i.edge];
        let (pc, range) = i.pcurve.clone().ok_or_else(|| no_pcurve(cx, face))?;
        imprinted.push(Half {
            edge: Some(i.edge),
            reversed: false,
            pcurve: pc,
            range,
            shift: DVec2::ZERO,
            ends: e.ends,
        });
    }
    let mut halves = Vec::new();
    for u in face.loops.iter().flatten() {
        match u.edge {
            Some(e) => boundary(cx, g, face, u, e, &mut halves)?,
            None => {
                let arrivals: Vec<DVec2> = imprinted
                    .iter()
                    .flat_map(|h| [(h.ends[0], h.point(0.0)), (h.ends[1], h.point(1.0))])
                    .filter(|(v, _)| *v == u.vertex)
                    .map(|(_, p)| p)
                    .collect();
                degenerate(cx, u, &arrivals, eps, &mut halves)?;
            }
        }
    }
    let mut twin = vec![None; halves.len()];
    for h in imprinted {
        let n = halves.len();
        let other = h.twin();
        halves.push(h);
        halves.push(other);
        twin.extend([Some(n + 1), Some(n)]);
    }
    Ok(Plan { halves, twin })
}

/// Every face of both bodies split into its pieces.
pub(crate) fn faces(cx: &Cx, m: &Model, g: &Graph) -> Result<Vec<SubFace>, OpsError> {
    let mut out = Vec::new();
    for (f, face) in m.faces.iter().enumerate() {
        let eps = param_step(&face.surface, face.window, cx.tol.linear);
        let p = plan(cx, m, g, f, eps)?;
        if g.imprints[f].is_empty() {
            // Nothing divides it: keep its loops as they are.
            let mut rest = p.halves.into_iter();
            let mut loops = Vec::new();
            for l in &face.loops {
                let n: usize = l
                    .iter()
                    .map(|u| u.edge.map_or(1, |e| g.pieces[e].len()))
                    .sum();
                loops.push(rest.by_ref().take(n).collect());
            }
            out.push(SubFace { face: f, loops });
            continue;
        }
        for loops in trace(cx, face, false, p.halves, p.twin)? {
            out.push(SubFace { face: f, loops });
        }
    }
    Ok(out)
}
