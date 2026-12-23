//! Coordinate frames and transforms.

pub use transform::Transform;
mod transform;

use glam::{DMat3, DMat4, DQuat, DVec3, DVec4};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::angle::{any_perpendicular, unit_scaled};
use crate::tol::Tol;

/// Errors from building frames and transforms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum FrameError {
    /// A direction was zero or not finite.
    #[error("direction vector is zero or not finite")]
    DegenerateDirection,
    /// The X hint is parallel to Z.
    #[error("x direction is parallel to z")]
    ParallelDirections,
    /// The matrix has non-finite entries or a projective bottom row.
    #[error("matrix is not a finite affine transform")]
    NotAffine,
    /// The matrix axes are not orthonormal.
    #[error("matrix axes are not orthonormal")]
    NotOrthonormal,
    /// The matrix mirrors space.
    #[error("matrix is left-handed")]
    LeftHanded,
    /// The matrix cannot be inverted.
    #[error("matrix is singular")]
    Singular,
    /// The transform shears or scales unevenly.
    #[error("transform does not preserve angles")]
    NotSimilarity,
}

/// Largest departure from unit length and right angles accepted in a loaded
/// frame: far above rounding, far below any geometric tolerance.
const LOAD_BOUND: f64 = 1e-9;

/// Departure that is ordinary rounding. A frame within it is loaded unchanged;
/// also the determinant below which a loaded transform is singular.
const ROUNDING_BOUND: f64 = 16.0 * f64::EPSILON;

/// Right-handed orthonormal coordinate frame.
///
/// The fields are public for reading and cheap construction; code that writes
/// them must keep the axes orthonormal and right-handed.
///
/// Serialised as `{"origin":[x,y,z],"x":[..],"y":[..],"z":[..]}`. Loading
/// rejects non-finite values and axes that are not orthonormal and right-handed
/// within 1e-9, and removes any drift beyond rounding (Z keeps its direction).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "RawFrame")]
pub struct Frame {
    /// Origin in world coordinates.
    pub origin: DVec3,
    /// Unit X axis.
    pub x: DVec3,
    /// Unit Y axis.
    pub y: DVec3,
    /// Unit Z axis.
    pub z: DVec3,
}

/// Unchecked serialised form of [`Frame`].
#[derive(Deserialize)]
#[serde(rename = "Frame")]
struct RawFrame {
    origin: DVec3,
    x: DVec3,
    y: DVec3,
    z: DVec3,
}

/// Why a serialised frame was refused.
#[derive(Debug, Error)]
enum FrameLoadError {
    #[error("frame has a NaN or infinite component")]
    NonFinite,
    #[error("frame has a zero axis")]
    ZeroAxis,
    #[error(transparent)]
    Invalid(#[from] FrameError),
}

impl TryFrom<RawFrame> for Frame {
    type Error = FrameLoadError;

    fn try_from(r: RawFrame) -> Result<Self, FrameLoadError> {
        let RawFrame { origin, x, y, z } = r;
        if ![origin, x, y, z].iter().all(|v| v.is_finite()) {
            return Err(FrameLoadError::NonFinite);
        }
        if [x, y, z].contains(&DVec3::ZERO) {
            return Err(FrameLoadError::ZeroAxis);
        }
        let departures = [
            x.length() - 1.0,
            y.length() - 1.0,
            z.length() - 1.0,
            x.dot(y),
            y.dot(z),
            z.dot(x),
        ];
        // `all` with `<=` also refuses NaN and overflow.
        let within = |bound: f64| departures.iter().all(|d| d.abs() <= bound);
        if !within(LOAD_BOUND) {
            return Err(FrameError::NotOrthonormal.into());
        }
        if x.cross(y).dot(z) < 0.0 {
            return Err(FrameError::LeftHanded.into());
        }
        if within(ROUNDING_BOUND) {
            return Ok(Self { origin, x, y, z });
        }
        let z = z.normalize();
        let x = (x - z * x.dot(z)).normalize();
        Ok(Self::from_unit_zx(origin, z, x))
    }
}

impl Default for Frame {
    fn default() -> Self {
        Self::world()
    }
}

impl Frame {
    /// The world frame.
    pub const fn world() -> Self {
        Self {
            origin: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Y,
            z: DVec3::Z,
        }
    }

