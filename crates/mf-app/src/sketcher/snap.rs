//! Snapping (CATIA "SmartPick"): from where the pointer is to where the point
//! goes, and what that says about it. Plain geometry in sketch coordinates.

use std::f64::consts::FRAC_PI_2;

use mf_math::DVec2;
use mf_sketch::EntityId;

use super::model::{Curve, Model};

/// What the point snapped to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
    Point(EntityId),
    Centre(EntityId),
    Midpoint(EntityId),
    Curve(EntityId),
    Intersection(EntityId, EntityId),
    /// The sketch origin, or its H or V axis.
    Origin,
    AxisH,
    AxisV,
    Grid,
}

/// What the segment being drawn snapped to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Horizontal,
    Vertical,
    Parallel(EntityId),
    Perpendicular(EntityId),
    Tangent(EntityId),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snap {
    pub pos: DVec2,
    pub at: Option<At>,
    pub dir: Option<Dir>,
    /// Points the position is level or plumb with.
    pub aligned: Vec<DVec2>,
}

impl Snap {
    pub fn free(pos: DVec2) -> Self {
        Self {
            pos,
            ..Self::default()
        }
    }
}

/// Which kinds of snap are on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Kinds {
    pub grid: bool,
    /// The origin and the H and V axes.
    pub axes: bool,
    pub point: bool,
    pub midpoint: bool,
    pub centre: bool,
    pub curve: bool,
    pub intersection: bool,
    pub horizontal: bool,
    pub vertical: bool,
    pub alignment: bool,
    pub parallel: bool,
    pub perpendicular: bool,
    pub tangent: bool,
}

pub struct Snapper<'a> {
    pub model: &'a Model,
    pub kinds: Kinds,
    /// Snap distance in millimetres.
    pub reach: f64,
    /// Snap angle in radians.
    pub angle: f64,
    /// Distance between grid points.
    pub grid: f64,
    /// The suspend key is held.
    pub off: bool,
}

/// A candidate line along which the next point may lie.
struct Ray {
    dir: Dir,
    unit: DVec2,
    /// Distance from the start to a point of special interest (tangency).
    special: Option<f64>,
}

impl Snapper<'_> {
    fn nearest<T>(&self, items: impl Iterator<Item = (f64, T)>) -> Option<T> {
        items
            .filter(|(d, _)| *d <= self.reach)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, t)| t)
    }

    /// The existing points, midpoints and intersections near the cursor.
    fn exact(&self, cursor: DVec2) -> Option<(DVec2, At)> {
        let model = self.model;
        let near = |p: DVec2| p.distance(cursor);
        let point = self.nearest(model.points.iter().filter_map(|&(id, p)| {
            let centre = model.centres.contains(&id);
            let on = if centre {
                self.kinds.centre
            } else {
                self.kinds.point
            };
            let at = if centre {
                At::Centre(id)
            } else {
                At::Point(id)
            };
            on.then_some((near(p), (p, at)))
        }));
        if point.is_some() {
            return point;
        }
        if self.kinds.axes && cursor.length() <= self.reach {
            return Some((DVec2::ZERO, At::Origin));
        }
        if self.kinds.midpoint {
            let mid = self.nearest(model.curves.iter().filter_map(|c| {
                let (a, b) = model.line(c.id)?;
                let m = (a + b) / 2.0;
                Some((near(m), (m, At::Midpoint(c.id))))
            }));
            if mid.is_some() {
                return mid;
            }
        }
        if !self.kinds.intersection {
            return None;
        }
        let close: Vec<&Curve> = model
            .curves
            .iter()
            .filter(|c| c.closest(cursor).1.distance(cursor) <= self.reach)
            .collect();
        self.nearest(close.iter().enumerate().flat_map(|(i, a)| {
            close[i + 1..].iter().filter_map(move |b| {
                let p = a.crossing(b, cursor)?;
                Some((near(p), (p, At::Intersection(a.id, b.id))))
            })
        }))
    }

    fn on_curve(&self, cursor: DVec2) -> Option<(&Curve, DVec2)> {
        if !self.kinds.curve {
            return None;
        }
        self.nearest(self.model.curves.iter().map(|c| {
            let (_, p) = c.closest(cursor);
            (p.distance(cursor), (c, p))
        }))
    }

    /// Puts one coordinate on the grid if the pointer is close to it.
    fn to_grid(&self, pos: &mut DVec2, axis: usize) -> bool {
        if !self.kinds.grid || self.grid <= 0.0 {
            return false;
        }
        let on = (pos[axis] / self.grid).round() * self.grid;
        let close = (on - pos[axis]).abs() <= self.reach;
        if close {
            pos[axis] = on;
        }
        close
    }

    /// Lines the coordinates up with other points; `lock` keeps a coordinate.
    fn align(&self, pos: &mut DVec2, lock: [bool; 2], aligned: &mut Vec<DVec2>) {
        if !self.kinds.alignment {
            return;
        }
        for axis in 0..2 {
            if lock[axis] {
                continue;
            }
            let cursor = *pos;
            let other = self
                .model
                .points
                .iter()
                .map(|&(_, p)| p)
                .filter(|p| (p[axis] - cursor[axis]).abs() <= self.reach)
                .min_by(|a, b| {
                    let key = |p: &DVec2| ((p[axis] - cursor[axis]).abs(), p.distance(cursor));
                    let (a, b) = (key(a), key(b));
                    a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
                });
            if let Some(p) = other {
                pos[axis] = p[axis];
                aligned.push(p);
            }
        }
    }

    /// A point with nothing drawn from anywhere.
    pub fn point(&self, cursor: DVec2) -> Snap {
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
        if let Some((curve, pos)) = self.on_curve(cursor) {
            return Snap {
                pos,
                at: Some(At::Curve(curve.id)),
                ..Snap::default()
            };
        }
        let mut snap = Snap::free(cursor);
        // An axis comes before lining up with a point or the grid.
        let mut held = [false; 2];
        if self.kinds.axes {
            for (axis, at) in [(1, At::AxisH), (0, At::AxisV)] {
                if cursor[axis].abs() <= self.reach {
                    snap.pos[axis] = 0.0;
                    held[axis] = true;
                    snap.at = Some(at);
                }
            }
        }
        self.align(&mut snap.pos, held, &mut snap.aligned);
        // Coordinates that did not line up with a point take the grid.
        let mut gridded = 0;
        for axis in 0..2 {
            if !held[axis] && snap.pos[axis] == cursor[axis] && self.to_grid(&mut snap.pos, axis) {
                gridded += 1;
            }
        }
        if gridded == 2 {
            snap.at = Some(At::Grid);
        }
        snap
    }

    /// Directions a segment from `from` may snap to, the most telling first.
    fn rays(&self, from: DVec2, cursor: DVec2) -> Vec<Ray> {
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
                if (d - r).abs() <= self.reach * 1e-6 {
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
            let h = (curve.range.hi - curve.range.lo) * 1e-6;
            let tangent = curve.eval(t + h) - curve.eval(t - h);
            if tangent[axis].abs() > tangent.length() * 1e-3 {
                pos += tangent * ((from[axis] - near[axis]) / tangent[axis]);
                let (_, on) = curve.closest(pos);
                if (on[axis] - from[axis]).abs() <= self.reach * 1e-3 {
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

/// Angle of `v` snapped to a quarter turn, if it is one.
pub fn quarter(angle: f64) -> Option<u8> {
    let turns = angle / FRAC_PI_2;
    let whole = turns.round();
    ((turns - whole).abs() < 1e-9).then(|| whole.rem_euclid(4.0) as u8)
}
