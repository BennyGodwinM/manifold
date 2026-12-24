//! What is worked out from a body once and kept with it. A body never changes,
//! so nothing here goes stale. Where an operation carries a face over unchanged,
//! the entries of that face go with it.

use std::sync::{Arc, OnceLock};

use mf_geom::{ParamCurve, ParamSurface, Surface};
use mf_math::{Aabb3, DVec2, DVec3, Interval, Tol};

use crate::body::{Body, BodyData};
use crate::ids::{EdgeId, FaceId};

/// The key that orders a face among those of its origin, and its tolerances.
pub(crate) type NameKey = (Tol, Vec<(f64, f64)>);

/// Geometry of one face that costs a walk round its loops.
#[derive(Debug, Clone)]
pub struct FaceGeometry {
    /// For each loop, the shift of each coedge in turn (see [`Body::loop_uv`]).
    pub shifts: Vec<Vec<DVec2>>,
    /// Parameter rectangle of the pcurves of the first loop.
    pub window: Option<(Interval, Interval)>,
    /// Box of the edges of the face (empty without any).
    pub edges: Aabb3,
    /// The same for each loop.
    pub loop_edges: Vec<Aabb3>,
    /// Box of the surface over the window, for a face that is not planar.
    pub surface: Option<Aabb3>,
    /// Whether a box could not be found.
    pub failed: bool,
    follows: OnceLock<(f64, Vec<bool>)>,
    /// Box of the surface over all the loops, for a curved face of several.
    pub(crate) curved: OnceLock<Option<Aabb3>>,
    /// Keys that order the faces of one origin: in the surface's parameters,
    /// and in space, each with the tolerances it was made at.
    pub(crate) keys: [OnceLock<NameKey>; 2],
    pub(crate) flux: OnceLock<Option<Flux>>,
}

impl FaceGeometry {
    /// Box holding the face.
    pub fn bounds(&self) -> Aabb3 {
        self.surface.map_or(self.edges, |s| self.edges.union(&s))
    }

    /// For each coedge of the face, loop by loop, what `compute` said of
    /// whether its pcurve follows its edge to within `linear`. It depends on
    /// nothing but the face and `linear`, so the first answer is kept.
    pub fn follows(
        &self,
        linear: f64,
        compute: impl FnOnce() -> Vec<bool>,
    ) -> std::borrow::Cow<'_, [bool]> {
        let mut compute = Some(compute);
        let kept = self
            .follows
            .get_or_init(|| (linear, compute.take().map_or_else(Vec::new, |f| f())));
        match compute {
            Some(f) if kept.0 != linear => f().into(),
            _ => kept.1.as_slice().into(),
        }
    }
}

/// The part of a face in the volume of its shell: the flux of `(p - centre)/3`
/// and the vector area, both over the face with its own sense taken as that of
/// the surface.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Flux {
    pub centre: DVec3,
    pub flux: f64,
    pub area: DVec3,
}

/// Which faces and edges use each edge and vertex.
#[derive(Debug)]
pub(crate) struct Incidence {
    /// Per edge, the faces using it, one entry per coedge in coedge order.
    pub edge_faces: Vec<Vec<FaceId>>,
    /// Per vertex, the distinct faces touching it, in id order.
    pub vertex_faces: Vec<Vec<FaceId>>,
    /// Per vertex, the edges starting or ending there, in id order.
    pub vertex_edges: Vec<Vec<EdgeId>>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Cache {
    incidence: OnceLock<Arc<Incidence>>,
    /// Tolerance at which the body passed every check.
    checked: OnceLock<Tol>,
    faces: OnceLock<Vec<OnceLock<Arc<FaceGeometry>>>>,
    /// Tolerance at which the piece numbers of the names were assigned.
    canonical: OnceLock<Tol>,
    /// Whether nothing but what shares a vertex meets at one, and the linear
    /// tolerance it was looked at with.
    pub(crate) separated: OnceLock<(f64, bool)>,
}

impl Cache {
    /// What still holds of a body with other names.
    pub(crate) fn renamed(&self) -> Cache {
        Cache {
            canonical: OnceLock::new(),
            ..self.clone()
        }
    }

    pub(crate) fn checked(&self) -> Option<&Tol> {
        self.checked.get()
    }
}

/// Two bodies of the same contents are equal whatever has been worked out.
impl PartialEq for Cache {
    fn eq(&self, _: &Cache) -> bool {
        true
    }
}

fn slots<T>(n: usize) -> Vec<OnceLock<T>> {
    std::iter::repeat_with(OnceLock::new).take(n).collect()
}

impl Body {
    pub(crate) fn incidence(&self) -> &Incidence {
        self.cache
            .incidence
            .get_or_init(|| Arc::new(incidence(&self.data)))
    }

    fn face_slots(&self) -> &[OnceLock<Arc<FaceGeometry>>] {
        self.cache
            .faces
            .get_or_init(|| slots(self.data.faces.len()))
    }

