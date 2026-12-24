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

use crate::reason::Reason;

/// Least height, in parameter space, at which a degenerate side is told apart
/// from the line it is split on; parameters are angles or lengths near one.
const LEVEL: f64 = 1e-6;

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
    /// Loops of the input face that were left out of the model and lie in this
    /// piece, by their places among its loops.
    pub left_out: Vec<u32>,
}

/// The boundary half-edges of a face and which of them are imprinted.
struct Plan {
    halves: Vec<Half>,
    /// Index of the opposite half of an imprinted one.
    twin: Vec<Option<usize>>,
}

fn no_pcurve(cx: &Cx, face: &FaceIn) -> OpsError {
    cx.unsupported(Reason::NoPcurve {
        face: face.describe(),
    })
}

/// Whether each coedge of a face, loop by loop, follows its own edge.
fn own_pcurves(cx: &Cx, m: &Model, face: &FaceIn) -> Vec<bool> {
    let uses = face.loops.iter().flatten();
    uses.map(|u| {
        u.edge.is_some_and(|e| {
            let e = &m.edges[e];
            let pc = (u.pcurve.clone(), u.range);
            let forward = if u.reversed { reversed(&pc) } else { pc };
            follows(&face.surface, &forward, &e.curve, e.range, cx.tol)
        })
    })
    .collect()
}

/// The split boundary of one coedge, in loop order. `own` says whether it
/// follows its edge as that was before splitting.
#[allow(clippy::too_many_arguments)]
fn boundary(
    cx: &Cx,
    m: &Model,
    g: &Graph,
    face: &FaceIn,
    u: &Use,
    edge: usize,
    own: bool,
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
        // Where nothing was split or merged the answer is the kept one.
        let was = &m.edges[edge];
        let untouched = p.from == 0.0
            && p.to == 1.0
            && !p.flipped
            && ge.range == was.range
            && ge.curve == was.curve;
        let holds = (own && untouched) || {
            let forward = if against { reversed(&pc) } else { pc.clone() };
            follows(&face.surface, &forward, &ge.curve, ge.range, cx.tol)
        };
        if !holds {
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
        if f > 0.0 && f < 1.0 && clear(a.x) && clear(b.x) && (p.y - a.y).abs() <= eps.y.max(LEVEL) {
            stops.push(f);
        }
    }
    stops.sort_by(f64::total_cmp);
    stops.dedup_by(|x, y| (*x - *y).abs() * (b.x - a.x).abs() <= eps.x);
    for w in stops.windows(2) {
        let (p, q) = (a.lerp(b, w[0]), a.lerp(b, w[1]));
        let (pcurve, range) =
            line_piece(p, q, u.shift).ok_or_else(|| cx.unsupported(Reason::DegenerateSide))?;
        out.push(Half {
            edge: None,
            reversed: false,
            pcurve,
            range,
            shift: u.shift,
            ends: [u.vertex, u.vertex],
        });
    }
    Ok(())
}

/// The pcurve of the stretch from `p` to `q` of a degenerate side drawn at
/// `shift`.
fn line_piece(p: DVec2, q: DVec2, shift: DVec2) -> Option<(Curve2, Interval)> {
    let line = Line2::through(p - shift, q - shift).ok()?;
    let range = Interval {
        lo: 0.0,
        hi: p.distance(q),
    };
    Some((Curve2::Line(line), range))
}

/// The pcurve [`degenerate`] writes for a side that nothing divides.
pub(crate) fn degenerate_side(
    pcurve: &Curve2,
    range: Interval,
    shift: DVec2,
    eps: DVec2,
) -> Option<(Curve2, Interval)> {
    let a = pcurve.eval(range.lo) + shift;
    let b = pcurve.eval(range.hi) + shift;
    if (b.x - a.x).abs() <= eps.x {
        return None;
    }
    line_piece(a.lerp(b, 0.0), a.lerp(b, 1.0), shift)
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
    // Loops are left out only of checked bodies, whose pcurves follow, and
    // what is kept with the face counts every loop.
    let own = if face.left_out.is_empty() {
        face.geometry
            .follows(cx.tol.linear, || own_pcurves(cx, m, face))
    } else {
        vec![true; face.loops.iter().map(Vec::len).sum()].into()
    };
    let mut halves = Vec::new();
    for (n, u) in face.loops.iter().flatten().enumerate() {
        match u.edge {
            Some(e) => {
                let own = own.get(n) == Some(&true);
                boundary(cx, m, g, face, u, e, own, &mut halves)?;
            }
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
            out.push(SubFace {
                face: f,
                loops,
                left_out: Vec::new(),
            });
            continue;
        }
        for loops in trace(cx, face, false, p.halves, p.twin)? {
            out.push(SubFace {
                face: f,
                loops,
                left_out: Vec::new(),
            });
        }
    }
    Ok(out)
}
