//! The modelling range: the box around the origin inside which geometry may
//! lie. What reaches outside it is an error on its node, found before the
//! kernel is asked to do anything with it, so that an absurd size answers at
//! once instead of being computed for minutes. The smallest feature size is
//! the document tolerance, which the kernel enforces.

use mf_diag::msg;
use mf_diag::msg::{Arg, Msg};
use mf_doc::{Node, Value};
use mf_math::Aabb3;

use crate::registry::FeatureOutput;
use crate::sketch::read_sketch;

/// Default half extent of the modelling range (mm).
pub const DEFAULT_MODELLING_RANGE: f64 = 1e6;

fn refuse(what: impl Into<Arg>, value: f64, range: f64) -> Result<(), Msg> {
    if value.abs() <= range {
        return Ok(());
    }
    Err(msg!(
        "feat.error.out_of_range",
        what = what,
        value = Arg::Length(value),
        range = Arg::Length(range)
    ))
}

/// The greatest magnitude of a list of numbers.
fn most(values: impl IntoIterator<Item = f64>) -> f64 {
    values.into_iter().fold(0.0, |m, v| {
        m.max(if v.is_nan() { f64::INFINITY } else { v.abs() })
    })
}

/// Checks every length, position and sketch a node holds.
pub(crate) fn check_node(node: &Node, range: f64) -> Result<(), Msg> {
    for (name, param) in node.params.iter() {
        let reach = match &param.value {
            Value::Length(v) => v.abs(),
            Value::Point(p) => most(p.iter().copied()),
            Value::Points2(points) => most(points.iter().flatten().copied()),
            // The translation of a placement.
            Value::Transform(m) => most([m[12], m[13], m[14]]),
            // A damaged sketch is reported by its evaluator.
            value @ Value::Data(_) => read_sketch(value).map_or(0.0, |s| s.extent()),
            _ => continue,
        };
        refuse(name, reach, range)?;
    }
    // A pattern reaches as far as all its spacings together.
    for axis in ["1", "2"] {
        let count = node.params.value(&format!("instances_{axis}"));
        let spacing = node.params.value(&format!("spacing_{axis}"));
        if let (Some(Value::Int(n)), Some(Value::Length(s))) = (count, spacing) {
            let span = s.abs() * (n.saturating_sub(1).max(0) as f64);
            // The range is a half extent: from one end to the other is twice it.
            refuse(format!("spacing_{axis}"), span / 2.0, range)?;
        }
    }
    Ok(())
}

/// Checks that what a node produced lies inside the range.
pub(crate) fn check_output(output: &FeatureOutput, range: f64) -> Result<(), Msg> {
    match output {
        FeatureOutput::Solid(body) => {
            let b: Aabb3 = body.bounding_box();
            let reach = most([b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z]);
            refuse(msg!("feat.range.solid"), reach, range)
        }
        FeatureOutput::Sketch(s) => refuse(msg!("feat.range.sketch"), s.sketch.extent(), range),
        FeatureOutput::Frame(f) => {
            refuse(msg!("feat.range.plane"), most(f.origin.to_array()), range)
        }
        FeatureOutput::None => Ok(()),
    }
}

/// About how many bytes a result holds.
pub(crate) fn weight(output: &FeatureOutput) -> usize {
    match output {
        FeatureOutput::Solid(body) => {
            let d = body.data();
            d.faces.len() * 512
                + d.edges.len() * 512
                + d.coedges.len() * 256
                + d.loops.len() * 64
                + d.vertices.len() * 64
        }
        FeatureOutput::Sketch(s) => {
            s.sketch.entities().count() * 256 + s.sketch.constraints().count() * 128
        }
        FeatureOutput::Frame(_) | FeatureOutput::None => 128,
    }
}
