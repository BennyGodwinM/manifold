//! Contacts that do not cross: surfaces touching along a curve or at a point,
//! and vertices or edges resting on a face.

use mf_geom::{Curve3, ParamCurve, ParamSurface, Surface};
use mf_math::{DVec3, Interval, Tol};
use mf_topo::Body;

use super::arrange::{Half, SubFace};
use super::classify::{Class, Classified};
use super::cuts::surface_params;
use super::input::Model;
use super::region::{Place, curve_distance, inside};
use super::split::Graph;
use super::{Cx, Op};
use crate::error::OpsError;

/// Whether two surfaces tangent along `range` of a curve stay on their own
/// sides of each other: on both sides of the curve, at three places along it,
/// the first surface is away from the second in the same direction.
pub(crate) fn non_crossing(
    a: &Surface,
    b: &Surface,
    curve: &Curve3,
    range: Interval,
    tol: &Tol,
) -> bool {
    let step = 30.0 * tol.linear.sqrt();
    let foot = |s: &Surface, p: DVec3| {
        let r = s.closest_point(p, tol);
        (s.eval(r.u, r.v), s.normal(r.u, r.v))
    };
    let mut sign = 0.0;
    for f in [0.21, 0.5, 0.79] {
        let t = range.lerp(f);
        let p = curve.eval(t);
        let Some(side) = foot(a, p).1.cross(curve.derivs(t)[1]).try_normalize() else {
            return false;
        };
        for way in [-step, step] {
            let q = foot(a, p + side * way).0;
            let (on_b, normal) = foot(b, q);
            let d = (q - on_b).dot(normal);
            if d.abs() <= tol.linear || d * sign < 0.0 {
                return false;
            }
            sign = d.signum();
        }
    }
    true
}

/// The answer when one operand, or both apart, already is the result.
pub(crate) fn whole(
    op: Op,
    cx: &Cx,
    g: &Graph,
    pieces: &[Classified],
    m: &Model,
    [a, b]: [&Body; 2],
) -> Result<Option<Body>, OpsError> {
    let all = |body: usize, classes: &[Class]| {
        pieces
            .iter()
            .filter(|c| m.faces[c.piece.face].body == body)
            .all(|c| classes.contains(&c.class))
    };
    use Class::{Inside, Outside, Same};
    if all(0, &[Outside]) && all(1, &[Outside]) {
        return match op {
            Op::Union => lumps(cx, g, a, b).map(Some),
            Op::Subtract => Ok(Some(a.clone())),
            Op::Intersect => Ok(None),
        };
    }
    // With shared faces the ordinary selection runs instead: it keeps the
    // shared regions under the first body's names, so references made to the
    // first body's faces survive a second body that swallows it.
    if pieces.iter().any(|c| c.class == Same) {
        return Ok(None);
    }
    let b_in_a = all(1, &[Inside]) && all(0, &[Outside]);
    let a_in_b = all(0, &[Inside]) && all(1, &[Outside]);
    Ok(match op {
        Op::Union if b_in_a => Some(a.clone()),
        Op::Union if a_in_b => Some(b.clone()),
        Op::Intersect if a_in_b => Some(a.clone()),
        Op::Intersect if b_in_a => Some(b.clone()),
        _ => None,
    })
}

/// Two bodies that share no volume and no face, as the lumps of one.
fn lumps(cx: &Cx, g: &Graph, a: &Body, b: &Body) -> Result<Body, OpsError> {
    if !g.touch.is_empty() && !cx.opts.allow_touching_lumps {
        return Err(cx.unsupported(
            "the bodies touch from outside: their union would not be manifold \
             (BooleanOptions::allow_touching_lumps keeps them as separate lumps)",
        ));
    }
    let body =
        Body::merge(&[a.clone(), b.clone()], cx.tol).map_err(|source| OpsError::Topology {
            operation: cx.op,
            source,
        })?;
    if let Some(d) = body.check(cx.tol).first() {
        return Err(cx.unsupported(format!("the two lumps do not make a valid body ({d})")));
    }
    Ok(body)
}

/// Refuses a selection whose boundary touches itself: a point where one kept
/// piece passes through while another one is there too.
pub(crate) fn self_touch(
    cx: &Cx,
    m: &Model,
    g: &Graph,
    kept: &[(usize, &[Vec<Half>])],
    pieces_of: &[usize],
) -> Result<(), OpsError> {
    let near = 4.0 * cx.tol.linear;
    for &p in &g.touch {
        let mut through = None;
        let mut others = Vec::new();
        let mut k = 0;
        while k < kept.len() {
            // Kept pieces of one face are next to each other.
            let f = kept[k].0;
            let count = kept[k..].iter().take_while(|x| x.0 == f).count();
            let group = &kept[k..k + count];
            k += count;
            let face = &m.faces[f];
            if !face.bounds.contains(p) || m.place(face, p, cx.tol) == Place::Out {
                continue;
            }
            // Placing projects onto the surface: the point must be on it.
            let uv = surface_params(cx, &face.surface, face.window, p);
            if face.surface.eval(uv.x, uv.y).distance(p) > near {
                continue;
            }
            let bounded = group.iter().filter(|(_, loops)| {
                let halves = || loops.iter().flatten();
                halves().filter_map(|h| h.edge).any(|e| {
                    // A seam is inside the face.
                    let seam = halves().filter(|h| h.edge == Some(e)).count() > 1;
                    let e = &g.edges[e];
                    !seam && curve_distance(&e.curve, e.range, p, cx.tol).0 <= near
                })
            });
            let bounded = bounded.count();
            if bounded > 0 {
                others.extend(std::iter::repeat_n(f, bounded));
                continue;
            }
            let here = count == pieces_of[f]
                || group.iter().any(|(_, loops)| {
                    let loops = loops
                        .iter()
                        .map(|l| l.iter().map(|h| (&h.pcurve, h.range, h.shift)));
                    inside(loops, uv)
                });
            if here {
                if let Some(first) = through {
                    others.push(first);
                }
                through = Some(f);
            }
        }
        if let (Some(a), Some(&b)) = (through, others.first()) {
            return Err(cx.unsupported(format!(
                "the result would not be manifold: a wall would have zero thickness \
                 where {} and {} touch",
                m.faces[a].describe(),
                m.faces[b].describe()
            )));
        }
    }
    Ok(())
}

/// How many pieces each input face was split into.
pub(crate) fn piece_counts(faces: usize, pieces: &[SubFace]) -> Vec<usize> {
    let mut out = vec![0; faces];
    for s in pieces {
        out[s.face] += 1;
    }
    out
}
