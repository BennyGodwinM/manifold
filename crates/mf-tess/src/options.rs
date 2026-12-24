//! Tessellation settings.

use serde::{Deserialize, Serialize};

use crate::error::TessError;

/// Upper limit of [`TessOptions::min_segments_per_circle`].
const MAX_MIN_SEGMENTS: u32 = 4096;
/// Upper limit of [`TessOptions::max_points_per_face`].
const MAX_FACE_POINTS: usize = 4_000_000;

/// How finely to mesh.
///
/// The default suits on-screen display of millimetre-sized parts: chord
/// tolerance 0.1 mm, angle tolerance 20 degrees, no edge length limit, at
/// least 16 segments per full circle, at most 200 000 points per face.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TessOptions {
    /// Largest wanted distance between the mesh and the true geometry (mm).
    pub chord_tol: f64,
    /// Largest wanted turn of the normal or tangent across one segment
    /// (radians, at most π).
    pub angle_tol: f64,
    /// If set, edge segments are no longer than this and interior points are
    /// spaced to keep triangle sides near or below it (mm).
    pub max_edge_len: Option<f64>,
    /// Fewest segments used for a full turn, pro rata for arcs (3 to 4096).
    /// A torus uses at least 6, and is never so coarse that a facet sags
    /// past a fraction of its tube radius.
    pub min_segments_per_circle: u32,
    /// Cap on interior grid points of a face and on segments of an edge
    /// (16 to 4 000 000). Where it applies, the tolerances may not be met.
    pub max_points_per_face: usize,
    /// The chord tolerance and edge length limit are as given for bodies up to
    /// this size (mm, box diagonal) and grow in proportion beyond it, so that
    /// the cost of a mesh does not grow with the absolute size of a body.
    #[serde(
        default = "default_reference_size",
        skip_serializing_if = "is_default_reference_size"
    )]
    pub reference_size: f64,
}

/// Default of [`TessOptions::reference_size`] (mm).
pub const DEFAULT_REFERENCE_SIZE: f64 = 2000.0;

fn default_reference_size() -> f64 {
    DEFAULT_REFERENCE_SIZE
}

// The default is not written, so that settings fingerprints made before the
// field existed stay the same.
#[allow(clippy::float_cmp)]
fn is_default_reference_size(size: &f64) -> bool {
    *size == DEFAULT_REFERENCE_SIZE
}

impl TessOptions {
    /// These options for a body of this box diagonal.
    pub(crate) fn scaled_to(&self, diagonal: f64) -> Self {
        let by = (diagonal / self.reference_size).max(1.0);
        Self {
            chord_tol: self.chord_tol * by,
            max_edge_len: self.max_edge_len.map(|l| l * by),
            ..*self
        }
    }
}

impl Default for TessOptions {
    fn default() -> Self {
        TessOptions {
            chord_tol: 0.1,
            angle_tol: 20f64.to_radians(),
            max_edge_len: None,
            min_segments_per_circle: 16,
            max_points_per_face: 200_000,
            reference_size: DEFAULT_REFERENCE_SIZE,
        }
    }
}

impl TessOptions {
    /// Checks that every value is in range.
    pub fn validate(&self) -> Result<(), TessError> {
        let positive = |x: f64| x.is_finite() && x > 0.0;
        let bad = |what| Err(TessError::InvalidOptions(what));
        if !positive(self.chord_tol) {
            bad("tess.option.chord_tol_must_be_positive_and_finite")
        } else if !positive(self.angle_tol) || self.angle_tol > std::f64::consts::PI {
            bad("tess.option.angle_tol_must_lie_in_0_pi")
        } else if self.max_edge_len.is_some_and(|l| !positive(l)) {
            bad("tess.option.max_edge_len_must_be_positive_and_finite")
        } else if !(3..=MAX_MIN_SEGMENTS).contains(&self.min_segments_per_circle) {
            bad("tess.option.min_segments_per_circle_must_lie_in_3_40")
        } else if !positive(self.reference_size) {
            bad("tess.option.reference_size_must_be_positive_and_fini")
        } else if !(16..=MAX_FACE_POINTS).contains(&self.max_points_per_face) {
            bad("tess.option.max_points_per_face_must_lie_in_16_40000")
        } else {
            Ok(())
        }
    }
}

/// Levels of detail, finest first.
///
/// The default has three levels: chord tolerance 0.02 / 0.1 / 0.5 mm, angle
/// tolerance 10 / 20 / 40 degrees, and 32 / 16 / 8 segments per circle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Vec<TessOptions>", into = "Vec<TessOptions>")]
pub struct LodSet {
    levels: Vec<TessOptions>,
}

impl LodSet {
    /// A set of valid levels whose chord tolerances do not decrease.
    pub fn new(levels: Vec<TessOptions>) -> Result<Self, TessError> {
        if levels.is_empty() {
            return Err(TessError::InvalidOptions(
                "tess.option.a_lod_set_needs_a_level",
            ));
        }
        for level in &levels {
            level.validate()?;
        }
        if levels.windows(2).any(|w| w[0].chord_tol > w[1].chord_tol) {
            return Err(TessError::InvalidOptions("tess.option.levels_order"));
        }
        Ok(LodSet { levels })
    }

    /// The levels, finest first.
    pub fn levels(&self) -> &[TessOptions] {
        &self.levels
    }
}

impl Default for LodSet {
    fn default() -> Self {
        let level = |chord_tol, degrees: f64, min_segments_per_circle| TessOptions {
            chord_tol,
            angle_tol: degrees.to_radians(),
            min_segments_per_circle,
            ..TessOptions::default()
        };
        LodSet {
            levels: vec![
                level(0.02, 10.0, 32),
                level(0.1, 20.0, 16),
                level(0.5, 40.0, 8),
            ],
        }
    }
}

impl TryFrom<Vec<TessOptions>> for LodSet {
    type Error = TessError;
    fn try_from(v: Vec<TessOptions>) -> Result<Self, TessError> {
        LodSet::new(v)
    }
}

impl From<LodSet> for Vec<TessOptions> {
    fn from(s: LodSet) -> Self {
        s.levels
    }
}
