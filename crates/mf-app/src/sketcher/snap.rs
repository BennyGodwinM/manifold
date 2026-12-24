//! Snapping (CATIA "SmartPick"): from where the pointer is to where the point
//! goes, and what that says about it. Plain geometry in sketch coordinates.

mod segments;

use std::f64::consts::FRAC_PI_2;

use mf_math::DVec2;
use mf_sketch::EntityId;

use super::model::{Curve, Model};

/// A turn this close to a whole quarter turn is one: round-off.
const QUARTER_ROUND_OFF: f64 = 1e-9;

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
}

/// Angle of `v` snapped to a quarter turn, if it is one.
pub fn quarter(angle: f64) -> Option<u8> {
    let turns = angle / FRAC_PI_2;
    let whole = turns.round();
    ((turns - whole).abs() < QUARTER_ROUND_OFF).then(|| whole.rem_euclid(4.0) as u8)
}
