//! Turns a sketch into parameters and scalar equations. Choices that depend on
//! the current shape (which side, which kind of tangency) are made here, once
//! per solve, so that the equations stay smooth while solving.

use std::collections::BTreeMap;

use mf_math::{DVec2, Tol};

use super::forms::{Axis, Circ, Ctx, Form, LineRef, PRef, Radius};
use super::system::{Equation, System};
use super::tangent::Contacts;
use crate::constraint::{Constraint, ConstraintId, ConstraintKind};
use crate::entity::{EntityId, Geometry};
use crate::error::SketchError;
use crate::sketch::Sketch;

/// Parameter vector of a sketch.
pub(crate) struct Params {
    pub x: Vec<f64>,
    /// Parameters of reference geometry.
    pub locked: Vec<bool>,
    /// Squared lever arm: turns a change of the parameter into millimetres.
    pub metric: Vec<f64>,
    /// First parameter of each entity that owns some.
    pub offset: BTreeMap<EntityId, usize>,
}

impl Params {
    pub fn new(s: &Sketch) -> Self {
        let mut p = Params {
            x: Vec::new(),
            locked: Vec::new(),
            metric: Vec::new(),
            offset: BTreeMap::new(),
        };
        for (id, e) in s.entities() {
            let own: Vec<f64> = match e.geometry {
                Geometry::Point { at } => vec![at.x, at.y],
                Geometry::Circle { radius, .. } => vec![radius],
                Geometry::Ellipse {
                    radius_x,
                    radius_y,
                    angle,
                    ..
                }
                | Geometry::EllipseArc {
                    radius_x,
                    radius_y,
                    angle,
                    ..
                } => vec![radius_x, radius_y, angle],
                _ => continue,
            };
            p.offset.insert(id, p.x.len());
            p.locked.extend(std::iter::repeat_n(e.reference, own.len()));
            p.metric.extend(std::iter::repeat_n(1.0, own.len()));
            p.x.extend(own);
            if let Geometry::Ellipse {
                radius_x, radius_y, ..
            }
            | Geometry::EllipseArc {
                radius_x, radius_y, ..
            } = e.geometry
                && let Some(angle) = p.metric.last_mut()
            {
                *angle = radius_x.max(radius_y).powi(2).max(1.0);
            }
        }
        p
    }

    pub fn at(&self, id: EntityId) -> Result<usize, SketchError> {
        self.offset
            .get(&id)
            .copied()
            .ok_or(SketchError::UnknownEntity(id))
    }

    pub fn pref(&self, id: EntityId) -> Result<PRef, SketchError> {
        self.at(id).map(PRef)
    }

    pub fn position(&self, p: PRef) -> DVec2 {
        DVec2::new(self.x[p.0], self.x[p.0 + 1])
    }

    pub fn line(&self, s: &Sketch, id: EntityId) -> Result<LineRef, SketchError> {
        let (a, b) = s.line_ends(id)?;
        Ok(LineRef {
            a: self.pref(a)?,
            b: self.pref(b)?,
        })
    }

    pub fn length(&self, l: LineRef) -> f64 {
        self.position(l.a).distance(self.position(l.b))
    }

    /// Centre of a circle, arc or ellipse.
    pub fn center(&self, s: &Sketch, id: EntityId) -> Result<PRef, SketchError> {
        match s.entity(id)?.geometry {
            Geometry::Circle { center, .. }
            | Geometry::Arc { center, .. }
            | Geometry::Ellipse { center, .. }
            | Geometry::EllipseArc { center, .. } => self.pref(center),
            _ => Err(SketchError::WrongKind {
                id,
                expected: "sketch.kind.centred_curve",
            }),
        }
    }

    pub fn circle(&self, s: &Sketch, id: EntityId) -> Result<Circ, SketchError> {
        match s.entity(id)?.geometry {
            Geometry::Circle { center, .. } => Ok(Circ {
                center: self.pref(center)?,
                radius: Radius::Scalar(self.at(id)?),
            }),
            Geometry::Arc { center, start, .. } => Ok(Circ {
                center: self.pref(center)?,
                radius: Radius::Through(self.pref(start)?),
            }),
            _ => Err(SketchError::WrongKind {
                id,
                expected: "sketch.kind.circle_or_arc",
            }),
        }
    }

    /// Current value of a form.
    pub fn value(&self, f: Form) -> f64 {
        f.eval(&mut Ctx::new(&self.x)).v
    }
}

