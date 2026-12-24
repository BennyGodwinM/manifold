//! Solids swept from a planar profile: [`extrude`] (Pad, Pocket) and
//! [`revolve`] (Shaft, Groove).
//!
//! Every result is a checked solid. Side faces are named
//! [`Role::Side`](mf_topo::Role::Side) with the `element` of the profile curve
//! that swept them; caps are [`Role::StartCap`](mf_topo::Role::StartCap) and
//! [`Role::EndCap`](mf_topo::Role::EndCap) with element 0. The feature is 0;
//! set it with [`Body::with_feature`](mf_topo::Body::with_feature).

mod check;
mod draft;
mod extrude;
mod faces;
mod profile;
mod revolve;
mod seg;
mod surfaces;

pub use extrude::extrude;
pub use profile::{MAX_CURVES, Profile, ProfileCurve};
pub use revolve::revolve;

use mf_geom::{Circle2, Curve2, Curve3, ParamCurve, Plane, Surface};
use mf_math::{DVec2, DVec3, Frame, Interval};
use mf_topo::{BodyBuilder, CoedgeSpec, EdgeId, FaceName, Role};

use crate::error::OpsError;
use crate::primitives::{bad, geom, line2, span, use_edge};

use crate::reason::Reason;

fn name(role: Role, element: u64) -> Option<FaceName> {
    Some(FaceName::new(0, role, element))
}

/// An edge already in the builder, with the geometry that pcurves come from.
#[derive(Debug, Clone)]
struct Placed {
    id: EdgeId,
    curve: Curve3,
    range: Interval,
}

impl Placed {
    fn add(
        b: &mut BodyBuilder,
        curve: Curve3,
        range: Interval,
        (start, end): (mf_topo::VertexId, mf_topo::VertexId),
    ) -> Self {
        let id = b.edge(curve.clone(), range, start, end);
        Placed { id, curve, range }
    }
}

fn in_plane(f: &Frame, p: DVec3) -> DVec2 {
    let l = f.point_to_local(p);
    DVec2::new(l.x, l.y)
}

fn direction_in_plane(f: &Frame, d: DVec3) -> DVec2 {
    let l = f.vector_to_local(d);
    DVec2::new(l.x, l.y)
}

/// The pcurve, in the edge direction and with the edge's parameters (lengths
/// for lines), of an edge lying in the plane `f`.
fn plane_pcurve(
    op: &'static str,
    f: &Frame,
    edge: &Placed,
) -> Result<(Curve2, Interval), OpsError> {
    match &edge.curve {
        Curve3::Line(_) => line2(
            op,
            in_plane(f, edge.curve.eval(edge.range.lo)),
            in_plane(f, edge.curve.eval(edge.range.hi)),
        ),
        Curve3::Circle(c) => {
            let own = c.frame();
            let circle = geom(
                op,
                Circle2::new(
                    in_plane(f, own.origin),
                    direction_in_plane(f, own.x),
                    c.radius(),
                    own.z.dot(f.z) < 0.0,
                ),
            )?;
            Ok((Curve2::Circle(circle), edge.range))
        }
        Curve3::Nurbs(n) => {
            let points = n.points().iter().map(|&p| in_plane(f, p)).collect();
            let flat = geom(
                op,
                mf_geom::NurbsCurve2::new(
                    n.degree(),
                    n.knots().to_vec(),
                    points,
                    n.weights().map(<[f64]>::to_vec),
                ),
            )?;
            Ok((Curve2::Nurbs(flat), edge.range))
        }
        Curve3::Ellipse(_) => Err(bad(op, Reason::InternalEllipseEdge)),
    }
}

/// A coedge running against its edge when `reversed`, given the pcurve in the
/// edge direction.
fn oriented(edge: EdgeId, reversed: bool, (pcurve, range): (Curve2, Interval)) -> CoedgeSpec {
    if reversed {
        let turned = span(
            pcurve.reversed_param(range.hi),
            pcurve.reversed_param(range.lo),
        );
        use_edge(edge, true, (pcurve.reversed(), turned))
    } else {
        use_edge(edge, false, (pcurve, range))
    }
}

/// Adds a planar face whose loops (outer first) are chains of edges, each with
/// its sense.
fn planar_face(
    op: &'static str,
    b: &mut BodyBuilder,
    frame: Frame,
    name: Option<FaceName>,
    loops: &[Vec<(&Placed, bool)>],
) -> Result<(), OpsError> {
    let face = b.face(Surface::Plane(Plane::new(frame)), false, name);
    for chain in loops {
        let mut coedges = Vec::with_capacity(chain.len());
        for &(edge, reversed) in chain {
            coedges.push(oriented(edge.id, reversed, plane_pcurve(op, &frame, edge)?));
        }
        b.add_loop(face, coedges);
    }
    Ok(())
}
