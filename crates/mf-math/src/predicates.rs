//! Robust orientation and in-circle predicates.
//!
//! Each predicate first evaluates the determinant in `f64` and accepts its sign
//! if the magnitude exceeds a proven bound on the rounding error. Otherwise the
//! determinant is evaluated exactly:
//!
//! * with floating-point expansions (Shewchuk, "Adaptive Precision
//!   Floating-Point Arithmetic", 1997) when every coordinate is zero or has a
//!   magnitude in `[2^-140, 2^200]`, where no product can overflow or lose bits
//!   to underflow;
//! * with arbitrary-size integers otherwise, so the sign is exact for every
//!   finite input.
//!
//! A NaN or infinite coordinate has no meaningful orientation: the result is
//! [`Sign::Zero`].

use std::cmp::Ordering;

use glam::{DVec2, DVec3};

/// Sign of a predicate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    /// Determinant below zero.
    Negative,
    /// Exactly zero: degenerate configuration.
    Zero,
    /// Determinant above zero.
    Positive,
}

impl Sign {
    /// The opposite sign.
    pub fn reverse(self) -> Self {
        match self {
            Sign::Negative => Sign::Positive,
            Sign::Zero => Sign::Zero,
            Sign::Positive => Sign::Negative,
        }
    }

    /// -1, 0 or 1.
    pub fn as_i8(self) -> i8 {
        match self {
            Sign::Negative => -1,
            Sign::Zero => 0,
            Sign::Positive => 1,
        }
    }

    fn of(v: f64) -> Self {
        match v.partial_cmp(&0.0) {
            Some(Ordering::Greater) => Sign::Positive,
            Some(Ordering::Less) => Sign::Negative,
            _ => Sign::Zero,
        }
    }
}

// Unit roundoff of binary64 and Shewchuk's forward error bounds for the
// floating-point evaluations below (round-to-nearest, no over/underflow).
const U: f64 = f64::EPSILON / 2.0;
const ORIENT2D_BOUND: f64 = (3.0 + 16.0 * U) * U;
const ORIENT3D_BOUND: f64 = (7.0 + 56.0 * U) * U;
const INCIRCLE_BOUND: f64 = (10.0 + 96.0 * U) * U;

/// Positive when `a`, `b`, `c` turn counterclockwise, negative when clockwise,
/// zero when collinear.
pub fn orient2d(a: DVec2, b: DVec2, c: DVec2) -> Sign {
    let p = [a.x, a.y, b.x, b.y, c.x, c.y];
    match range(&p) {
        Range::NonFinite => Sign::Zero,
        Range::Extreme => orient2d_exact::<Int>(&integers(&p)),
        Range::Safe => {
            let left = (a.x - c.x) * (b.y - c.y);
            let right = (a.y - c.y) * (b.x - c.x);
            let det = left - right;
            if det.abs() > ORIENT2D_BOUND * (left.abs() + right.abs()) {
                Sign::of(det)
            } else {
                orient2d_exact::<Expansion>(&p)
            }
        }
    }
}

/// Sign of `det[a-d; b-d; c-d]`. Positive when `d` lies on the side of the
/// plane `abc` from which `a`, `b`, `c` appear clockwise (below the plane for a
/// counterclockwise triangle seen from above); zero when coplanar.
pub fn orient3d(a: DVec3, b: DVec3, c: DVec3, d: DVec3) -> Sign {
    let p = [a.x, a.y, a.z, b.x, b.y, b.z, c.x, c.y, c.z, d.x, d.y, d.z];
    match range(&p) {
        Range::NonFinite => Sign::Zero,
        Range::Extreme => orient3d_exact::<Int>(&integers(&p)),
        Range::Safe => {
            let (ad, bd, cd) = (a - d, b - d, c - d);
            let bc = bd.x * cd.y;
            let cb = cd.x * bd.y;
            let ca = cd.x * ad.y;
            let ac = ad.x * cd.y;
            let ab = ad.x * bd.y;
            let ba = bd.x * ad.y;
            let det = ad.z * (bc - cb) + bd.z * (ca - ac) + cd.z * (ab - ba);
            let permanent = (bc.abs() + cb.abs()) * ad.z.abs()
                + (ca.abs() + ac.abs()) * bd.z.abs()
                + (ab.abs() + ba.abs()) * cd.z.abs();
            if det.abs() > ORIENT3D_BOUND * permanent {
                Sign::of(det)
            } else {
                orient3d_exact::<Expansion>(&p)
            }
        }
    }
}

