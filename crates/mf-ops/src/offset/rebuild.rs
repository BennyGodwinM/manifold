//! Building the body again with the same topology on new surfaces.

use std::collections::{BTreeMap, BTreeSet};

use mf_geom::{Line2, ParamCurve, Surface};
use mf_math::{DVec2, DVec3, Interval};
use mf_topo::{
    Body, BodyBuilder, BodyKind, Carried, CoedgeSpec, FaceId, FaceName, TopoError, VertexId,
};

use super::Cx;
use super::edges::{Refit, refit};
use super::pcurve::{Pcurve, fit, reversed, shifted};
use super::{interfere, solve};
use crate::error::OpsError;
use crate::primitives::{degenerate, use_edge};

fn missing(cx: &Cx) -> OpsError {
    cx.invalid("the body refers to something it does not hold")
}

/// The apex or pole of `surface` nearest `old`.
fn singular_point(surface: &Surface, old: DVec3) -> Option<DVec3> {
    match surface {
        Surface::Cone(c) => Some(c.frame().origin + c.frame().z * c.apex_v()),
        Surface::Sphere(s) => {
            let f = s.frame();
            let up = if (old - f.origin).dot(f.z) > 0.0 {
                1.0
            } else {
                -1.0
            };
            Some(f.origin + f.z * (up * s.radius()))
        }
        _ => None,
    }
}

fn new_points(
    cx: &Cx,
    body: &Body,
    surfaces: &[Surface],
    moved: &[bool],
) -> Result<Vec<DVec3>, OpsError> {
    // Seams and tangent edges need a guide at their ends.
    let mut guided = Vec::new();
    for id in body.edge_ids() {
        let faces = body.faces_of_edge(id);
        let seam = matches!(faces[..], [a, b] if a == b);
        if seam || solve::tangent_edge(cx, body, id).is_some() {
            guided.push((id, faces[0]));
        }
    }
    // The guided edges ending at each vertex, in order, and the vertices of
    // degenerate coedges.
    let mut ending: BTreeMap<VertexId, Vec<(mf_topo::EdgeId, FaceId, f64)>> = BTreeMap::new();
    for &(id, face) in &guided {
        let e = body.edge(id).ok_or_else(|| missing(cx))?;
        for (end, t) in [(e.start, e.range.lo), (e.end, e.range.hi)] {
            ending.entry(end).or_default().push((id, face, t));
        }
    }
    let degenerate_at: BTreeSet<VertexId> = body
        .coedge_ids()
        .filter_map(|c| body.coedge(c))
        .filter(|c| c.edge.is_none())
        .filter_map(|c| c.vertex)
        .collect();
    let mut out = Vec::new();
    for v in body.vertex_ids() {
        let old = body.vertex(v).ok_or_else(|| missing(cx))?.point;
        let faces = body.faces_at_vertex(v);
        if !faces.iter().any(|f| moved[f.0 as usize]) {
            out.push(old);
            continue;
        }
        let around: Vec<&Surface> = faces.iter().map(|f| &surfaces[f.0 as usize]).collect();
        if degenerate_at.contains(&v)
            && let [only] = around[..]
        {
            out.push(singular_point(only, old).ok_or_else(|| missing(cx))?);
            continue;
        }
        let mut guides = Vec::new();
        for &(id, face, t) in ending.get(&v).into_iter().flatten() {
            let e = body.edge(id).ok_or_else(|| missing(cx))?;
            let surface = &body.face(face).ok_or_else(|| missing(cx))?.surface;
            let n = solve::signed(surface, old, cx.tol).1;
            if let Some(across) = n.cross(e.curve.derivs(t)[1]).try_normalize() {
                guides.push((across, old));
            }
        }
        out.push(solve::meet(cx, &around, &guides, old).ok_or_else(|| {
            cx.invalid(format!(
                "the faces at vertex {v} no longer meet in one point: the change is too large, \
                 or a face would need new neighbours"
            ))
        })?);
    }
    Ok(out)
}

struct NewEdge {
    refit: Refit,
    /// The faces the refit's intersection pcurves belong to.
    faces: [FaceId; 2],
}

fn new_edges(
    cx: &Cx,
    body: &Body,
    surfaces: &[Surface],
    moved: &[bool],
    points: &[DVec3],
) -> Result<Vec<NewEdge>, OpsError> {
    body.edge_ids()
        .map(|id| {
            let e = body.edge(id).ok_or_else(|| missing(cx))?;
            let faces = body.faces_of_edge(id);
            let [a, b] = faces[..] else {
                return Err(missing(cx));
            };
            let ends = (points[e.start.0 as usize], points[e.end.0 as usize]);
            let still = !moved[a.0 as usize]
                && !moved[b.0 as usize]
                && body.vertex(e.start).is_some_and(|v| v.point == ends.0)
                && body.vertex(e.end).is_some_and(|v| v.point == ends.1);
            let refit = if still {
                Refit {
                    curve: e.curve.clone(),
                    range: e.range,
                    uv: None,
                }
            } else {
                let pair = [&surfaces[a.0 as usize], &surfaces[b.0 as usize]];
                refit(cx, e, pair, ends)?
            };
            Ok(NewEdge {
                refit,
                faces: [a, b],
            })
        })
        .collect()
}