pub(super) fn side(v: f64) -> f64 {
    if v < 0.0 { -1.0 } else { 1.0 }
}

pub(super) struct Builder<'a> {
    pub(super) s: &'a Sketch,
    pub(super) tol: &'a Tol,
    pub(super) p: Params,
    eqs: Vec<Equation>,
    cid: Option<ConstraintId>,
}

impl Builder<'_> {
    pub(super) fn push(&mut self, form: Form, weight: f64, angular: bool) {
        let mut ctx = Ctx::new(&self.p.x);
        form.eval(&mut ctx);
        let vars = ctx.vars[..ctx.used].to_vec();
        let size = vars
            .iter()
            .fold(weight.abs(), |m, &i| m.max(self.p.x[i].abs()));
        let base = if angular {
            self.tol.angular * weight
        } else {
            self.tol.linear
        };
        self.eqs.push(Equation {
            form,
            constraint: self.cid,
            weight,
            // Never below what rounding lets the residual reach.
            threshold: base.max(64.0 * f64::EPSILON * size),
            vars,
        });
    }

    pub(super) fn length_eq(&mut self, form: Form) {
        self.push(form, 1.0, false);
    }

    /// An angular equation weighted by the size of the lines, so that all
    /// residuals are comparable lengths.
    fn angle_eq(&mut self, form: Form, a: LineRef, b: LineRef) {
        let w = 0.5 * (self.p.length(a) + self.p.length(b));
        let w = if w > self.tol.linear && w.is_finite() {
            w
        } else {
            1.0
        };
        self.push(form, w, true);
    }

    fn both(&mut self, a: PRef, b: PRef) {
        self.length_eq(Form::Delta(a, b, Axis::X));
        self.length_eq(Form::Delta(a, b, Axis::Y));
    }

    fn constraint(&mut self, c: &Constraint, contacts: &Contacts) -> Result<(), SketchError> {
        use ConstraintKind as K;
        let s = self.s;
        match c.kind {
            K::Coincident { a, b } => {
                let (point, other) = if matches!(s.entity(a)?.geometry, Geometry::Point { .. }) {
                    (a, b)
                } else {
                    (b, a)
                };
                let p = self.p.pref(point)?;
                match s.entity(other)?.geometry {
                    Geometry::Point { .. } => self.both(p, self.p.pref(other)?),
                    Geometry::Line { .. } => {
                        let l = self.p.line(s, other)?;
                        self.length_eq(Form::LineDistance(p, l, 1.0, 0.0));
                    }
                    Geometry::Ellipse {
                        center,
                        radius_x,
                        radius_y,
                        ..
                    }
                    | Geometry::EllipseArc {
                        center,
                        radius_x,
                        radius_y,
                        ..
                    } => {
                        let form = Form::OnEllipse(p, self.p.pref(center)?, self.p.at(other)?);
                        self.push(form, radius_x.min(radius_y), false);
                    }
                    _ => {
                        let circ = self.p.circle(s, other)?;
                        self.length_eq(Form::OnCircle(p, circ));
                    }
                }
            }
            K::Horizontal { line } => {
                let l = self.p.line(s, line)?;
                self.length_eq(Form::Delta(l.a, l.b, Axis::Y));
            }
            K::Vertical { line } => {
                let l = self.p.line(s, line)?;
                self.length_eq(Form::Delta(l.a, l.b, Axis::X));
            }
            K::Parallel { a, b } => {
                let (a, b) = (self.p.line(s, a)?, self.p.line(s, b)?);
                self.angle_eq(Form::Sine(a, b), a, b);
            }
            K::Perpendicular { a, b } => {
                let (a, b) = (self.p.line(s, a)?, self.p.line(s, b)?);
                self.angle_eq(Form::Cosine(a, b), a, b);
            }
            K::Angle { a, b, value } => {
                let (a, b) = (self.p.line(s, a)?, self.p.line(s, b)?);
                self.angle_eq(Form::Angle(a, b, value), a, b);
            }
            K::Collinear { a, b } => {
                let (a, b) = (self.p.line(s, a)?, self.p.line(s, b)?);
                self.length_eq(Form::LineDistance(b.a, a, 1.0, 0.0));
                self.length_eq(Form::LineDistance(b.b, a, 1.0, 0.0));
            }
            K::Tangent { a, b } => self.tangent(a, b, contacts)?,
            K::Concentric { a, b } => {
                let (a, b) = (self.p.center(s, a)?, self.p.center(s, b)?);
                self.both(a, b);
            }
            K::EqualLength { a, b } => {
                let (a, b) = (self.p.line(s, a)?, self.p.line(s, b)?);
                self.length_eq(Form::EqualLength(a, b));
            }
            K::EqualRadius { a, b } => {
                let (a, b) = (self.p.circle(s, a)?, self.p.circle(s, b)?);
                self.length_eq(Form::EqualRadius(a, b));
            }
            K::Symmetric { a, b, line } => {
                let (a, b) = (self.p.pref(a)?, self.p.pref(b)?);
                let l = self.p.line(s, line)?;
                self.length_eq(Form::MirrorOn(a, b, l));
                self.length_eq(Form::MirrorSquare(a, b, l));
            }
            K::Midpoint { point, line } => {
                let p = self.p.pref(point)?;
                let l = self.p.line(s, line)?;
                self.length_eq(Form::Middle(p, l, Axis::X));
                self.length_eq(Form::Middle(p, l, Axis::Y));
            }
            K::Fix { entity, ref values } => self.fix(entity, values)?,
            K::Distance { a, b, value } => {
                let (a, b) = (self.p.pref(a)?, self.p.pref(b)?);
                if value <= self.tol.linear {
                    // The distance has no gradient at zero: state coincidence.
                    self.both(a, b);
                } else {
                    self.length_eq(Form::Distance(a, b, value));
                }
            }
            K::HorizontalDistance { a, b, value } => self.axis(a, b, Axis::X, value)?,
            K::VerticalDistance { a, b, value } => self.axis(a, b, Axis::Y, value)?,
            K::PointLineDistance { point, line, value } => {
                let p = self.p.pref(point)?;
                let l = self.p.line(s, line)?;
                let sign = side(self.p.value(Form::LineDistance(p, l, 1.0, 0.0)));
                self.length_eq(Form::LineDistance(p, l, sign, value));
            }
            K::Length { line, value } => {
                let l = self.p.line(s, line)?;
                self.length_eq(Form::Length(l, value));
            }
            K::Radius { curve, value } => {
                let circ = self.p.circle(s, curve)?;
                self.length_eq(Form::RadiusValue(circ, 1.0, value));
            }
            K::Diameter { curve, value } => {
                let circ = self.p.circle(s, curve)?;
                self.length_eq(Form::RadiusValue(circ, 2.0, value));
            }
            K::SemiAxis { curve, y, value } => {
                let at = self.p.at(curve)? + usize::from(y);
                self.length_eq(Form::Value(at, value));
            }
        }
        Ok(())
    }

    fn axis(
        &mut self,
        a: EntityId,
        b: EntityId,
        axis: Axis,
        value: f64,
    ) -> Result<(), SketchError> {
        let (a, b) = (self.p.pref(a)?, self.p.pref(b)?);
        let sign = side(self.p.value(Form::Delta(a, b, axis)));
        self.length_eq(Form::AxisDistance(a, b, axis, sign, value));
        Ok(())
    }
}