/// For `a`, `b`, `c` in counterclockwise order: positive when `d` is inside
/// their circle, negative outside, zero when the four points are cocircular.
/// The sign flips if `abc` is clockwise.
pub fn incircle(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> Sign {
    let p = [a.x, a.y, b.x, b.y, c.x, c.y, d.x, d.y];
    match range(&p) {
        Range::NonFinite => Sign::Zero,
        Range::Extreme => incircle_exact::<Int>(&integers(&p)),
        Range::Safe => {
            let (ad, bd, cd) = (a - d, b - d, c - d);
            let bc = bd.x * cd.y;
            let cb = cd.x * bd.y;
            let ca = cd.x * ad.y;
            let ac = ad.x * cd.y;
            let ab = ad.x * bd.y;
            let ba = bd.x * ad.y;
            let alift = ad.x * ad.x + ad.y * ad.y;
            let blift = bd.x * bd.x + bd.y * bd.y;
            let clift = cd.x * cd.x + cd.y * cd.y;
            let det = alift * (bc - cb) + blift * (ca - ac) + clift * (ab - ba);
            let permanent = (bc.abs() + cb.abs()) * alift
                + (ca.abs() + ac.abs()) * blift
                + (ab.abs() + ba.abs()) * clift;
            if det.abs() > INCIRCLE_BOUND * permanent {
                Sign::of(det)
            } else {
                incircle_exact::<Expansion>(&p)
            }
        }
    }
}

enum Range {
    Safe,
    Extreme,
    NonFinite,
}

fn range(p: &[f64]) -> Range {
    // 2^-140 and 2^200, built from their exponent bits.
    const MIN: f64 = f64::from_bits((1023 - 140) << 52);
    const MAX: f64 = f64::from_bits((1023 + 200) << 52);
    if p.iter().any(|v| !v.is_finite()) {
        Range::NonFinite
    } else if p
        .iter()
        .all(|&v| v == 0.0 || (MIN..=MAX).contains(&v.abs()))
    {
        Range::Safe
    } else {
        Range::Extreme
    }
}

/// Exact ring arithmetic used by the fallback.
trait Exact: Sized {
    type Coord: Clone;
    fn diff(a: Self::Coord, b: Self::Coord) -> Self;
    fn add(&self, o: &Self) -> Self;
    fn sub(&self, o: &Self) -> Self;
    fn mul(&self, o: &Self) -> Self;
    fn sign(&self) -> Sign;
}

fn cross<T: Exact>(ax: &T, ay: &T, bx: &T, by: &T) -> T {
    ax.mul(by).sub(&bx.mul(ay))
}

fn orient2d_exact<T: Exact>(p: &[T::Coord]) -> Sign {
    let [ax, ay, bx, by] = [0, 1, 2, 3].map(|i| T::diff(p[i].clone(), p[4 + i % 2].clone()));
    cross(&ax, &ay, &bx, &by).sign()
}

fn orient3d_exact<T: Exact>(p: &[T::Coord]) -> Sign {
    let v: [[T; 3]; 3] = std::array::from_fn(|r| {
        std::array::from_fn(|k| T::diff(p[3 * r + k].clone(), p[9 + k].clone()))
    });
    let [a, b, c] = &v;
    a[2].mul(&cross(&b[0], &b[1], &c[0], &c[1]))
        .add(&b[2].mul(&cross(&c[0], &c[1], &a[0], &a[1])))
        .add(&c[2].mul(&cross(&a[0], &a[1], &b[0], &b[1])))
        .sign()
}

fn incircle_exact<T: Exact>(p: &[T::Coord]) -> Sign {
    let v: [[T; 2]; 3] = std::array::from_fn(|r| {
        std::array::from_fn(|k| T::diff(p[2 * r + k].clone(), p[6 + k].clone()))
    });
    let [a, b, c] = &v;
    let lift = |q: &[T; 2]| q[0].mul(&q[0]).add(&q[1].mul(&q[1]));
    lift(a)
        .mul(&cross(&b[0], &b[1], &c[0], &c[1]))
        .add(&lift(b).mul(&cross(&c[0], &c[1], &a[0], &a[1])))
        .add(&lift(c).mul(&cross(&a[0], &a[1], &b[0], &b[1])))
        .sign()
}

// ---- floating-point expansions -------------------------------------------

/// `a + b = x + y` exactly, `x` the rounded sum (Knuth).
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let x = a + b;
    let bv = x - a;
    let av = x - bv;
    (x, (a - av) + (b - bv))
}

