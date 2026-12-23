//! Where the copies of a pattern go.

use std::collections::BTreeSet;
use std::f64::consts::TAU;

use mf_doc::Value;
use mf_math::{DVec3, Tol, Transform};

/// One copy to make.
pub(super) struct Instance {
    /// Place in the pattern, from 1.
    pub(super) at: (u32, u32),
    pub(super) transform: Transform,
}

/// The places of a pattern of `counts`, without the original and the skipped
/// ones, in order of the second then the first index.
pub(super) fn places(
    counts: (i64, i64),
    original: (i64, i64),
    skip: &Value,
    max: usize,
) -> Result<Vec<(u32, u32)>, String> {
    let limit = i64::from(mf_topo::name::MAX_INSTANCE_INDEX);
    let count = |n: i64| {
        u32::try_from(n)
            .ok()
            .filter(|_| (1..=limit).contains(&n))
            .ok_or_else(|| format!("a number of instances must be 1 to {limit}, not {n}"))
    };
    let (n1, n2) = (count(counts.0)?, count(counts.1)?);
    let total = u64::from(n1) * u64::from(n2);
    if total > max as u64 {
        return Err(format!(
            "{total} instances are more than the {max} the settings allow"
        ));
    }
    for (row, n) in [(original.0, n1), (original.1, n2)] {
        if !(1..=i64::from(n)).contains(&row) {
            return Err(format!(
                "the row of the original ({row}) is outside the {n} instances"
            ));
        }
    }
    let mut left_out = BTreeSet::new();
    let Value::Data(list) = skip else {
        return Err("skip: expected a list of places".to_owned());
    };
    for pair in list.as_array().into_iter().flatten() {
        let at = |k: usize| pair.get(k).and_then(serde_json::Value::as_i64);
        let (Some(i), Some(j)) = (at(0), at(1)) else {
            return Err("skip: every place is [i, j]".to_owned());
        };
        if (i, j) == original {
            return Err(format!("the original at ({i}, {j}) cannot be skipped"));
        }
        left_out.insert((i, j));
    }
    Ok((1..=n2)
        .flat_map(|j| (1..=n1).map(move |i| (i, j)))
        .filter(|&(i, j)| {
            let place = (i64::from(i), i64::from(j));
            place != original && !left_out.contains(&place)
        })
        .collect())
}

/// Copies along two directions.
pub(super) fn rectangular(
    places: &[(u32, u32)],
    original: (i64, i64),
    first: DVec3,
    second: DVec3,
) -> Vec<Instance> {
    places
        .iter()
        .map(|&(i, j)| {
            let steps = |k: u32, o: i64| (i64::from(k) - o) as f64;
            Instance {
                at: (i, j),
                transform: Transform::translation(
                    first * steps(i, original.0) + second * steps(j, original.1),
                ),
            }
        })
        .collect()
}

/// The angle between neighbours of a circular pattern.
pub(super) fn angular_step(
    definition: &str,
    count: i64,
    spacing: f64,
    total: f64,
    tol: &Tol,
) -> Result<f64, String> {
    let gaps = (count - 1).max(0) as f64;
    let step = match definition {
        super::kinds::COMPLETE_CROWN => return Ok(TAU / count.max(1) as f64),
        super::kinds::TOTAL_ANGLE if count > 1 => total / gaps,
        super::kinds::TOTAL_ANGLE => 0.0,
        _ => spacing,
    };
    if count > 1 && step.abs() <= tol.angular {
        return Err("the angle between instances must not be zero".to_owned());
    }
    if gaps * step.abs() > TAU - tol.angular {
        return Err(
            "the instances pass a full turn and would fall on each other; use a complete crown"
                .to_owned(),
        );
    }
    Ok(step)
}

/// Copies round the axis through `point` along the unit vector `axis`. `radial`
/// is the step outwards from one circle to the next.
pub(super) fn circular(
    places: &[(u32, u32)],
    point: DVec3,
    axis: DVec3,
    step: f64,
    radial: DVec3,
) -> Result<Vec<Instance>, String> {
    places
        .iter()
        .map(|&(k, c)| {
            let turn =
                Transform::rotation(axis, step * f64::from(k - 1)).map_err(|e| e.to_string())?;
            let transform = Transform::translation(radial * f64::from(c - 1) - point)
                .then(&turn)
                .then(&Transform::translation(point));
            Ok(Instance {
                at: (k, c),
                transform,
            })
        })
        .collect()
}