/// Builds the system of all driving constraints: arc closures first, then the
/// constraints by id, which is the order dependency is judged in.
pub(crate) fn build(s: &Sketch, tol: &Tol) -> Result<System, SketchError> {
    let mut b = Builder {
        s,
        tol,
        p: Params::new(s),
        eqs: Vec::new(),
        cid: None,
    };
    for (_, e) in s.entities() {
        if let Geometry::Arc {
            center, start, end, ..
        } = e.geometry
        {
            let form = Form::ArcClosure(b.p.pref(center)?, b.p.pref(start)?, b.p.pref(end)?);
            b.length_eq(form);
        }
    }
    for (id, e) in s.entities() {
        if let Geometry::EllipseArc {
            center,
            radius_x,
            radius_y,
            start,
            end,
            ..
        } = e.geometry
        {
            let (c, at) = (b.p.pref(center)?, b.p.at(id)?);
            for p in [start, end] {
                let form = Form::OnEllipse(b.p.pref(p)?, c, at);
                b.push(form, radius_x.min(radius_y), false);
            }
        }
    }
    let contacts = Contacts::new(s);
    for (id, c) in s.constraints() {
        if c.driving {
            b.cid = Some(id);
            b.constraint(c, &contacts)?;
        }
    }
    Ok(System::new(b.p, b.eqs, tol.linear))
}
