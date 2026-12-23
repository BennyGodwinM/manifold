//! Instance markers: what tells the faces of the copies of one feature apart,
//! and the serialised forms of [`Origin`] and [`FaceName`] that carry them.

use std::fmt;

use serde::de::{Error, IgnoredAny, SeqAccess, Visitor};
use serde::ser::SerializeSeq;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::{FaceName, Origin, Role};

/// Marks a marker that is a hash (of nested copies, or of numbers too large to
/// be written out), so that it never equals a written-out one.
const HASHED: u64 = 1 << 63;
/// Largest feature id a written-out marker holds.
const MAX_FEATURE: u64 = (1 << 31) - 1;
/// Largest row or column a written-out marker holds.
pub const MAX_INSTANCE_INDEX: u32 = 0xFFFF;

/// FNV-1a over the little-endian bytes of the words.
fn hash(words: &[u64]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for byte in words.iter().flat_map(|w| w.to_le_bytes()) {
        h = (h ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    h | HASHED
}

/// The marker of the copy at place `(row, column)` made by `feature`. It
/// depends on nothing else, so a face keeps its name when the number of copies
/// changes. It is never 0, the marker of the original, unless all three are 0.
///
/// Up to [`MAX_INSTANCE_INDEX`] rows and columns and 2^31 features the marker
/// is `feature << 32 | row << 16 | column`.
pub fn instance_marker(feature: u64, row: u32, column: u32) -> u64 {
    if feature <= MAX_FEATURE && row <= MAX_INSTANCE_INDEX && column <= MAX_INSTANCE_INDEX {
        feature << 32 | u64::from(row) << 16 | u64::from(column)
    } else {
        hash(&[feature, u64::from(row), u64::from(column)])
    }
}

/// The feature, row and column of a written-out marker; `None` for the
/// original and for a hashed marker (a copy of a copy).
pub fn instance_parts(marker: u64) -> Option<(u64, u32, u32)> {
    let low = |v: u64| u32::try_from(v & u64::from(MAX_INSTANCE_INDEX)).unwrap_or(0);
    (marker != 0 && marker & HASHED == 0).then(|| (marker >> 32, low(marker >> 16), low(marker)))
}

/// The marker of a copy, marked `copy`, of a face already marked `of`: the
/// new marker for an original, otherwise a hash of both.
pub(crate) fn nested(of: u64, copy: u64) -> u64 {
    match (of, copy) {
        (0, m) | (m, 0) => m,
        _ => hash(&[of, copy]),
    }
}

impl Serialize for Origin {
    /// `[feature, role, element]`, with the instance marker as a fourth number
    /// only for a copy.
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut seq = s.serialize_seq(Some(if self.instance == 0 { 3 } else { 4 }))?;
        seq.serialize_element(&self.feature)?;
        seq.serialize_element(&self.role)?;
        seq.serialize_element(&self.element)?;
        if self.instance != 0 {
            seq.serialize_element(&self.instance)?;
        }
        seq.end()
    }
}

impl Serialize for FaceName {
    /// `[feature, role, element, piece]`, with the instance marker as a fifth
    /// number only for a copy.
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let o = self.origin;
        let mut seq = s.serialize_seq(Some(if o.instance == 0 { 4 } else { 5 }))?;
        seq.serialize_element(&o.feature)?;
        seq.serialize_element(&o.role)?;
        seq.serialize_element(&o.element)?;
        seq.serialize_element(&self.piece)?;
        if o.instance != 0 {
            seq.serialize_element(&o.instance)?;
        }
        seq.end()
    }
}

/// Reads a list of exactly the numbers of a name.
struct Parts {
    /// Whether a piece number follows the element.
    piece: bool,
}

impl<'de> Visitor<'de> for Parts {
    type Value = FaceName;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.piece {
            "[feature, role, element, piece] with an optional instance"
        } else {
            "[feature, role, element] with an optional instance"
        })
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<FaceName, A::Error> {
        let short = || A::Error::custom("a face name is too short");
        let feature: u64 = seq.next_element()?.ok_or_else(short)?;
        let role: Role = seq.next_element()?.ok_or_else(short)?;
        let element: u64 = seq.next_element()?.ok_or_else(short)?;
        let piece: u32 = if self.piece {
            seq.next_element()?.ok_or_else(short)?
        } else {
            0
        };
        let instance: u64 = seq.next_element()?.unwrap_or(0);
        if seq.next_element::<IgnoredAny>()?.is_some() {
            return Err(A::Error::custom("a face name is too long"));
        }
        Ok(FaceName {
            origin: Origin {
                feature,
                role,
                element,
                instance,
            },
            piece,
        })
    }
}

impl<'de> Deserialize<'de> for Origin {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_seq(Parts { piece: false }).map(|n| n.origin)
    }
}

impl<'de> Deserialize<'de> for FaceName {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_seq(Parts { piece: true })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn stored_forms() {
        let plain = FaceName::new(7, Role::EndCap, 0);
        assert_eq!(serde_json::to_string(&plain).unwrap(), "[7,2,0,0]");
        assert_eq!(serde_json::to_string(&plain.origin).unwrap(), "[7,2,0]");
        let mut copy = plain;
        copy.origin.instance = instance_marker(9, 2, 1);
        let text = serde_json::to_string(&copy).unwrap();
        assert_eq!(serde_json::from_str::<FaceName>(&text).unwrap(), copy);
        assert_eq!(
            serde_json::from_str::<FaceName>("[7,2,0,0]").unwrap(),
            plain
        );
        assert!(serde_json::from_str::<FaceName>("[7,2,0]").is_err());
        assert!(serde_json::from_str::<FaceName>("[7,2,0,0,1,1]").is_err());
        assert_eq!(instance_parts(copy.origin.instance), Some((9, 2, 1)));
        let twice = nested(copy.origin.instance, instance_marker(10, 1, 1));
        assert!(instance_parts(twice).is_none() && twice != 0);
        assert_ne!(
            twice,
            nested(copy.origin.instance, instance_marker(10, 1, 2))
        );
    }
}
