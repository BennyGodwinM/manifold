//! The geometry and constraints of each finished shape.

use mf_math::DVec2;
use mf_sketch::{ConstraintKind, EntityId};

use super::{Active, Chain, Options, Tool, circumcentre, leaving, tangent_arc};
use crate::sketcher::build::Builder;
use crate::sketcher::model::Model;
use crate::sketcher::snap::{At, Snap, quarter};
use crate::sketcher::typed::{Field, Locks};

impl Active {
    /// Builds the finished shape from the anchors and the last point. Returns
    /// where a profile continues.
    pub(super) fn shape(
        &self,
        b: &mut Builder,
        last: &Snap,
        locks: &Locks,
        o: &Options,
    ) -> Option<Chain> {
        let dims = o.dimensions;
        match self.tool {
            Tool::Point => {
                let typed = [Field::Horizontal, Field::Vertical].map(|f| locks.get(f).is_some());
                let id = b.bare(last.pos)?;
                if dims {
                    place(b, id, last.pos, typed, o);
                }
                if b.detect
                    && let Some(At::Point(other) | At::Centre(other)) = last.at
                {
                    b.constrain(ConstraintKind::Coincident { a: id, b: other });
                } else {
                    b.at(id, last);
                }
                if b.construction {
                    b.set_construction(id, true);
                }
            }
            Tool::Line | Tool::Profile => return self.segment(b, last, locks, o),
            Tool::Rectangle => {
                let first = self.anchors.first()?;
                rectangle(b, first, last.pos, Some(last), locks, dims);
            }
            Tool::CentredRectangle => {
                let centre = self.anchors.first()?;
                let half = last.pos - centre.pos;
                let low = Snap::free(centre.pos - half);
                let corners = rectangle(b, &low, last.pos, Some(last), locks, dims)?;
                // A construction diagonal keeps the centre in the middle.
                let id = b.point(centre)?;
                let diagonal = b.line(corners[0], corners[2])?;
                b.set_construction(diagonal, true);
                b.constrain(ConstraintKind::Midpoint {
                    point: id,
                    line: diagonal,
                });
            }
            Tool::Circle => {
                let centre = self.anchors.first()?;
                let radius = centre.pos.distance(last.pos);
                let id = b.point(centre)?;
                let circle = b.circle(id, radius)?;
                if let Some(At::Point(p)) = last.at
                    && b.detect
                {
                    b.constrain(ConstraintKind::Coincident { a: p, b: circle });
                }
                b.touching(circle, last);
                if let Some(value) = locks.get(Field::Radius).filter(|_| dims) {
                    b.constrain(ConstraintKind::Radius {
                        curve: circle,
                        value: value.abs(),
                    });
                }
            }
            Tool::Circle3 => {
                let (p, q) = (self.anchors.first()?, self.anchors.get(1)?);
                let centre = circumcentre(p.pos, q.pos, last.pos)?;
                let id = b.bare(centre)?;
                let circle = b.circle(id, centre.distance(p.pos))?;
                for snap in [p, q, last] {
                    if let Some(At::Point(point)) = snap.at
                        && b.detect
                    {
                        b.constrain(ConstraintKind::Coincident {
                            a: point,
                            b: circle,
                        });
                    }
                }
            }
            Tool::Arc => {
                let (centre, start) = (self.anchors.first()?, self.anchors.get(1)?);
                let ccw = self.sweep >= 0.0;
                let c = b.point(centre)?;
                let a = b.point(start)?;
                let z = b.point(last)?;
                let arc = b.arc(c, a, z, ccw)?;
                b.touching(arc, start);
                if dims && locks.get(Field::Radius).is_some() {
                    b.constrain(ConstraintKind::Radius {
                        curve: arc,
                        value: centre.pos.distance(start.pos),
                    });
                }
            }
            Tool::Arc3 => {
                let (start, mid) = (self.anchors.first()?, self.anchors.get(1)?);
                let centre = circumcentre(start.pos, mid.pos, last.pos)?;
                let ccw = (mid.pos - start.pos).perp_dot(last.pos - start.pos) > 0.0;
                let c = b.bare(centre)?;
                let a = b.point(start)?;
                let z = b.point(last)?;
                let arc = b.arc(c, a, z, ccw)?;
                if let Some(At::Point(point)) = mid.at
                    && b.detect
                {
                    b.constrain(ConstraintKind::Coincident { a: point, b: arc });
                }
            }
            Tool::Ellipse => {
                let (centre, major) = (self.anchors.first()?, self.anchors.get(1)?);
                let axis = major.pos - centre.pos;
                let rx = axis.length();
                let unit = axis.try_normalize()?;
                let ry = locks
                    .get(Field::Radius)
                    .map_or_else(|| unit.perp_dot(last.pos - centre.pos).abs(), f64::abs);
                let c = b.point(centre)?;
                let curve = b.ellipse(c, rx, ry, axis.to_angle())?;
                if dims {
                    let typed_y = locks.get(Field::Radius).is_some();
                    for (typed, y, value) in [(self.typed_axis, false, rx), (typed_y, true, ry)] {
                        if typed {
                            b.constrain(ConstraintKind::SemiAxis { curve, y, value });
                        }
                    }
                }
            }
            Tool::Spline => {}
        }
        None
    }

