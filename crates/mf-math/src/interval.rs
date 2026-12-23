//! Closed real intervals.

use serde::de::Error as _;
use serde::ser::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::tol::Tol;

/// Closed interval `[lo, hi]`. It is empty when `lo > hi`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Interval {
    /// Lower bound.
    pub lo: f64,
    /// Upper bound.
    pub hi: f64,
}

impl Default for Interval {
    fn default() -> Self {
        Self::EMPTY
    }
}

impl Interval {
    /// The empty interval, identity of [`Interval::union`].
    pub const EMPTY: Self = Self {
        lo: f64::INFINITY,
        hi: f64::NEG_INFINITY,
    };

    /// Interval spanning two values given in either order.
    pub fn new(a: f64, b: f64) -> Self {
        Self {
            lo: a.min(b),
            hi: a.max(b),
        }
    }

    /// Whether the interval holds no value.
    pub fn is_empty(&self) -> bool {
        self.lo > self.hi
    }

    /// `hi - lo`, or zero when empty.
    pub fn length(&self) -> f64 {
        if self.is_empty() {
            0.0
        } else {
            self.hi - self.lo
        }
    }

    /// Midpoint. Meaningless (NaN) for an empty interval.
    pub fn mid(&self) -> f64 {
        0.5 * self.lo + 0.5 * self.hi
    }

    /// Exact membership test.
    pub fn contains_exact(&self, x: f64) -> bool {
        self.lo <= x && x <= self.hi
    }

    /// Membership with both ends widened by `tol.linear`.
    /// An empty interval contains nothing.
    pub fn contains(&self, x: f64, tol: &Tol) -> bool {
        !self.is_empty() && self.lo - tol.linear <= x && x <= self.hi + tol.linear
    }

    /// Nearest value inside the interval; `x` itself when empty.
    pub fn clamp(&self, x: f64) -> f64 {
        if self.is_empty() {
            x
        } else {
            x.max(self.lo).min(self.hi)
        }
    }

    /// Common part; empty if the intervals are disjoint.
    pub fn intersect(&self, o: &Self) -> Self {
        let r = Self {
            lo: self.lo.max(o.lo),
            hi: self.hi.min(o.hi),
        };
        if r.is_empty() { Self::EMPTY } else { r }
    }

    /// Smallest interval holding both.
    pub fn union(&self, o: &Self) -> Self {
        if self.is_empty() {
            *o
        } else if o.is_empty() {
            *self
        } else {
            Self {
                lo: self.lo.min(o.lo),
                hi: self.hi.max(o.hi),
            }
        }
    }

    /// Value at parameter `t`, where 0 gives `lo` and 1 gives `hi`.
    pub fn lerp(&self, t: f64) -> f64 {
        (1.0 - t) * self.lo + t * self.hi
    }

    /// Inverse of [`Interval::lerp`]. `None` if empty or of zero length.
    pub fn param(&self, x: f64) -> Option<f64> {
        let len = self.length();
        (len > 0.0).then(|| (x - self.lo) / len)
    }

    /// Affinely maps `x` from this interval onto `target`.
    /// `None` under the same conditions as [`Interval::param`].
    pub fn map_to(&self, x: f64, target: &Self) -> Option<f64> {
        self.param(x).map(|t| target.lerp(t))
    }
}

/// Serialised as `null` when empty, otherwise as `[lo, hi]`, so that the empty
/// interval survives formats without infinities (JSON). A non-empty interval
/// with a bound that is not finite is an error both ways.
impl Serialize for Interval {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.is_empty() {
            None::<[f64; 2]>.serialize(serializer)
        } else if self.lo.is_finite() && self.hi.is_finite() {
            Some([self.lo, self.hi]).serialize(serializer)
        } else {
            Err(S::Error::custom("interval bounds are not finite"))
        }
    }
}

impl<'de> Deserialize<'de> for Interval {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match Option::<[f64; 2]>::deserialize(deserializer)? {
            None => Ok(Self::EMPTY),
            Some([lo, hi]) if lo.is_finite() && hi.is_finite() && lo <= hi => Ok(Self { lo, hi }),
            Some([lo, hi]) => Err(D::Error::custom(format!("invalid interval [{lo}, {hi}]"))),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn ordering_and_measures() {
        let i = Interval::new(3.0, -1.0);
        assert_eq!((i.lo, i.hi, i.length(), i.mid()), (-1.0, 3.0, 4.0, 1.0));
    }

    #[test]
    fn empty_behaviour() {
        let e = Interval::EMPTY;
        assert!(e.is_empty() && e.length() == 0.0);
        assert!(!e.contains(0.0, &Tol::default()));
        assert_eq!(e.clamp(5.0), 5.0);
        let a = Interval::new(1.0, 2.0);
        assert_eq!(e.union(&a), a);
        assert_eq!(a.union(&e), a);
        assert!(a.intersect(&e).is_empty());
    }

    #[test]
    fn contains_and_clamp() {
        let i = Interval::new(0.0, 1.0);
        let t = Tol::new(0.1, 0.0);
        assert!(i.contains(1.05, &t) && !i.contains_exact(1.05));
        assert!(!i.contains(-0.2, &t));
        assert_eq!(i.clamp(2.0), 1.0);
    }

    #[test]
    fn set_operations() {
        let a = Interval::new(0.0, 2.0);
        let b = Interval::new(1.0, 3.0);
        assert_eq!(a.intersect(&b), Interval::new(1.0, 2.0));
        assert_eq!(a.union(&b), Interval::new(0.0, 3.0));
        assert!(a.intersect(&Interval::new(5.0, 6.0)).is_empty());
    }

    #[test]
    fn serde_round_trip() {
        for i in [
            Interval::EMPTY,
            Interval::new(-1.5, 2.0),
            Interval::new(0.0, 0.0),
            Interval::new(f64::MIN, f64::MAX),
        ] {
            let text = serde_json::to_string(&i).unwrap();
            assert_eq!(
                serde_json::from_str::<Interval>(&text).unwrap(),
                i,
                "{text}"
            );
        }
        assert_eq!(serde_json::to_string(&Interval::EMPTY).unwrap(), "null");
    }

    #[test]
    fn serde_refuses_hostile_values() {
        for text in [
            "[2,1]",
            "[1]",
            "[1,2,3]",
            "[null,1]",
            "[1e999,2]",
            "[NaN,1]",
            "[-Infinity,Infinity]",
            "{}",
            "7",
            "\"x\"",
            "[",
        ] {
            assert!(serde_json::from_str::<Interval>(text).is_err(), "{text}");
        }
        for (lo, hi) in [(0.0, f64::INFINITY), (f64::NAN, 1.0)] {
            let i = Interval { lo, hi };
            assert!(serde_json::to_string(&i).is_err(), "{i:?}");
        }
    }

    #[test]
    fn parameter_mapping() {
        let a = Interval::new(2.0, 4.0);
        assert_eq!(a.lerp(0.5), 3.0);
        assert_eq!(a.param(3.0), Some(0.5));
        assert_eq!(a.map_to(3.0, &Interval::new(0.0, 10.0)), Some(5.0));
        assert_eq!(Interval::new(1.0, 1.0).param(1.0), None);
    }
}