/// As [`two_sum`] but requires `|a| >= |b|` or `a == 0` (Dekker).
fn fast_two_sum(a: f64, b: f64) -> (f64, f64) {
    let x = a + b;
    (x, b - (x - a))
}

/// Splits `a` into two 26-bit halves (Veltkamp).
fn split(a: f64) -> (f64, f64) {
    const SPLITTER: f64 = 134_217_729.0; // 2^27 + 1
    let c = SPLITTER * a;
    let hi = c - (c - a);
    (hi, a - hi)
}

/// `a * b = x + y` exactly, `x` the rounded product (Dekker).
fn two_product(a: f64, b: f64) -> (f64, f64) {
    let x = a * b;
    let (ah, al) = split(a);
    let (bh, bl) = split(b);
    let err = x - ah * bh - al * bh - ah * bl;
    (x, al * bl - err)
}

/// A number held exactly as a sum of non-overlapping doubles, smallest first,
/// with no zero terms (zero is the empty list).
struct Expansion(Vec<f64>);

impl Expansion {
    fn push(v: &mut Vec<f64>, x: f64) {
        if x != 0.0 {
            v.push(x);
        }
    }

    /// GROW-EXPANSION with zero elimination.
    fn grow(&self, b: f64) -> Self {
        let mut h = Vec::with_capacity(self.0.len() + 1);
        let mut q = b;
        for &e in &self.0 {
            let (sum, err) = two_sum(q, e);
            Self::push(&mut h, err);
            q = sum;
        }
        Self::push(&mut h, q);
        Self(h)
    }

    /// SCALE-EXPANSION with zero elimination.
    fn scale(&self, b: f64) -> Self {
        let mut h = Vec::with_capacity(self.0.len() * 2);
        let Some((&first, rest)) = self.0.split_first() else {
            return Self(h);
        };
        let (mut q, err) = two_product(first, b);
        Self::push(&mut h, err);
        for &e in rest {
            let (t1, t0) = two_product(e, b);
            let (sum, err) = two_sum(q, t0);
            Self::push(&mut h, err);
            let (new_q, err) = fast_two_sum(t1, sum);
            Self::push(&mut h, err);
            q = new_q;
        }
        Self::push(&mut h, q);
        Self(h)
    }
}

impl Exact for Expansion {
    type Coord = f64;

    fn diff(a: f64, b: f64) -> Self {
        Self(Vec::new()).grow(a).grow(-b)
    }

    fn add(&self, o: &Self) -> Self {
        o.0.iter().fold(Self(self.0.clone()), |acc, &x| acc.grow(x))
    }

    fn sub(&self, o: &Self) -> Self {
        o.0.iter()
            .fold(Self(self.0.clone()), |acc, &x| acc.grow(-x))
    }

    fn mul(&self, o: &Self) -> Self {
        o.0.iter()
            .fold(Self(Vec::new()), |acc, &x| acc.add(&self.scale(x)))
    }

    fn sign(&self) -> Sign {
        // The last term outweighs the sum of all the others.
        self.0.last().map_or(Sign::Zero, |&x| Sign::of(x))
    }
}

