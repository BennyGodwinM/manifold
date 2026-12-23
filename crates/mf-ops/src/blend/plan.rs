//! What the ends of the blends do to the rest of the body: new points, the
//! curves closing each blend face, shortened edges and corner patches.

use std::collections::BTreeMap;

use mf_geom::{Curve3, ParamCurve, Surface};
use mf_math::{DVec3, Interval};
use mf_topo::{Body, CoedgeId, EdgeId, FaceId, VertexId};

use super::Cx;
use super::meet::Arc;
use super::strip::Strip;
use crate::error::OpsError;

/// A curve closing a blend face; `from` is at `range.lo`.
pub(crate) struct EndCurve {
    pub curve: Curve3,
    pub range: Interval,
    pub from: usize,
    pub to: usize,
}

/// One end of one strip.
#[derive(Clone, Copy)]
pub(crate) struct End {
    pub curve: usize,
    /// The second part of the end curve, where a face divides it.
    pub more: Option<usize>,
    /// Points where the two trim lines stop.
    pub points: [usize; 2],
}

pub(crate) struct Corner {
    pub vertex: VertexId,
    pub surface: Surface,
    pub reversed: bool,
    pub curves: [usize; 3],
}

#[derive(Default)]
pub(crate) struct Plan {
    pub points: Vec<(VertexId, DVec3)>,
    pub curves: Vec<EndCurve>,
    pub ends: Vec<[Option<End>; 2]>,
    /// New point at an end (0 start, 1 end) of an edge that stays.
    pub moved: BTreeMap<(EdgeId, usize), usize>,
    /// Faces whose boundary gains an end curve across the corner at a vertex.
    pub trims: Vec<(FaceId, VertexId, usize)>,
    pub corners: Vec<Corner>,
}

impl Plan {
    pub fn point(&mut self, cx: &Cx, v: VertexId, p: DVec3) -> usize {
        let near = |&(w, q): &(VertexId, DVec3)| w == v && q.distance(p) <= 4.0 * cx.tol.linear;
        if let Some(i) = self.points.iter().position(near) {
            return i;
        }
        self.points.push((v, p));
        self.points.len() - 1
    }

    pub fn curve(&mut self, arc: Arc, a: usize, b: usize) -> usize {
        let (from, to) = if arc.from_a { (a, b) } else { (b, a) };
        self.curves.push(EndCurve {
            curve: arc.curve,
            range: arc.range,
            from,
            to,
        });
        self.curves.len() - 1
    }

    /// Records that the end of `edge` at `vertex` moves to point `p`.
    pub fn shorten(
        &mut self,
        cx: &Cx,
        body: &Body,
        edge: EdgeId,
        vertex: VertexId,
        p: usize,
    ) -> Result<(), OpsError> {
        let e = body.edge(edge).ok_or_else(|| cx.no_edge(edge))?;
        if e.start == e.end {
            return Err(cx.unsupported(format!("closed edge {edge} ends at a blended corner")));
        }
        let end = usize::from(e.end == vertex);
        let at = self.points[p].1;
        let off = e.curve.closest_point(at, cx.tol).distance;
        if off > 10.0 * cx.tol.linear {
            return Err(cx.invalid(format!(
                "a trim line misses edge {edge} next to vertex {vertex}: \
                 the radius is too large or the faces there cannot be blended"
            )));
        }
        match self.moved.insert((edge, end), p) {
            Some(old) if old != p => Err(cx.invalid(format!(
                "two blends shorten edge {edge} to different points (unequal setbacks)"
            ))),
            _ => Ok(()),
        }
    }
}

/// The coedge next to side `i` of a strip at its end `k` (0 start, 1 end).
pub(crate) fn neighbour(body: &Body, s: &Strip, k: usize, i: usize) -> Option<CoedgeId> {
    let c = body.coedge(s.coedges[i])?;
    Some(if (k == 0) != (i == 1) { c.prev } else { c.next })
}
