use mf_diag::msg::{Arg, NumberFormat};
use mf_geom::reason::Value;
use mf_ops::{Blends, Face, OpsError, Quantity};

use super::{keyed, ops};

/// Words of the kernel's inside that no user should read.
const JARGON: [&str; 4] = ["coedge", "pcurve", "-0", "sense"];

/// Every reason of the three kernel crates, with sample values.
fn every_reason() -> Vec<(&'static str, Vec<(&'static str, Value)>)> {
    macro_rules! all {
        ($($t:ty),*) => {{
            let mut out = Vec::new();
            $( out.extend(<$t>::samples().iter().map(|r| (r.code(), r.args()))); )*
            out
        }};
    }
    all!(
        mf_geom::Reason,
        mf_topo::Reason,
        mf_ops::Reason,
        Face,
        Quantity,
        Blends
    )
}

#[test]
fn every_kernel_reason_has_words() {
    let all = every_reason();
    let mut codes = std::collections::BTreeSet::new();
    let mut faults = Vec::new();
    for (code, args) in all {
        assert!(codes.insert(code), "{code} is used twice");
        let message = keyed(code, args);
        let text = message.render(&NumberFormat::default());
        if !message.known() {
            faults.push(format!("{code}: no words"));
        } else if text.contains('{') || text.contains('}') {
            faults.push(format!("{code}: a value is missing: {text}"));
        } else if let Some(word) = JARGON.iter().find(|w| text.contains(**w)) {
            faults.push(format!("{code}: says '{word}': {text}"));
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// The kinds of kernel error that carry no reason have words too.
#[test]
fn errors_without_a_reason_have_words() {
    for code in [
        "geom.empty_range",
        "geom.unbounded_range",
        "geom.param_out_of_range",
        "geom.length_out_of_range",
        "geom.frame",
        "geom.numeric",
        "topo.invalid",
        "topo.not_similarity",
        "topo.nothing_to_merge",
        "topo.mixed_kinds",
        "topo.integration",
    ] {
        let message = mf_diag::msg::Msg::new(code)
            .arg("value", Arg::Number(1.5))
            .arg("length", Arg::Length(1.5))
            .arg("count", Arg::Int(2));
        assert!(message.known(), "{code}");
    }
}

#[test]
fn a_wrapped_reason_reports_the_inner_code() {
    let error = OpsError::InvalidInput {
        operation: "fillet",
        reason: mf_ops::Reason::TooLarge {
            cause: mf_ops::Reason::NoCornerSphere.into(),
        },
    };
    let message = ops(&error);
    assert_eq!(message.code(), "ops.blend.no_corner_sphere");
    assert_eq!(message.key(), "ops.blend.too_large");
}

#[test]
fn messages_read_as_a_user_sees_them() {
    let error = OpsError::InvalidInput {
        operation: "extrude",
        reason: mf_ops::Reason::NoDepth {
            start: mf_geom::Mm(-0.0),
            end: mf_geom::Mm(1e-9),
        },
    };
    let text = ops(&error).to_string();
    assert!(!text.contains("-0"), "{text}");
}
