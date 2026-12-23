//! The scalar equations constraints are made of.

use mf_math::angle::normalize_signed;

use super::dual::{Dual, SLOTS, V2};

/// Index of a point's x parameter; y follows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PRef(pub usize);

#[derive(Debug, Clone, Copy)]
pub(crate) struct LineRef {
    pub a: PRef,
    pub b: PRef,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Radius {
    /// A radius parameter.
    Scalar(usize),
    /// Distance from the centre to this point (arcs).
    Through(PRef),
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Circ {
    pub center: PRef,
    pub radius: Radius,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Axis {
    X,
    Y,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Form {
    /// Coordinate difference of two points (coincidence, horizontal, vertical).
    Delta(PRef, PRef, Axis),
    /// Signed distance from a point to a line, times `sign`, less `value`.
    LineDistance(PRef, LineRef, f64, f64),
    OnCircle(PRef, Circ),
    /// Point, centre, index of radius_x (radius_y and angle follow). The
    /// residual is relative; the equation weight turns it into a length.
    OnEllipse(PRef, PRef, usize),
    /// Sine of the angle between two lines.
    Sine(LineRef, LineRef),
    Cosine(LineRef, LineRef),
    Angle(LineRef, LineRef, f64),
    /// Signed centre distance times `sign`, less radius.
    TangentLine(LineRef, Circ, f64),
    /// Radius to the point is square to the line.
    TangentAt(LineRef, PRef, PRef),
    /// Centre distance less `k1*r1 + k2*r2`.
    TangentCircles(Circ, Circ, f64, f64),
    /// Both centres and the point in one line.
    CentresAt(PRef, PRef, PRef),
    EqualLength(LineRef, LineRef),
    EqualRadius(Circ, Circ),
    /// Midpoint of two points on the line.
    MirrorOn(PRef, PRef, LineRef),
    /// Segment between two points square to the line.
    MirrorSquare(PRef, PRef, LineRef),
    /// Point coordinate against the middle of a line.
    Middle(PRef, LineRef, Axis),
    /// Parameter less its target.
    Value(usize, f64),
    /// Point stays on the ray from the centre in a given unit direction.
    Bearing(PRef, PRef, f64, f64),
    Distance(PRef, PRef, f64),
    /// `sign * (b - a)` along an axis, less value.
    AxisDistance(PRef, PRef, Axis, f64, f64),
    Length(LineRef, f64),
    /// `factor * radius - value`.
    RadiusValue(Circ, f64, f64),
    /// End of an arc on the circle through its start.
    ArcClosure(PRef, PRef, PRef),
}

/// Reads parameters as duals, giving each distinct one a gradient slot.
pub(crate) struct Ctx<'a> {
    x: &'a [f64],
    pub vars: [usize; SLOTS],
    pub used: usize,
    /// Length below which a vector has no usable direction or derivative.
    tiny: f64,
    /// Set when the equation was evaluated at such a vector.
    pub singular: bool,
}

impl<'a> Ctx<'a> {
    pub fn new(x: &'a [f64]) -> Self {
        Self::at(x, 0.0)
    }

    pub fn at(x: &'a [f64], tiny: f64) -> Self {
        Ctx {
            x,
            vars: [0; SLOTS],
            used: 0,
            tiny,
            singular: false,
        }
    }

    fn var(&mut self, i: usize) -> Dual {
        let v = self.x.get(i).copied().unwrap_or(f64::NAN);
        if let Some(slot) = self.vars[..self.used].iter().position(|&g| g == i) {
            return Dual::variable(v, slot);
        }
        // No form reads more than SLOTS parameters.
        if self.used == SLOTS {
            return Dual::constant(f64::NAN);
        }
        self.vars[self.used] = i;
        self.used += 1;
        Dual::variable(v, self.used - 1)
    }

    fn pt(&mut self, p: PRef) -> V2 {
        V2 {
            x: self.var(p.0),
            y: self.var(p.0 + 1),
        }
    }

    fn dir(&mut self, l: LineRef) -> V2 {
        let a = self.pt(l.a);
        self.pt(l.b).sub(a)
    }

    fn note(&mut self, v: V2) -> V2 {
        self.singular |= v.x.v.hypot(v.y.v) <= self.tiny;
        v
    }

    fn len(&mut self, v: V2) -> Dual {
        self.note(v).length()
    }

    fn unit(&mut self, v: V2) -> V2 {
        self.note(v).unit()
    }

    fn angle(&mut self, v: V2) -> Dual {
        self.note(v).angle()
    }

    fn radius(&mut self, c: Circ) -> Dual {
        match c.radius {
            Radius::Scalar(i) => self.var(i),
            Radius::Through(p) => {
                let o = self.pt(c.center);
                {
                    let v = self.pt(p).sub(o);
                    self.len(v)
                }
            }
        }
    }

    fn signed_distance(&mut self, p: PRef, l: LineRef) -> Dual {
        let d = self.dir(l);
        let u = self.unit(d);
        let a = self.pt(l.a);
        u.cross(self.pt(p).sub(a))
    }
}

fn along(v: V2, axis: Axis) -> Dual {
    match axis {
        Axis::X => v.x,
        Axis::Y => v.y,
    }
}

impl Form {
    pub fn eval(&self, c: &mut Ctx<'_>) -> Dual {
        match *self {
            Form::Delta(a, b, axis) => {
                let a = c.pt(a);
                along(c.pt(b).sub(a), axis)
            }
            Form::LineDistance(p, l, sign, value) => {
                c.signed_distance(p, l).scale(sign).shift(-value)
            }
            Form::OnCircle(p, circ) => {
                let o = c.pt(circ.center);
                let v = c.pt(p).sub(o);
                c.len(v) - c.radius(circ)
            }
            Form::OnEllipse(p, center, at) => {
                let o = c.pt(center);
                let d = c.pt(p).sub(o);
                let (rx, ry, phi) = (c.var(at), c.var(at + 1), c.var(at + 2));
                let (s, co) = (phi.sin(), phi.cos());
                let local = V2 {
                    x: (d.x * co + d.y * s) * rx.recip(),
                    y: (d.y * co - d.x * s) * ry.recip(),
                };
                local.length().shift(-1.0)
            }
            Form::Sine(a, b) => {
                let d = c.dir(a);
                let u = c.unit(d);
                let d = c.dir(b);
                u.cross(c.unit(d))
            }
            Form::Cosine(a, b) => {
                let d = c.dir(a);
                let u = c.unit(d);
                let d = c.dir(b);
                u.dot(c.unit(d))
            }
            Form::Angle(a, b, value) => {
                let d = c.dir(a);
                let t = c.angle(d);
                let e = c.dir(b);
                let mut d = (c.angle(e) - t).shift(-value);
                d.v = normalize_signed(d.v);
                d
            }
            Form::TangentLine(l, circ, sign) => {
                c.signed_distance(circ.center, l).scale(sign) - c.radius(circ)
            }
            Form::TangentAt(l, center, at) => {
                let o = c.pt(center);
                let r = c.pt(at).sub(o);
                let d = c.dir(l);
                c.unit(d).dot(r)
            }
            Form::TangentCircles(a, b, k1, k2) => {
                let o = c.pt(a.center);
                let v = c.pt(b.center).sub(o);
                let d = c.len(v);
                d - c.radius(a).scale(k1) - c.radius(b).scale(k2)
            }
            Form::CentresAt(c1, c2, at) => {
                let o = c.pt(c1);
                let v = c.pt(c2).sub(o);
                let u = c.unit(v);
                u.cross(c.pt(at).sub(o))
            }
            Form::EqualLength(a, b) => {
                let (u, v) = (c.dir(a), c.dir(b));
                c.len(u) - c.len(v)
            }
            Form::EqualRadius(a, b) => c.radius(a) - c.radius(b),
            Form::MirrorOn(p, q, l) => {
                let both = c.signed_distance(p, l) + c.signed_distance(q, l);
                both.scale(0.5)
            }
            Form::MirrorSquare(p, q, l) => {
                let d = c.dir(l);
                let u = c.unit(d);
                let p = c.pt(p);
                u.dot(c.pt(q).sub(p))
            }
            Form::Middle(p, l, axis) => {
                let p = along(c.pt(p), axis);
                let (a, b) = (along(c.pt(l.a), axis), along(c.pt(l.b), axis));
                p - (a + b).scale(0.5)
            }
            Form::Value(i, target) => c.var(i).shift(-target),
            Form::Bearing(center, p, ux, uy) => {
                let o = c.pt(center);
                let r = c.pt(p).sub(o);
                r.y.scale(ux) - r.x.scale(uy)
            }
            Form::Distance(a, b, value) => {
                let a = c.pt(a);
                let v = c.pt(b).sub(a);
                c.len(v).shift(-value)
            }
            Form::AxisDistance(a, b, axis, sign, value) => {
                let a = c.pt(a);
                along(c.pt(b).sub(a), axis).scale(sign).shift(-value)
            }
            Form::Length(l, value) => {
                let d = c.dir(l);
                c.len(d).shift(-value)
            }
            Form::RadiusValue(circ, factor, value) => c.radius(circ).scale(factor).shift(-value),
            Form::ArcClosure(center, start, end) => {
                let o = c.pt(center);
                let v = c.pt(start).sub(o);
                let r = c.len(v);
                let w = c.pt(end).sub(o);
                c.len(w) - r
            }
        }
    }
}
