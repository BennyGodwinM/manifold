//! Dress-up operations that move faces: thickness ([`offset_faces`]), shell
//! ([`shell`]) and draft ([`draft_faces`]).
//!
//! All three rest on one step: some faces get a new surface, the topology is
//! kept, and every vertex, edge and parameter-space curve is found again from
//! the surfaces that meet there. A vertex is the common point of its faces'
//! surfaces (Gauss-Newton), an edge the line or circle through its vertices if
//! it lies on both surfaces, otherwise an arc of their intersection. Sharp
//! edges stay sharp (mitred offsets). Faces joined tangentially stay joined
//! only if they are moved consistently, otherwise the operation is refused.
//!
//! # Refused results
//!
//! * a radius that would not stay positive (offset beyond a concave radius);
//! * an edge that would shrink to nothing or turn round, or a vertex whose
//!   faces no longer meet (a face would vanish or need new neighbours);
//! * anything [`Body::check`] reports;
//! * two faces crossing inside both their trimmed regions (sampled along the
//!   intersection of every pair with overlapping boxes).
//!
//! An operation returns a body that passes [`Body::check`] or an error.

mod edges;
mod interfere;
mod pcurve;
mod rebuild;
mod shell;
mod solve;
mod surfaces;

use mf_geom::{SolveOptions, Surface};
use mf_math::{DVec3, Tol};
use mf_topo::{Body, BodyKind, FaceId};

use crate::error::OpsError;

pub use mf_geom::Plane as NeutralPlane;

/// Side of the original boundary a shell's wall grows on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShellDirection {
    /// The original is the outside; the wall lies within it.
    #[default]
    Inward,
    /// The original is the cavity; the wall is added round it.
    Outward,
}

/// Limits and switches of the offset operations.
#[derive(Debug, Clone, PartialEq)]
pub struct OffsetOptions {
    /// Feature id written into the names of new faces (shell walls).
    pub feature: u64,
    /// Which way a shell's wall grows. Inward by default.
    pub direction: ShellDirection,
    /// Wall thickness of single faces in a shell, replacing the common one.
    pub overrides: Vec<(FaceId, f64)>,
    /// Effort of the intersection searches.
    pub solve: SolveOptions,
    /// Most faces the input body may have.
    pub max_faces: usize,
    /// Check every face of the result, not only those the operation made or
    /// changed. Off by default; the result is the same either way.
    pub full_check: bool,
}

impl Default for OffsetOptions {
    fn default() -> Self {
        Self {
            feature: 0,
            direction: ShellDirection::Inward,
            overrides: Vec::new(),
            solve: SolveOptions::default(),
            max_faces: 5_000,
            full_check: false,
        }
    }
}

/// The context every stage works in.
pub(crate) struct Cx<'a> {
    pub op: &'static str,
    pub tol: &'a Tol,
    pub opts: &'a OffsetOptions,
}

impl Cx<'_> {
    pub fn invalid(&self, reason: impl Into<String>) -> OpsError {
        OpsError::InvalidInput {
            operation: self.op,
            reason: reason.into(),
        }
    }

    pub fn unsupported(&self, reason: impl Into<String>) -> OpsError {
        OpsError::Unsupported {
            operation: self.op,
            reason: reason.into(),
        }
    }

    pub fn geometry(&self, source: mf_geom::GeomError) -> OpsError {
        OpsError::Geometry {
            operation: self.op,
            source,
        }
    }

    /// Angle below which directions count as parallel.
    pub fn angle(&self) -> f64 {
        self.tol.angular.max(self.tol.linear)
    }

    fn check_input(&self, body: &Body) -> Result<(), OpsError> {
        if !(self.tol.linear > 0.0 && self.tol.angular > 0.0) {
            return Err(self.invalid("tolerances must be positive"));
        }
        if body.kind() != BodyKind::Solid {
            return Err(self.invalid("the body must be a solid"));
        }
        if body.face_ids().len() > self.opts.max_faces {
            return Err(self.invalid("too many faces for the face limit"));
        }
        Ok(())
    }

    fn known(&self, body: &Body, id: FaceId) -> Result<(), OpsError> {
        match body.face(id) {
            Some(_) => Ok(()),
            None => Err(self.invalid(format!("face {id} is not a face of the body"))),
        }
    }

    /// A length that must be usable as a thickness, of either sign.
    fn thickness(&self, d: f64) -> Result<(), OpsError> {
        if d.is_finite() && d.abs() > self.tol.linear {
            Ok(())
        } else {
            Err(self.invalid(format!("the thickness must not be zero, got {d}")))
        }
    }
}

