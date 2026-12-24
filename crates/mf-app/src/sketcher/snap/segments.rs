//! Snapping the far end of a segment and a radius.

use super::*;

/// How near, as a share of the snap reach, a distance counts as the radius.
const ON_RADIUS: f64 = 1e-6;
/// Parameter step of a numerical tangent, as a share of the curve's range.
const TANGENT_STEP: f64 = 1e-6;
/// Parts in a thousand below which a tangent or an offset counts as zero when
/// a guide line is tried: finer than a pointer can aim.
const AIMED: f64 = 1e-3;

impl Snapper<'_> {
    /// Directions a segment from `from` may snap to, the most telling first.
    pub(super) fn rays(&self, from: DVec2, cursor: DVec2) -> Vec<Ray> {
        let mut out = Vec::new();
        let plain = |dir, unit| Ray {
            dir,
            unit,
            special: None,
        };
        let towards = cursor - from;
        if self.kinds.tangent {
            for c in &self.model.curves {
                let Some((centre, r)) = self.model.round(c.id) else {
                    continue;
                };
                let to = centre - from;
                let d = to.length();
                if (d - r).abs() <= self.reach * ON_RADIUS {
                    // Starting on the curve: along its tangent.
                    let unit = to.perp() / d;
                    let unit = if unit.dot(towards) < 0.0 { -unit } else { unit };
                    out.push(plain(Dir::Tangent(c.id), unit));
                } else if d > r {
                    let base = to.y.atan2(to.x);
                    let open = (r / d).asin();
                    for angle in [base - open, base + open] {
                        out.push(Ray {
                            dir: Dir::Tangent(c.id),
                            unit: DVec2::from_angle(angle),
                            special: Some((d * d - r * r).sqrt()),
                        });
                    }
                }
            }
        }
        if self.kinds.horizontal {
            out.push(plain(Dir::Horizontal, DVec2::X));
        }
        if self.kinds.vertical {
            out.push(plain(Dir::Vertical, DVec2::Y));
        }
        // The line nearest the pointer is the one meant.
        let mut lines: Vec<(f64, EntityId, DVec2)> = self
            .model
            .curves
            .iter()
            .filter_map(|c| {
                let (a, b) = self.model.line(c.id)?;
                let unit = (b - a).try_normalize()?;
                Some((c.closest(cursor).1.distance(cursor), c.id, unit))
            })
            .collect();
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        if self.kinds.perpendicular {
            out.extend(
                lines
                    .iter()
                    .map(|&(_, id, u)| plain(Dir::Perpendicular(id), u.perp())),
            );
        }
        if self.kinds.parallel {
            out.extend(lines.iter().map(|&(_, id, u)| plain(Dir::Parallel(id), u)));
        }
        out
    }

    /// The end of a segment drawn from `from`.
    pub fn line(&self, cursor: DVec2, from: DVec2) -> Snap {
        if self.off {
            return Snap::free(cursor);
        }
        if let Some((pos, at)) = self.exact(cursor) {
            return Snap {
                pos,
                at: Some(at),
                ..Snap::default()
            };
        }
        let towards = cursor - from;
        let within = |unit: DVec2| {
            let along = towards.dot(unit);
            let across = towards.perp_dot(unit).abs();
            across <= self.reach && across.atan2(along.abs()) <= self.angle
        };
        let rank = |d: &Dir| match d {
            Dir::Tangent(_) => 0,
            Dir::Horizontal | Dir::Vertical => 1,
            Dir::Perpendicular(_) => 2,
            Dir::Parallel(_) => 3,
        };
        // Stable, so the nearest line of a kind stays first.
        let mut rays = self.rays(from, cursor);
        rays.retain(|r| within(r.unit));
        rays.sort_by_key(|r| rank(&r.dir));
        let Some(ray) = rays.first() else {
            return self.point(cursor);
        };
        let mut length = towards.dot(ray.unit);
        if let Some(special) = ray.special
            && (length - special).abs() <= self.reach
        {
            length = special;
        }
        let mut snap = Snap {
            pos: from + ray.unit * length,
            dir: Some(ray.dir),
            ..Snap::default()
        };
        // Where the direction meets a curve under the pointer.
        if matches!(ray.dir, Dir::Horizontal | Dir::Vertical)
            && let Some((curve, near)) = self.on_curve(cursor)
        {
            let axis = usize::from(ray.dir == Dir::Horizontal);
            let mut pos = near;
            // The curve's tangent, to slide on to the ray.
            let (t, _) = curve.closest(near);
            let h = (curve.range.hi - curve.range.lo) * TANGENT_STEP;
            let tangent = curve.eval(t + h) - curve.eval(t - h);
            if tangent[axis].abs() > tangent.length() * AIMED {
                pos += tangent * ((from[axis] - near[axis]) / tangent[axis]);
                let (_, on) = curve.closest(pos);
                if (on[axis] - from[axis]).abs() <= self.reach * AIMED {
                    let mut pos = on;
                    pos[axis] = from[axis];
                    snap.pos = pos;
                    snap.at = Some(At::Curve(curve.id));
                    return snap;
                }
            }
        }
        let free = match ray.dir {
            Dir::Horizontal => 0,
            Dir::Vertical => 1,
            _ => return snap,
        };
        let lock = [free != 0, free != 1];
        self.align(&mut snap.pos, lock, &mut snap.aligned);
        // Otherwise the free coordinate takes the grid.
        if snap.aligned.is_empty() {
            self.to_grid(&mut snap.pos, free);
        }
        snap
    }

    /// A point on a circle about `centre`: a tangent radius snaps.
    pub fn radius(&self, cursor: DVec2, centre: DVec2) -> Snap {
        if self.off {
            return Snap::free(cursor);
        }
        if let Some((pos, at)) = self.exact(cursor) {
            return Snap {
                pos,
                at: Some(at),
                ..Snap::default()
            };
        }
        let radius = cursor.distance(centre);
        let out = (cursor - centre).try_normalize().unwrap_or(DVec2::X);
        if self.kinds.tangent {
            let touching = self.model.curves.iter().flat_map(|c| {
                let line = self.model.line(c.id).and_then(|(a, b)| {
                    let unit = (b - a).try_normalize()?;
                    Some([(centre - a).perp_dot(unit).abs(), f64::NAN])
                });
                let round = self.model.round(c.id).map(|(other, r)| {
                    let d = other.distance(centre);
                    [d + r, (d - r).abs()]
                });
                line.or(round)
                    .into_iter()
                    .flatten()
                    .map(move |t| ((t - radius).abs(), (t, c.id)))
            });
            if let Some((r, id)) = self.nearest(touching.filter(|(_, (t, _))| *t > 0.0)) {
                return Snap {
                    pos: centre + out * r,
                    dir: Some(Dir::Tangent(id)),
                    ..Snap::default()
                };
            }
        }
        self.point(cursor)
    }
}
