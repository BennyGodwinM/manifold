//! Forward-mode differentiation: a value with its gradient over the few
//! variables one equation reads. The derivatives are exact, not sampled.

use std::ops::{Add, Mul, Neg, Sub};

/// Most variables one equation may read.
pub(crate) const SLOTS: usize = 10;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Dual {
    pub v: f64,
    pub g: [f64; SLOTS],
}

impl Dual {
    pub fn constant(v: f64) -> Self {
        Dual { v, g: [0.0; SLOTS] }
    }

    pub fn variable(v: f64, slot: usize) -> Self {
        let mut d = Self::constant(v);
        d.g[slot] = 1.0;
        d
    }

    /// `f(self)` given its value and slope.
    fn chain(self, v: f64, slope: f64) -> Self {
        Dual {
            v,
            g: self.g.map(|g| g * slope),
        }
    }

    pub fn sin(self) -> Self {
        self.chain(self.v.sin(), self.v.cos())
    }

    pub fn cos(self) -> Self {
        self.chain(self.v.cos(), -self.v.sin())
    }

    pub fn recip(self) -> Self {
        let r = 1.0 / self.v;
        self.chain(r, -r * r)
    }

    pub fn scale(self, k: f64) -> Self {
        self.chain(self.v * k, k)
    }

    pub fn shift(mut self, k: f64) -> Self {
        self.v += k;
        self
    }
}

impl Add for Dual {
    type Output = Dual;
    fn add(self, o: Dual) -> Dual {
        Dual {
            v: self.v + o.v,
            g: std::array::from_fn(|i| self.g[i] + o.g[i]),
        }
    }
}

impl Sub for Dual {
    type Output = Dual;
    fn sub(self, o: Dual) -> Dual {
        Dual {
            v: self.v - o.v,
            g: std::array::from_fn(|i| self.g[i] - o.g[i]),
        }
    }
}

// The product rule adds.
#[allow(clippy::suspicious_arithmetic_impl)]
impl Mul for Dual {
    type Output = Dual;
    fn mul(self, o: Dual) -> Dual {
        Dual {
            v: self.v * o.v,
            g: std::array::from_fn(|i| self.g[i] * o.v + o.g[i] * self.v),
        }
    }
}

impl Neg for Dual {
    type Output = Dual;
    fn neg(self) -> Dual {
        self.scale(-1.0)
    }
}

/// Plane vector of duals.
#[derive(Debug, Clone, Copy)]
pub(crate) struct V2 {
    pub x: Dual,
    pub y: Dual,
}

impl V2 {
    pub fn sub(self, o: V2) -> V2 {
        V2 {
            x: self.x - o.x,
            y: self.y - o.y,
        }
    }

    pub fn dot(self, o: V2) -> Dual {
        self.x * o.x + self.y * o.y
    }

    pub fn cross(self, o: V2) -> Dual {
        self.x * o.y - self.y * o.x
    }

    /// Length. At zero length the gradient is taken along +x, so that a
    /// dimension between coincident points can still push them apart.
    pub fn length(self) -> Dual {
        let l = self.x.v.hypot(self.y.v);
        if l > 0.0 && (self.x.v / l).is_finite() {
            let (cx, cy) = (self.x.v / l, self.y.v / l);
            Dual {
                v: l,
                g: std::array::from_fn(|i| cx * self.x.g[i] + cy * self.y.g[i]),
            }
        } else {
            Dual { v: l, g: self.x.g }
        }
    }

    /// Unit vector; zero vectors stay zero with zero gradient.
    pub fn unit(self) -> V2 {
        let l = self.length();
        if l.v > 0.0 && l.v.recip().is_finite() {
            let r = l.recip();
            V2 {
                x: self.x * r,
                y: self.y * r,
            }
        } else {
            let z = Dual::constant(0.0);
            V2 { x: z, y: z }
        }
    }

    /// Direction angle.
    pub fn angle(self) -> Dual {
        let l = self.x.v.hypot(self.y.v);
        let v = self.y.v.atan2(self.x.v);
        if l > 0.0 && l.recip().is_finite() {
            let (cx, cy) = (self.x.v / l / l, self.y.v / l / l);
            Dual {
                v,
                g: std::array::from_fn(|i| cx * self.y.g[i] - cy * self.x.g[i]),
            }
        } else {
            Dual::constant(v)
        }
    }
}