    /// One segment of a line or profile.
    pub(super) fn segment(
        &self,
        b: &mut Builder,
        last: &Snap,
        locks: &Locks,
        o: &Options,
    ) -> Option<Chain> {
        let (start, first, from, previous) = match (self.chain, self.anchors.first()) {
            (Some(c), _) => (c.point, c.first, c.at, Some(c)),
            (None, Some(anchor)) => {
                let id = b.point(anchor)?;
                (id, id, anchor.pos, None)
            }
            _ => return None,
        };
        if self.arcing() {
            let chain = previous?;
            let model = Model::new(b.sketch.clone(), Default::default(), &o.tol);
            let (centre, ccw) = tangent_arc(from, leaving(&model, &chain)?, last.pos)?;
            let c = b.bare(centre)?;
            let end = b.point(last)?;
            let arc = b.arc(c, start, end, ccw)?;
            if b.detect {
                b.constrain(ConstraintKind::Tangent {
                    a: chain.curve,
                    b: arc,
                });
            }
            return Some(Chain {
                point: end,
                at: last.pos,
                curve: arc,
                first,
            });
        }
        let end = b.point(last)?;
        let line = b.line(start, end)?;
        b.direction(line, last);
        if o.dimensions {
            if previous.is_none() {
                place(b, start, from, self.typed_first, o);
            }
            dimension_line(b, line, start, end, from, last.pos, locks);
        }
        (self.tool == Tool::Profile).then_some(Chain {
            point: end,
            at: last.pos,
            curve: line,
            first,
        })
    }
}

/// Dimensions from the origin for the coordinates of a point that were typed.
fn place(b: &mut Builder, point: EntityId, at: DVec2, typed: [bool; 2], o: &Options) {
    let apart = [at.x.abs(), at.y.abs()].map(|d| d > o.tol.linear);
    let wanted = [typed[0] && apart[0], typed[1] && apart[1]];
    if !wanted.contains(&true) {
        return;
    }
    let Some(origin) = b.origin(&o.tol) else {
        return;
    };
    if wanted[0] {
        b.constrain(ConstraintKind::HorizontalDistance {
            a: origin,
            b: point,
            value: at.x.abs(),
        });
    }
    if wanted[1] {
        b.constrain(ConstraintKind::VerticalDistance {
            a: origin,
            b: point,
            value: at.y.abs(),
        });
    }
}

/// Four points and lines from the corner `first` to `to`, anticlockwise from
/// the lower left when drawn that way. Returns the corner points.
fn rectangle(
    b: &mut Builder,
    first: &Snap,
    to: DVec2,
    last: Option<&Snap>,
    locks: &Locks,
    dimensions: bool,
) -> Option<[EntityId; 4]> {
    let from = first.pos;
    if from.x == to.x || from.y == to.y {
        return None;
    }
    let p0 = b.point(first)?;
    let p1 = b.bare(DVec2::new(to.x, from.y))?;
    let p2 = match last {
        Some(snap) => b.point(&Snap {
            pos: to,
            ..snap.clone()
        })?,
        None => b.bare(to)?,
    };
    let p3 = b.bare(DVec2::new(from.x, to.y))?;
    let bottom = b.line(p0, p1)?;
    let right = b.line(p1, p2)?;
    let top = b.line(p2, p3)?;
    let left = b.line(p3, p0)?;
    if b.detect {
        b.constrain(ConstraintKind::Horizontal { line: bottom });
        b.constrain(ConstraintKind::Vertical { line: right });
        b.constrain(ConstraintKind::Horizontal { line: top });
        b.constrain(ConstraintKind::Vertical { line: left });
    }
    if dimensions {
        if locks.get(Field::Width).is_some() {
            b.constrain(ConstraintKind::HorizontalDistance {
                a: p0,
                b: p1,
                value: (to.x - from.x).abs(),
            });
        }
        if locks.get(Field::Height).is_some() {
            b.constrain(ConstraintKind::VerticalDistance {
                a: p1,
                b: p2,
                value: (to.y - from.y).abs(),
            });
        }
    }
    Some([p0, p1, p2, p3])
}

/// The dimensions that the typed values of a line call for.
fn dimension_line(
    b: &mut Builder,
    line: EntityId,
    start: EntityId,
    end: EntityId,
    from: DVec2,
    to: DVec2,
    locks: &Locks,
) {
    let length = from.distance(to);
    if locks.get(Field::Length).is_some() {
        b.constrain(ConstraintKind::Length {
            line,
            value: length,
        });
    }
    if let Some(angle) = locks.get(Field::Angle) {
        match quarter(angle) {
            Some(0 | 2) => b.constrain(ConstraintKind::Horizontal { line }),
            Some(_) => b.constrain(ConstraintKind::Vertical { line }),
            None => {
                // Measured from a horizontal construction line.
                if let Some(tip) = b.bare(from + DVec2::X * length)
                    && let Some(axis) = b.line(start, tip)
                {
                    b.set_construction(axis, true);
                    b.constrain(ConstraintKind::Horizontal { line: axis });
                    b.constrain(ConstraintKind::Length {
                        line: axis,
                        value: length,
                    });
                    let value = (to - from).to_angle();
                    b.constrain(ConstraintKind::Angle {
                        a: axis,
                        b: line,
                        value,
                    });
                }
            }
        }
    }
    if locks.get(Field::Horizontal).is_some() {
        b.constrain(ConstraintKind::HorizontalDistance {
            a: start,
            b: end,
            value: (to.x - from.x).abs(),
        });
    }
    if locks.get(Field::Vertical).is_some() {
        b.constrain(ConstraintKind::VerticalDistance {
            a: start,
            b: end,
            value: (to.y - from.y).abs(),
        });
    }
}
