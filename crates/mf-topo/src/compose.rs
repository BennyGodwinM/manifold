//! New bodies from existing ones: feature assignment and disjoint union.

use std::collections::{BTreeMap, BTreeSet};

use mf_math::Tol;

use crate::body::{Body, BodyData};
use crate::error::TopoError;
use crate::ids::{CoedgeId, EdgeId, FaceId, LoopId, ShellId, VertexId};
use crate::name::{FaceName, Origin, assign, nested};

impl Body {
    /// The body with `feature` set on every face origin whose feature is 0.
    ///
    /// Pieces are kept, except where this turns two different origins (feature
    /// 0 and `feature`, same role and element) into one: the faces of that
    /// origin are then numbered from 1 in the order of their old names. A name
    /// that stays unique never changes its piece.
    pub fn with_feature(&self, feature: u64) -> Body {
        let mut data = self.data.clone();
        let mut groups: BTreeMap<Origin, Vec<(FaceName, usize)>> = BTreeMap::new();
        for (i, f) in data.faces.iter_mut().enumerate() {
            if let Some(n) = &mut f.name {
                let old = *n;
                if n.origin.feature == 0 {
                    n.origin.feature = feature;
                }
                groups.entry(n.origin).or_default().push((old, i));
            }
        }
        for (origin, mut faces) in groups {
            faces.sort_unstable();
            // Sorted, so differing ends mean two old origins.
            if faces.first().map(|f| f.0.origin) == faces.last().map(|f| f.0.origin) {
                continue;
            }
            for (piece, (_, i)) in (1..).zip(faces) {
                data.faces[i].name = Some(FaceName { origin, piece });
            }
        }
        // Only names change, so what is known of the geometry holds.
        let cache = self.cache.renamed();
        Body { data, cache }
    }

    /// The body as the copy `marker` (see [`crate::name::instance_marker`]):
    /// every named face gets that instance, or a combination of it with the
    /// one it has. Pieces are kept.
    #[must_use]
    pub fn with_instance(&self, marker: u64) -> Body {
        let mut data = self.data.clone();
        for name in data.faces.iter_mut().filter_map(|f| f.name.as_mut()) {
            name.origin.instance = nested(name.origin.instance, marker);
        }
        let cache = self.cache.renamed();
        Body { data, cache }
    }

    /// The body with the pieces of all face names reassigned by the rules of
    /// [`crate::name`].
    pub fn with_canonical_pieces(&self, tol: &Tol) -> Body {
        let mut body = self.clone();
        assign(&mut body, tol, None);
        body
    }

    /// One body with all the shells of the inputs: a disjoint union, without
    /// any geometric test that the inputs are apart. All must be of one kind.
    /// Names are kept, except that the faces of an origin that occurs in two or
    /// more inputs are numbered anew by the rules of [`crate::name`] (`tol`
    /// compares their geometry); no other piece changes.
    pub fn merge(bodies: &[Body], tol: &Tol) -> Result<Body, TopoError> {
        let Some(first) = bodies.first() else {
            return Err(TopoError::NothingToMerge);
        };
        if bodies.iter().any(|b| b.kind() != first.kind()) {
            return Err(TopoError::MixedKinds);
        }
        let mut out = BodyData {
            kind: first.kind(),
            vertices: Vec::new(),
            edges: Vec::new(),
            coedges: Vec::new(),
            loops: Vec::new(),
            faces: Vec::new(),
            shells: Vec::new(),
        };
        let (mut seen, mut shared) = (BTreeSet::new(), BTreeSet::new());
        for body in bodies {
            let origins: BTreeSet<Origin> = body
                .data
                .faces
                .iter()
                .filter_map(|f| f.name.map(|n| n.origin))
                .collect();
            for o in origins {
                if !seen.insert(o) {
                    shared.insert(o);
                }
            }
            append(&mut out, &body.data);
        }
        // Rejects a total too large for the id type.
        let mut body = Body::try_from(out)?;
        assign(&mut body, tol, Some(&shared));
        Ok(body)
    }
}

/// Copies `d` onto the end of `out`, shifting every id.
fn append(out: &mut BodyData, d: &BodyData) {
    let nv = out.vertices.len();
    let ne = out.edges.len();
    let nc = out.coedges.len();
    let nl = out.loops.len();
    let nf = out.faces.len();
    let ns = out.shells.len();
    let vertex = |v: VertexId| VertexId::from_index(v.index().saturating_add(nv));
    let edge = |e: EdgeId| EdgeId::from_index(e.index().saturating_add(ne));
    let coedge = |c: CoedgeId| CoedgeId::from_index(c.index().saturating_add(nc));
    let loop_ = |l: LoopId| LoopId::from_index(l.index().saturating_add(nl));
    let face = |f: FaceId| FaceId::from_index(f.index().saturating_add(nf));
    out.vertices.extend_from_slice(&d.vertices);
    out.edges.extend(d.edges.iter().cloned().map(|mut e| {
        (e.start, e.end) = (vertex(e.start), vertex(e.end));
        e
    }));
    out.coedges.extend(d.coedges.iter().cloned().map(|mut c| {
        c.edge = c.edge.map(edge);
        c.vertex = c.vertex.map(vertex);
        c.loop_ = loop_(c.loop_);
        c.next = coedge(c.next);
        c.prev = coedge(c.prev);
        c.mate = c.mate.map(coedge);
        c
    }));
    out.loops.extend(d.loops.iter().copied().map(|mut l| {
        l.face = face(l.face);
        l.first_coedge = coedge(l.first_coedge);
        l
    }));
    out.faces.extend(d.faces.iter().cloned().map(|mut f| {
        f.loops.iter_mut().for_each(|l| *l = loop_(*l));
        f.shell = ShellId::from_index(f.shell.index().saturating_add(ns));
        f
    }));
    out.shells.extend(d.shells.iter().cloned().map(|mut s| {
        s.faces.iter_mut().for_each(|f| *f = face(*f));
        s
    }));
}