    /// Whether the body is known to pass [`Body::check`] at `tol`: it has
    /// passed it at this or a tighter tolerance.
    pub fn is_checked(&self, tol: &Tol) -> bool {
        self.cache
            .checked
            .get()
            .is_some_and(|t| t.linear <= tol.linear && t.angular <= tol.angular)
    }

    pub(crate) fn set_checked(&self, tol: &Tol) {
        // The first tolerance stays; a later one only saves less.
        let _ = self.cache.checked.set(*tol);
    }

    /// Whether the pieces of the names are those assigned at `tol`.
    pub(crate) fn is_canonical(&self, tol: &Tol) -> bool {
        self.cache.canonical.get() == Some(tol)
    }

    pub(crate) fn set_canonical(&self, tol: &Tol) {
        let _ = self.cache.canonical.set(*tol);
    }

    /// Box of the curve of an edge over its range; `None` for an unknown id or
    /// where it cannot be found.
    pub fn edge_bounds(&self, id: EdgeId) -> Option<Aabb3> {
        let e = self.data.edges.get(id.index())?;
        e.curve.bounding_box(e.range).ok()
    }

    /// Shifts, window and boxes of a face; `None` for an unknown id.
    pub fn face_geometry(&self, id: FaceId) -> Option<&FaceGeometry> {
        let face = self.data.faces.get(id.index())?;
        let slot = self.face_slots().get(id.index())?;
        Some(slot.get_or_init(|| {
            let mut out = FaceGeometry {
                shifts: Vec::with_capacity(face.loops.len()),
                window: None,
                edges: Aabb3::EMPTY,
                loop_edges: Vec::with_capacity(face.loops.len()),
                surface: None,
                failed: false,
                follows: OnceLock::new(),
                curved: OnceLock::new(),
                keys: Default::default(),
                flux: OnceLock::new(),
            };
            for &l in &face.loops {
                let (mut u, mut v) = (Interval::EMPTY, Interval::EMPTY);
                let uses = self.loop_uv(l).0;
                let mut bounds = Aabb3::EMPTY;
                for &(c, shift) in &uses {
                    let co = &self.data.coedges[c.index()];
                    match co.pcurve.bounding_box(co.pcurve_range) {
                        Ok(b) => {
                            u = u.union(&Interval::new(b.min.x + shift.x, b.max.x + shift.x));
                            v = v.union(&Interval::new(b.min.y + shift.y, b.max.y + shift.y));
                        }
                        Err(_) => out.failed = true,
                    }
                    if let Some(e) = co.edge {
                        match self.edge_bounds(e) {
                            Some(b) => bounds = bounds.union(&b),
                            None => out.failed = true,
                        }
                    }
                }
                out.window.get_or_insert((u, v));
                out.edges = out.edges.union(&bounds);
                out.loop_edges.push(bounds);
                out.shifts.push(uses.into_iter().map(|u| u.1).collect());
            }
            if !matches!(face.surface, Surface::Plane(_)) {
                match out
                    .window
                    .and_then(|w| face.surface.bounding_box(w.0, w.1).ok())
                {
                    Some(b) => out.surface = Some(b),
                    None => out.failed = true,
                }
            }
            Arc::new(out)
        }))
    }

    /// The same, to be held on to.
    pub fn shared_face_geometry(&self, id: FaceId) -> Option<Arc<FaceGeometry>> {
        self.face_geometry(id)?;
        self.cache.faces.get()?.get(id.index())?.get().cloned()
    }

    /// Gives this body what `source` knows of face `from`, which is face `to`
    /// here, unchanged. The two then share it.
    pub(crate) fn inherit(&self, to: FaceId, source: &Body, from: FaceId) {
        let known = source
            .cache
            .faces
            .get()
            .and_then(|s| s.get(from.index())?.get());
        if let (Some(g), Some(slot)) = (known, self.face_slots().get(to.index())) {
            let _ = slot.set(Arc::clone(g));
        }
    }
}

fn incidence(d: &BodyData) -> Incidence {
    let mut out = Incidence {
        edge_faces: vec![Vec::new(); d.edges.len()],
        vertex_faces: vec![Vec::new(); d.vertices.len()],
        vertex_edges: vec![Vec::new(); d.vertices.len()],
    };
    for c in &d.coedges {
        let face = d.loops[c.loop_.index()].face;
        let mut touched = [c.vertex, None, None];
        if let Some(e) = c.edge {
            out.edge_faces[e.index()].push(face);
            let e = &d.edges[e.index()];
            touched = [c.vertex, Some(e.start), Some(e.end)];
        }
        for v in touched.into_iter().flatten() {
            out.vertex_faces[v.index()].push(face);
        }
    }
    for list in &mut out.vertex_faces {
        list.sort_unstable();
        list.dedup();
    }
    for (i, e) in d.edges.iter().enumerate() {
        let id = EdgeId::from_index(i);
        out.vertex_edges[e.start.index()].push(id);
        if e.end != e.start {
            out.vertex_edges[e.end.index()].push(id);
        }
    }
    out
}