/// Moves each listed face along its outward normal by its distance (positive
/// adds material), extending or cutting back the neighbouring faces.
///
/// Planes move, cylinder and sphere radii change, a cone's apex moves and a
/// torus changes its minor radius; other surfaces are refused.
pub fn offset_faces(
    body: &Body,
    faces: &[(FaceId, f64)],
    tol: &Tol,
    opts: &OffsetOptions,
) -> Result<Body, OpsError> {
    let cx = Cx {
        op: "thickness",
        tol,
        opts,
    };
    cx.check_input(body)?;
    if faces.is_empty() {
        return Err(cx.invalid("no face was given"));
    }
    let mut distance = vec![0.0; body.face_ids().len()];
    for &(id, d) in faces {
        cx.known(body, id)?;
        cx.thickness(d)?;
        if distance[id.0 as usize] != 0.0 {
            return Err(cx.invalid(format!("face {id} is listed twice")));
        }
        distance[id.0 as usize] = d;
    }
    let new = surfaces::offset(&cx, body, &distance)?;
    rebuild::run(&cx, body, &new, None)
}

/// Hollows a solid into a wall of the given thickness, leaving the faces in
/// `open` out. With no open face the result is a closed hollow body: an outer
/// shell and a void shell per lump.
///
/// # Names
///
/// The faces the wall grows (the inner ones, or the outer ones for
/// [`ShellDirection::Outward`]) are named with [`OffsetOptions::feature`],
/// [`Role::SHELL`](mf_topo::Role::SHELL), the instance marker of the face they
/// are offset from, and an element made from that face's origin:
///
/// * its element, where no face of the body with the same element and instance
///   comes first by `(feature, role)`;
/// * otherwise a number with that element in its low half and a mark of the
///   whole origin in its high half.
///
/// So wall names are told apart by feature, role, element and copy, not by
/// piece numbers; they do not depend on the thicknesses or the open faces, and
/// a later feature (a higher id) renames none of them. A stored name with the
/// plain element still finds, as `Moved`, the walls that have it in their low
/// half. All other faces keep their names.
pub fn shell(
    body: &Body,
    open: &[FaceId],
    thickness: f64,
    tol: &Tol,
    opts: &OffsetOptions,
) -> Result<Body, OpsError> {
    let cx = Cx {
        op: "shell",
        tol,
        opts,
    };
    cx.check_input(body)?;
    shell::run(&cx, body, open, thickness)
}

/// Tilts faces so that they make `angle` (radians) with the pulling direction
/// `pull`, turning each about its neutral line, the intersection with
/// `neutral`.
///
/// # Sign
///
/// The outward normal of a drafted face becomes
/// `cos(angle) h + sin(angle) pull`, where `h` is its direction square to
/// `pull`. So a positive angle leans the face's normal towards `pull`: on the
/// `pull` side of the neutral plane material is removed (an outside face moves
/// inwards, a hole widens) and on the other side it is added. A negative
/// angle does the opposite.
///
/// Planar faces are turned; cylinders whose axis is the pulling direction
/// (with a neutral plane square to it) become cones through their neutral
/// circle. Faces parallel to the neutral plane, and faces tangent to an
/// undrafted neighbour, are refused.
pub fn draft_faces(
    body: &Body,
    faces: &[FaceId],
    pull: DVec3,
    neutral: NeutralPlane,
    angle: f64,
    tol: &Tol,
    opts: &OffsetOptions,
) -> Result<Body, OpsError> {
    let cx = Cx {
        op: "draft",
        tol,
        opts,
    };
    cx.check_input(body)?;
    if faces.is_empty() {
        return Err(cx.invalid("no face was given"));
    }
    if !(angle.is_finite() && angle.abs() < std::f64::consts::FRAC_PI_2 - cx.angle()) {
        return Err(cx.invalid(format!(
            "the draft angle must be below a right angle, got {angle} rad"
        )));
    }
    let Some(pull) = pull.try_normalize().filter(|p| p.is_finite()) else {
        return Err(cx.invalid("the pulling direction is zero or not finite"));
    };
    let mut chosen = vec![false; body.face_ids().len()];
    for &id in faces {
        cx.known(body, id)?;
        chosen[id.0 as usize] = true;
    }
    let new: Vec<Surface> = surfaces::draft(&cx, body, &chosen, pull, &neutral, angle)?;
    rebuild::run(&cx, body, &new, None)
}
