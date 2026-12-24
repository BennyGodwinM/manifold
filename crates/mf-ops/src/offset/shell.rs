//! A shell is the difference of two offsets of the body with the same
//! topology. Inward: the body less the body with its closed faces moved in and
//! its open faces pushed out. Outward: the body with its closed faces moved
//! out less the body with its open faces pushed out. Pushing the open faces of
//! the cutter past the other operand makes it cut through them.

use std::collections::BTreeMap;

use mf_topo::{Body, FaceId, FaceName, Origin, Role};

use super::{Cx, ShellDirection, rebuild, surfaces};
use crate::boolean::{BooleanOptions, subtract};
use crate::error::OpsError;

use crate::reason::{Cause, Reason};
use mf_geom::Mm;

/// The element of a wall grown from a face whose element it shares with a face
/// of another origin: the low half stays the outer face's element, the high
/// half tells the origins apart (and has its top bit set).
fn told_apart(outer: Origin) -> u64 {
    let role = match outer.role {
        Role::Primitive => 0,
        Role::StartCap => 1,
        Role::EndCap => 2,
        Role::Side => 3,
        Role::Blend => 4,
        Role::Other(k) => 0x1_0000 + u64::from(k),
    };
    // FNV-1a, which does not change between builds.
    let hash = [outer.feature, role, outer.element]
        .into_iter()
        .flat_map(u64::to_le_bytes)
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        });
    (hash | 1 << 63) & !0xFFFF_FFFF | outer.element & 0xFFFF_FFFF
}

/// The names with every closed face renamed as a new wall face; see
/// [`shell`](super::shell) for the scheme.
fn wall_names(cx: &Cx, body: &Body, open: &[bool]) -> Vec<Option<FaceName>> {
    // Of the faces of the body (open ones too, so that opening a face renames
    // nothing) that share an element and an instance, the origin that is first
    // by feature and role.
    let mut first: BTreeMap<(u64, u64), Origin> = BTreeMap::new();
    for o in body.face_ids().filter_map(|id| body.face(id)?.name) {
        let o = o.origin;
        let kept = first.entry((o.element, o.instance)).or_insert(o);
        *kept = (*kept).min(o);
    }
    body.face_ids()
        .zip(open)
        .map(|(id, &open)| {
            let name = body.face(id)?.name;
            if open {
                return name;
            }
            let Some(FaceName { origin: outer, .. }) = name else {
                return Some(FaceName::new(cx.opts.feature, Role::SHELL, u64::from(id.0)));
            };
            let plain = first.get(&(outer.element, outer.instance)) == Some(&outer);
            let element = if plain {
                outer.element
            } else {
                told_apart(outer)
            };
            let mut wall = FaceName::new(cx.opts.feature, Role::SHELL, element);
            wall.origin.instance = outer.instance;
            Some(wall)
        })
        .collect()
}

pub(super) fn run(cx: &Cx, body: &Body, open: &[FaceId], thickness: f64) -> Result<Body, OpsError> {
    let positive = |t: f64| {
        cx.thickness(t)?;
        if t > 0.0 {
            Ok(())
        } else {
            Err(cx.invalid(Reason::ThicknessNotPositive { thickness: Mm(t) }))
        }
    };
    positive(thickness)?;
    let n = body.face_ids().len();
    let mut is_open = vec![false; n];
    for &id in open {
        cx.known(body, id)?;
        is_open[id.0 as usize] = true;
    }
    if is_open.iter().all(|&o| o) {
        return Err(cx.invalid(Reason::AllFacesOpen));
    }
    let mut wall = vec![thickness; n];
    for &(id, t) in &cx.opts.overrides {
        cx.known(body, id)?;
        positive(t)?;
        if is_open[id.0 as usize] {
            return Err(cx.invalid(Reason::OpenFaceThickness { face: id.0 }));
        }
        wall[id.0 as usize] = t;
    }
    let out = cx.opts.direction == ShellDirection::Outward;
    // Closed faces of the cutter move in for an inward shell; open faces move
    // out so that it cuts through them.
    let cut: Vec<f64> = (0..n)
        .map(|i| match (is_open[i], out) {
            (true, _) => thickness,
            (false, true) => 0.0,
            (false, false) => -wall[i],
        })
        .collect();
    let cut_surfaces = surfaces::offset(cx, body, &cut)?;
    let names = wall_names(cx, body, &is_open);
    let (keep, cutter) = if out {
        let grow: Vec<f64> = (0..n)
            .map(|i| if is_open[i] { 0.0 } else { wall[i] })
            .collect();
        let grown = surfaces::offset(cx, body, &grow)?;
        let keep = rebuild::run(cx, body, &grown, Some(&names))?;
        (keep, rebuild::run(cx, body, &cut_surfaces, None)?)
    } else {
        let cutter = rebuild::run(cx, body, &cut_surfaces, Some(&names))?;
        (body.clone(), cutter)
    };
    let opts = BooleanOptions {
        solve: cx.opts.solve,
        full_check: cx.opts.full_check,
        ..BooleanOptions::default()
    };
    let result = subtract(&keep, &cutter, cx.tol, &opts).map_err(|e| {
        cx.invalid(Reason::WallNotCut {
            cause: Cause::ops(&e),
        })
    })?;
    let defects = if result.is_checked(cx.tol) && !cx.opts.full_check {
        Vec::new()
    } else {
        result.check(cx.tol)
    };
    match defects.first() {
        None => Ok(result),
        Some(d) => Err(cx.invalid(Reason::ShellInvalidResult {
            cause: Cause::defect(Some(d)),
        })),
    }
}