/// The pcurve of a coedge on its new surface, on the same turn as the old one.
fn coedge_pcurve(
    cx: &Cx,
    surface: &Surface,
    face: FaceId,
    edge: &NewEdge,
    back: bool,
    old: DVec2,
) -> Result<Pcurve, OpsError> {
    let seam = edge.faces[0] == edge.faces[1];
    let given = edge
        .refit
        .uv
        .as_ref()
        .filter(|_| !seam)
        .map(|uv| uv[usize::from(edge.faces[0] != face)].clone());
    let pc = match given {
        Some(pc) => pc,
        None => fit(surface, &edge.refit.curve, edge.refit.range, cx.tol).ok_or_else(|| {
            cx.unsupported("an edge cannot be followed in a face's parameter space")
        })?,
    };
    let pc = if back { reversed(&pc) } else { pc };
    shifted(surface, pc, old, cx.tol).ok_or_else(|| cx.invalid("cannot move a pcurve by a period"))
}

/// The pole or apex side of the parameter rectangle on the new surface.
fn singular_side(
    cx: &Cx,
    surface: &Surface,
    old: (&mf_geom::Curve2, Interval),
) -> Result<Pcurve, OpsError> {
    let (a, b) = (old.0.eval(old.1.lo), old.0.eval(old.1.hi));
    let v = match surface {
        Surface::Cone(c) => c.apex_v(),
        _ => a.y,
    };
    let (a, b) = (DVec2::new(a.x, v), DVec2::new(b.x, v));
    let line = Line2::through(a, b).map_err(|e| cx.geometry(e))?;
    Ok((
        mf_geom::Curve2::Line(line),
        Interval::new(0.0, a.distance(b)),
    ))
}

/// The body with face `i` on `surfaces[i]`, renamed by `names` if given.
pub(super) fn run(
    cx: &Cx,
    body: &Body,
    surfaces: &[Surface],
    names: Option<&[Option<FaceName>]>,
) -> Result<Body, OpsError> {
    if surfaces.len() != body.face_ids().len() {
        return Err(missing(cx));
    }
    let moved: Vec<bool> = body
        .face_ids()
        .zip(surfaces)
        .map(|(f, new)| body.face(f).is_some_and(|f| f.surface != *new))
        .collect();
    let points = new_points(cx, body, surfaces, &moved)?;
    let edges = new_edges(cx, body, surfaces, &moved, &points)?;

    let mut b = BodyBuilder::new(BodyKind::Solid);
    let vertices: Vec<VertexId> = points.iter().map(|&p| b.vertex(p)).collect();
    let mut ids = BTreeMap::new();
    for (i, id) in body.edge_ids().enumerate() {
        let e = body.edge(id).ok_or_else(|| missing(cx))?;
        let r = &edges[i].refit;
        let new = b.edge(
            r.curve.clone(),
            r.range,
            vertices[e.start.0 as usize],
            vertices[e.end.0 as usize],
        );
        ids.insert(id, (i, new));
    }
    // Faces that come out as they went in need no second look.
    let mut carried = Vec::new();
    for (i, fid) in body.face_ids().enumerate() {
        let face = body.face(fid).ok_or_else(|| missing(cx))?;
        let surface = &surfaces[i];
        let name = names.map_or(face.name, |n| n[i]);
        let new = b.face(surface.clone(), face.reversed, name);
        carried.push(Carried {
            face: new,
            source: 0,
            from: fid,
        });
        for &l in &face.loops {
            let mut specs: Vec<CoedgeSpec> = Vec::new();
            for c in body.coedges_of_loop(l) {
                let c = body.coedge(c).ok_or_else(|| missing(cx))?;
                let Some(old) = c.edge else {
                    let v = c.vertex.ok_or_else(|| missing(cx))?;
                    let pc = if moved[i] {
                        singular_side(cx, surface, (&c.pcurve, c.pcurve_range))?
                    } else {
                        (c.pcurve.clone(), c.pcurve_range)
                    };
                    specs.push(degenerate(vertices[v.0 as usize], pc));
                    continue;
                };
                let &(k, id) = ids.get(&old).ok_or_else(|| missing(cx))?;
                let e = body.edge(old).ok_or_else(|| missing(cx))?;
                let same =
                    !moved[i] && edges[k].refit.curve == e.curve && edges[k].refit.range == e.range;
                let pc = if same {
                    (c.pcurve.clone(), c.pcurve_range)
                } else {
                    let near = c.pcurve.eval(c.pcurve_range.mid());
                    coedge_pcurve(cx, surface, fid, &edges[k], c.reversed, near)?
                };
                specs.push(use_edge(id, c.reversed, pc));
            }
            b.add_loop(new, specs);
        }
    }
    let built = if cx.opts.full_check {
        b.build(cx.tol)
    } else {
        b.build_carrying(cx.tol, &[body], &carried)
    };
    let built = built.map_err(|source| match source {
        TopoError::Invalid(defects) => cx.invalid(format!(
            "the change is too large for the part: the result would be invalid ({})",
            defects.first().map(ToString::to_string).unwrap_or_default()
        )),
        source => OpsError::Topology {
            operation: cx.op,
            source,
        },
    })?;
    if moved.contains(&true) {
        interfere::check(cx, &built)?;
    }
    Ok(built)
}