// ---- arbitrary-size integers ---------------------------------------------

/// Signed integer: little-endian 32-bit limbs without leading zeros.
#[derive(Clone)]
struct Int {
    negative: bool,
    limbs: Vec<u32>,
}

/// Rewrites finite doubles as integers in a common binary unit. The predicates
/// are homogeneous, so the common factor does not change any sign.
fn integers(p: &[f64]) -> Vec<Int> {
    // (mantissa, exponent) with value = mantissa * 2^exponent.
    let parts: Vec<(u64, i32)> = p
        .iter()
        .map(|v| {
            let bits = v.to_bits();
            let exp = ((bits >> 52) & 0x7ff) as i32;
            let frac = bits & ((1 << 52) - 1);
            if exp == 0 {
                (frac, -1074)
            } else {
                (frac | (1 << 52), exp - 1075)
            }
        })
        .collect();
    let unit = parts
        .iter()
        .filter(|(m, _)| *m != 0)
        .map(|&(_, e)| e)
        .min()
        .unwrap_or(0);
    parts
        .iter()
        .zip(p)
        .map(|(&(m, e), v)| {
            let shift = if m == 0 { 0 } else { (e - unit) as usize };
            let mut limbs = vec![0u32; shift / 32];
            let wide = u128::from(m) << (shift % 32);
            limbs.extend((0..3).map(|i| (wide >> (32 * i)) as u32));
            Int::new(v.is_sign_negative(), limbs)
        })
        .collect()
}

impl Int {
    fn new(negative: bool, mut limbs: Vec<u32>) -> Self {
        while limbs.last() == Some(&0) {
            limbs.pop();
        }
        Self {
            negative: negative && !limbs.is_empty(),
            limbs,
        }
    }

    fn cmp_magnitude(&self, o: &Self) -> Ordering {
        self.limbs
            .len()
            .cmp(&o.limbs.len())
            .then_with(|| self.limbs.iter().rev().cmp(o.limbs.iter().rev()))
    }

    fn signed_add(&self, o: &Self, o_negative: bool) -> Self {
        let (big, small, negative) = if self.cmp_magnitude(o) == Ordering::Less {
            (o, self, o_negative)
        } else {
            (self, o, self.negative)
        };
        let subtract = self.negative != o_negative;
        let mut out = Vec::with_capacity(big.limbs.len() + 1);
        let mut carry = 0i64;
        for (i, &x) in big.limbs.iter().enumerate() {
            let y = i64::from(small.limbs.get(i).copied().unwrap_or(0));
            let t = i64::from(x) + if subtract { -y } else { y } + carry;
            out.push(t as u32);
            carry = t >> 32;
        }
        if carry > 0 {
            out.push(carry as u32);
        }
        Self::new(negative, out)
    }
}

impl Exact for Int {
    type Coord = Int;

    fn diff(a: Int, b: Int) -> Self {
        a.sub(&b)
    }

    fn add(&self, o: &Self) -> Self {
        self.signed_add(o, o.negative)
    }

    fn sub(&self, o: &Self) -> Self {
        self.signed_add(o, !o.negative)
    }

    fn mul(&self, o: &Self) -> Self {
        let mut out = vec![0u32; self.limbs.len() + o.limbs.len()];
        for (i, &x) in self.limbs.iter().enumerate() {
            let mut carry = 0u64;
            for (j, &y) in o.limbs.iter().enumerate() {
                let t = u64::from(x) * u64::from(y) + u64::from(out[i + j]) + carry;
                out[i + j] = t as u32;
                carry = t >> 32;
            }
            out[i + o.limbs.len()] = carry as u32;
        }
        Self::new(self.negative != o.negative, out)
    }

    fn sign(&self) -> Sign {
        match (self.limbs.is_empty(), self.negative) {
            (true, _) => Sign::Zero,
            (false, true) => Sign::Negative,
            (false, false) => Sign::Positive,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "predicates_tests.rs"]
mod tests;
