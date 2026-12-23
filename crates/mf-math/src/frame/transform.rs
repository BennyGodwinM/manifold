//! Affine placements.

use super::*;

/// Invertible affine transform with its inverse cached.
///
/// Serialised as the forward matrix only: 16 numbers, column by column. Loading
/// recomputes the inverse and refuses non-finite, projective or singular (to
/// rounding) matrices.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "DMat4", into = "DMat4")]
pub struct Transform {
    matrix: DMat4,
    inverse: DMat4,
}

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl From<Transform> for DMat4 {
    fn from(t: Transform) -> Self {
        t.matrix
    }
}

impl TryFrom<DMat4> for Transform {
    type Error = FrameError;

    /// Rejects non-affine matrices (the bottom row must be 0 0 0 1 to rounding)
    /// and those singular to rounding; no modelling tolerance is applied, so that
    /// any saved transform loads.
    fn try_from(m: DMat4) -> Result<Self, FrameError> {
        Self::from_mat4(m, &Tol::new(Tol::default().linear, ROUNDING_BOUND))
    }
}

impl Transform {
    /// The identity transform.
    pub const IDENTITY: Self = Self {
        matrix: DMat4::IDENTITY,
        inverse: DMat4::IDENTITY,
    };

    /// Wraps an affine matrix. It is singular when the determinant of its
    /// linear part, divided by the product of its column lengths, is not larger
    /// than `tol.angular`.
    pub fn from_mat4(mut m: DMat4, tol: &Tol) -> Result<Self, FrameError> {
        check_affine(&m, tol)?;
        m.x_axis.w = 0.0;
        m.y_axis.w = 0.0;
        m.z_axis.w = 0.0;
        m.w_axis.w = 1.0;
        let l = DMat3::from_mat4(m);
        let (Some(x), Some(y), Some(z)) = (
            unit_scaled(l.x_axis),
            unit_scaled(l.y_axis),
            unit_scaled(l.z_axis),
        ) else {
            return Err(FrameError::Singular);
        };
        if DMat3::from_cols(x, y, z).determinant().abs() <= tol.angular {
            return Err(FrameError::Singular);
        }
        let inv = l.inverse();
        let t = -(inv * m.w_axis.truncate());
        let inverse = DMat4::from_cols(
            inv.x_axis.extend(0.0),
            inv.y_axis.extend(0.0),
            inv.z_axis.extend(0.0),
            t.extend(1.0),
        );
        if !inverse.is_finite() {
            return Err(FrameError::Singular);
        }
        Ok(Self { matrix: m, inverse })
    }

    /// Translation by `v`.
    pub fn translation(v: DVec3) -> Self {
        Self {
            matrix: DMat4::from_translation(v),
            inverse: DMat4::from_translation(-v),
        }
    }

    /// Rotation by `angle` radians about the axis through the origin.
    pub fn rotation(axis: DVec3, angle: f64) -> Result<Self, FrameError> {
        let a = unit_scaled(axis).ok_or(FrameError::DegenerateDirection)?;
        let q = DQuat::from_axis_angle(a, angle);
        Ok(Self {
            matrix: DMat4::from_quat(q),
            inverse: DMat4::from_quat(q.conjugate()),
        })
    }

    /// Scaling about the origin. Every factor must be finite and non-zero.
    pub fn scale(factors: DVec3) -> Result<Self, FrameError> {
        let r = DVec3::ONE / factors;
        if !factors.is_finite() || !r.is_finite() || factors.abs().min_element() == 0.0 {
            return Err(FrameError::Singular);
        }
        Ok(Self {
            matrix: DMat4::from_scale(factors),
            inverse: DMat4::from_scale(r),
        })
    }

    /// The forward matrix.
    pub fn matrix(&self) -> DMat4 {
        self.matrix
    }

    /// The inverse matrix.
    pub fn inverse_matrix(&self) -> DMat4 {
        self.inverse
    }

    /// The inverse transform.
    pub fn inverse(&self) -> Self {
        Self {
            matrix: self.inverse,
            inverse: self.matrix,
        }
    }

    /// The transform that applies `self` first and `next` second.
    pub fn then(&self, next: &Self) -> Self {
        Self {
            matrix: next.matrix * self.matrix,
            inverse: self.inverse * next.inverse,
        }
    }

    /// Transforms a point.
    pub fn point(&self, p: DVec3) -> DVec3 {
        self.matrix.transform_point3(p)
    }

    /// Transforms a direction or displacement (no translation).
    pub fn vector(&self, v: DVec3) -> DVec3 {
        self.matrix.transform_vector3(v)
    }

    /// Transforms a surface normal (inverse transpose). Not re-normalised.
    pub fn normal(&self, n: DVec3) -> DVec3 {
        DMat3::from_mat4(self.inverse).transpose() * n
    }

    /// Whether the transform reverses handedness.
    pub fn is_mirror(&self) -> bool {
        DMat3::from_mat4(self.matrix).determinant() < 0.0
    }

    /// Whether the transform is a proper rigid motion (no scale, no mirror),
    /// within `tol.angular`.
    pub fn is_rigid(&self, tol: &Tol) -> bool {
        is_orthonormal(&DMat3::from_mat4(self.matrix), tol) && !self.is_mirror()
    }

    /// Whether all directions are scaled equally and angles are preserved
    /// (mirrors included), within `tol.angular` relative.
    pub fn is_uniform_scale(&self, tol: &Tol) -> bool {
        let l = DMat3::from_mat4(self.matrix);
        let s = l.x_axis.length();
        [l.y_axis, l.z_axis]
            .iter()
            .all(|c| (c.length() - s).abs() <= tol.angular * s)
            && columns_orthogonal(&l, tol)
    }
}

impl std::ops::Mul for Transform {
    type Output = Transform;

    /// Matrix order: `a * b` applies `b` first.
    fn mul(self, rhs: Transform) -> Transform {
        rhs.then(&self)
    }
}