    /// Frame with the given Z direction and a stable X direction
    /// (see [`any_perpendicular`]).
    pub fn from_origin_z(origin: DVec3, z: DVec3) -> Result<Self, FrameError> {
        let z = unit_scaled(z).ok_or(FrameError::DegenerateDirection)?;
        let x = any_perpendicular(z).ok_or(FrameError::DegenerateDirection)?;
        Ok(Self::from_unit_zx(origin, z, x))
    }

    /// Frame with the given Z direction and X as close to `x_hint` as possible.
    /// Fails if the two are parallel within `tol.angular`.
    pub fn from_origin_zx(
        origin: DVec3,
        z: DVec3,
        x_hint: DVec3,
        tol: &Tol,
    ) -> Result<Self, FrameError> {
        let z = unit_scaled(z).ok_or(FrameError::DegenerateDirection)?;
        let h = unit_scaled(x_hint).ok_or(FrameError::DegenerateDirection)?;
        if tol.parallel(z, h) {
            return Err(FrameError::ParallelDirections);
        }
        // Projecting twice removes the cancellation error of nearly parallel input.
        let p = h - z * h.dot(z);
        let x = unit_scaled(p - z * p.dot(z)).ok_or(FrameError::ParallelDirections)?;
        Ok(Self::from_unit_zx(origin, z, x))
    }

    fn from_unit_zx(origin: DVec3, z: DVec3, x: DVec3) -> Self {
        Self {
            origin,
            x,
            y: z.cross(x).normalize(),
            z,
        }
    }

    /// Matrix taking local coordinates to world coordinates.
    pub fn to_mat4(&self) -> DMat4 {
        DMat4::from_cols(
            self.x.extend(0.0),
            self.y.extend(0.0),
            self.z.extend(0.0),
            self.origin.extend(1.0),
        )
    }

    /// Reads a frame from a rigid matrix, checking within `tol.angular`.
    pub fn from_mat4(m: DMat4, tol: &Tol) -> Result<Self, FrameError> {
        check_affine(&m, tol)?;
        let l = DMat3::from_mat4(m);
        if !is_orthonormal(&l, tol) {
            return Err(FrameError::NotOrthonormal);
        }
        if l.determinant() < 0.0 {
            return Err(FrameError::LeftHanded);
        }
        Self::from_origin_zx(m.w_axis.truncate(), l.z_axis, l.x_axis, tol)
    }

    /// World point to local coordinates.
    pub fn point_to_local(&self, p: DVec3) -> DVec3 {
        self.vector_to_local(p - self.origin)
    }

    /// Local point to world coordinates.
    pub fn point_to_world(&self, p: DVec3) -> DVec3 {
        self.origin + self.vector_to_world(p)
    }

    /// World vector to local components.
    pub fn vector_to_local(&self, v: DVec3) -> DVec3 {
        DVec3::new(v.dot(self.x), v.dot(self.y), v.dot(self.z))
    }

    /// Local vector to world components.
    pub fn vector_to_world(&self, v: DVec3) -> DVec3 {
        self.x * v.x + self.y * v.y + self.z * v.z
    }

    /// Moves the frame by a similarity transform (rigid motion, uniform scale,
    /// mirror). Axes stay unit length. Under a mirror, Z and X are mirrored and
    /// Y is recomputed so that the result remains right-handed.
    pub fn transformed(&self, t: &Transform, tol: &Tol) -> Result<Self, FrameError> {
        if !t.is_uniform_scale(tol) {
            return Err(FrameError::NotSimilarity);
        }
        Self::from_origin_zx(
            t.point(self.origin),
            t.vector(self.z),
            t.vector(self.x),
            tol,
        )
    }
}

fn check_affine(m: &DMat4, tol: &Tol) -> Result<(), FrameError> {
    let bottom = DVec4::new(m.x_axis.w, m.y_axis.w, m.z_axis.w, m.w_axis.w);
    if m.is_finite() && (bottom - DVec4::W).abs().max_element() <= tol.angular {
        Ok(())
    } else {
        Err(FrameError::NotAffine)
    }
}

fn is_orthonormal(l: &DMat3, tol: &Tol) -> bool {
    let cols = [l.x_axis, l.y_axis, l.z_axis];
    cols.iter().all(|c| (c.length() - 1.0).abs() <= tol.angular) && columns_orthogonal(l, tol)
}

fn columns_orthogonal(l: &DMat3, tol: &Tol) -> bool {
    tol.perpendicular(l.x_axis, l.y_axis)
        && tol.perpendicular(l.y_axis, l.z_axis)
        && tol.perpendicular(l.z_axis, l.x_axis)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests;
