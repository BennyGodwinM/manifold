//! The cross section of a blend: two profile curves (lines and circles) through
//! a corner point, and the rolling circle or chamfer segment between them.

use mf_math::{DVec2, Tol};

/// The trace of one face in the cross-section plane.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Profile {
    /// Straight, with its outward (out of material) unit normal.
    Line { normal: DVec2 },
    /// Circle; `sign` is +1 where the outward normal points away from the
    /// centre.
    Circle {
        centre: DVec2,
        radius: f64,
        sign: f64,
    },
}

/// A profile with the corner it passes through and the unit tangent leading
/// from the corner into its face.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Side {
    pub profile: Profile,
    pub into: DVec2,
}

/// The section curve, from the contact on side 0 to the contact on side 1.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Cut {
    /// Arc about `centre`, turning by `sweep` (signed, under half a turn).
    Arc {
        centre: DVec2,
        radius: f64,
        sweep: f64,
    },
    /// Straight segment with the outward normal of the face it makes.
    Segment { normal: DVec2 },
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Section {
    pub ends: [DVec2; 2],
    pub cut: Cut,
}

impl Profile {
    pub fn normal_at(&self, q: DVec2) -> DVec2 {
        match *self {
            Profile::Line { normal } => normal,
            Profile::Circle { centre, sign, .. } => (q - centre).normalize_or_zero() * sign,
        }
    }

    /// The point at distance `s` (along the profile) from `corner`, towards
    /// `into`, with the tangent leading further away.
    pub fn walk(&self, corner: DVec2, into: DVec2, s: f64) -> (DVec2, DVec2) {
        match *self {
            Profile::Line { .. } => (corner + into * s, into),
            Profile::Circle { centre, radius, .. } => {
                let arm = corner - centre;
                let turn = arm.perp().dot(into).signum();
                let rot = DVec2::from_angle(turn * s / radius);
                (centre + rot.rotate(arm), rot.rotate(into))
            }
        }
    }
}

/// Intersections of two curves, each a line `(point, direction)` or a circle
/// `(centre, radius)`.
#[derive(Clone, Copy)]
enum Locus {
    Line(DVec2, DVec2),
    Circle(DVec2, f64),
}

fn meet(a: Locus, b: Locus, tol: f64) -> Vec<DVec2> {
    match (a, b) {
        (Locus::Line(p, d), Locus::Line(q, e)) => {
            let cross = d.perp_dot(e);
            if cross.abs() <= 1e-9 {
                return Vec::new();
            }
            vec![p + d * ((q - p).perp_dot(e) / cross)]
        }
        (Locus::Line(p, d), Locus::Circle(c, r)) | (Locus::Circle(c, r), Locus::Line(p, d)) => {
            let foot = p + d * (c - p).dot(d);
            let h = foot.distance(c);
            if h > r + tol {
                return Vec::new();
            }
            let half = ((r - h) * (r + h)).max(0.0).sqrt();
            vec![foot + d * half, foot - d * half]
        }
        (Locus::Circle(c, r), Locus::Circle(d, s)) => {
            let gap = d - c;
            let l = gap.length();
            if l <= tol || l > r + s + tol || l < (r - s).abs() - tol {
                return Vec::new();
            }
            let x = (l * l + r * r - s * s) / (2.0 * l);
            let h = (r * r - x * x).max(0.0).sqrt();
            let axis = gap / l;
            vec![
                c + axis * x + axis.perp() * h,
                c + axis * x - axis.perp() * h,
            ]
        }
    }
}

/// The circle of radius `r` touching both sides, on the material side for a
/// convex corner and on the air side for a concave one.
pub(crate) fn fillet(
    corner: DVec2,
    sides: &[Side; 2],
    convex: bool,
    r: f64,
    tol: &Tol,
) -> Result<Section, String> {
    let s = if convex { -1.0 } else { 1.0 };
    let mut offsets = [Locus::Line(corner, DVec2::X); 2];
    for (offset, side) in offsets.iter_mut().zip(sides) {
        *offset = match side.profile {
            Profile::Line { normal } => Locus::Line(corner + normal * (s * r), normal.perp()),
            Profile::Circle {
                centre,
                radius,
                sign,
            } => {
                let shifted = radius + sign * s * r;
                if shifted <= tol.linear {
                    return Err(format!(
                        "radius {r} is too large for the curvature radius {radius} of an adjacent face"
                    ));
                }
                Locus::Circle(centre, shifted)
            }
        };
    }
    let mut found = meet(offsets[0], offsets[1], tol.linear);
    found.sort_by(|a, b| a.distance(corner).total_cmp(&b.distance(corner)));
    let Some(&centre) = found.first() else {
        return Err(format!(
            "radius {r} is too large: no rolling ball touches both faces"
        ));
    };
    let mut ends = [DVec2::ZERO; 2];
    for (end, side) in ends.iter_mut().zip(sides) {
        *end = match side.profile {
            Profile::Line { normal } => centre - normal * (s * r),
            Profile::Circle {
                centre: c, radius, ..
            } => c + (centre - c).normalize_or_zero() * radius,
        };
        if (*end - corner).dot(side.into) <= tol.linear {
            return Err(format!(
                "radius {r} is too large: the rolling ball does not touch both faces beside the edge"
            ));
        }
    }
    let (a, b) = (ends[0] - centre, ends[1] - centre);
    let sweep = a.perp_dot(b).atan2(a.dot(b));
    Ok(Section {
        ends,
        cut: Cut::Arc {
            centre,
            radius: r,
            sweep,
        },
    })
}

fn segment(corner: DVec2, ends: [DVec2; 2], convex: bool) -> Section {
    let mut normal = (ends[1] - ends[0]).perp().normalize_or_zero();
    if ((corner - ends[0]).dot(normal) > 0.0) != convex {
        normal = -normal;
    }
    Section {
        ends,
        cut: Cut::Segment { normal },
    }
}

/// Setbacks `d[i]` measured along each profile.
pub(crate) fn chamfer(corner: DVec2, sides: &[Side; 2], convex: bool, d: [f64; 2]) -> Section {
    let ends = [0, 1].map(|i| sides[i].profile.walk(corner, sides[i].into, d[i]).0);
    segment(corner, ends, convex)
}

/// Setback `d` on side `first`, the chamfer face making `angle` with it.
pub(crate) fn chamfer_angle(
    corner: DVec2,
    sides: &[Side; 2],
    convex: bool,
    first: usize,
    d: f64,
    angle: f64,
    tol: &Tol,
) -> Result<Section, String> {
    let other = 1 - first;
    let (start, away) = sides[first].profile.walk(corner, sides[first].into, d);
    let towards = away.perp() * sides[first].into.perp().dot(sides[other].into).signum();
    let dir = -away * angle.cos() + towards * angle.sin();
    let locus = match sides[other].profile {
        Profile::Line { normal } => Locus::Line(corner, normal.perp()),
        Profile::Circle { centre, radius, .. } => Locus::Circle(centre, radius),
    };
    let hit = meet(Locus::Line(start, dir), locus, tol.linear)
        .into_iter()
        .filter(|&p| {
            (p - start).dot(dir) > tol.linear && (p - corner).dot(sides[other].into) > tol.linear
        })
        .min_by(|a, b| a.distance(start).total_cmp(&b.distance(start)));
    let Some(hit) = hit else {
        return Err("the chamfer at this angle never meets the second face".to_owned());
    };
    let mut ends = [start; 2];
    ends[other] = hit;
    Ok(segment(corner, ends, convex))
}
