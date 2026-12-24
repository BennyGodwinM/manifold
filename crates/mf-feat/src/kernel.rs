//! The kernel's errors in the words of a user: what went wrong and what to
//! change. The kernel's own text travels along as the detail, so that nothing
//! is lost and an error of a kind unknown here still says something.
//!
//! The matches end in a catch-all on purpose: a variant added to the kernel
//! falls back to the generic message instead of failing to build.

use mf_diag::{msg, msg::Msg};
use mf_geom::GeomError;
use mf_math::FrameError;
use mf_ops::OpsError;
use mf_topo::TopoError;

fn with(key: &'static str, detail: String) -> Msg {
    msg!(key, detail = detail)
}

#[allow(unreachable_patterns)]
pub(crate) fn ops(error: &OpsError) -> Msg {
    match error {
        OpsError::InvalidInput { reason, .. } => with("feat.kernel.invalid_input", reason.clone()),
        OpsError::Unsupported { reason, .. } => with("feat.kernel.unsupported", reason.clone()),
        OpsError::EmptyResult { reason, .. } => with("feat.kernel.empty_result", reason.clone()),
        OpsError::Topology { source, .. } => topo(source),
        OpsError::Geometry { source, .. } => geom(source),
        other => with("feat.kernel.other", other.to_string()),
    }
}

#[allow(unreachable_patterns)]
pub(crate) fn topo(error: &TopoError) -> Msg {
    let key = match error {
        TopoError::Structure { .. } => "feat.kernel.broken",
        TopoError::Invalid(_) => "feat.kernel.unsound",
        TopoError::NotSimilarity => "feat.kernel.not_similarity",
        TopoError::NothingToMerge => "feat.kernel.nothing",
        TopoError::MixedKinds => "feat.kernel.mixed",
        TopoError::Geometry { source, .. } => return geom(source),
        TopoError::Integration(_) => "feat.kernel.integration",
        _ => "feat.kernel.other",
    };
    with(key, error.to_string())
}

#[allow(unreachable_patterns)]
pub(crate) fn geom(error: &GeomError) -> Msg {
    let key = match error {
        GeomError::InvalidDimension(_) => "feat.kernel.size",
        GeomError::InvalidVector(_) => "feat.kernel.direction",
        GeomError::InvalidNurbs(_) => "feat.kernel.curve",
        GeomError::EmptyRange
        | GeomError::UnboundedRange
        | GeomError::ParamOutOfRange(_)
        | GeomError::LengthOutOfRange(_) => "feat.kernel.range",
        GeomError::Degenerate(_) => "feat.kernel.degenerate",
        GeomError::NotRepresentable(_) | GeomError::Quad(_) | GeomError::Root(_) => {
            "feat.kernel.numeric"
        }
        GeomError::Undecided(_) => "feat.kernel.undecided",
        GeomError::Frame(_) => "feat.kernel.direction",
        _ => "feat.kernel.other",
    };
    with(key, error.to_string())
}

pub(crate) fn frame(error: &FrameError) -> Msg {
    with("feat.kernel.direction", error.to_string())
}
