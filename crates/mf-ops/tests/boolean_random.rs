//! Random pairs of primitives: the three operations must agree with each other.
//!
//! `MF_BOOL_PAIRS` sets the number of pairs: 100 by default to keep the test
//! run short. The acceptance run uses 2000.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod boolean_common;

use std::collections::BTreeMap;

use boolean_common::*;
use mf_math::{DQuat, DVec2, DVec3, Frame};
use mf_ops::{BooleanOptions, OpsError, intersect, mass_properties, primitives, subtract, union};
use mf_topo::Body;

/// A small deterministic generator (splitmix64).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * ((self.next() >> 11) as f64 / (1u64 << 53) as f64)
    }
}

const KINDS: [&str; 6] = ["block", "cylinder", "cone", "sphere", "torus", "prism"];

fn shape(rng: &mut Rng) -> (usize, Body) {
    let t = tol();
    let q = DQuat::from_xyzw(
        rng.range(-1.0, 1.0),
        rng.range(-1.0, 1.0),
        rng.range(-1.0, 1.0),
        rng.range(-1.0, 1.0),
    )
    .normalize();
    let x = (q * DVec3::X).normalize();
    let y0 = q * DVec3::Y;
    let y = (y0 - x * y0.dot(x)).normalize();
    let z = x.cross(y);
    let kind = (rng.next() % 6) as usize;
    let a = rng.range(2.0, 6.0);
    let b = rng.range(2.0, 6.0);
    let c = rng.range(2.0, 6.0);
    // Placed so that the middles of two shapes are near each other.
    let centre = DVec3::new(
        rng.range(-2.5, 2.5),
        rng.range(-2.5, 2.5),
        rng.range(-2.5, 2.5),
    );
    let middle = match kind {
        0 => x * (a / 2.0) + y * (b / 2.0) + z * (c / 2.0),
        1 | 2 => z * (c / 2.0),
        5 => x * (a / 2.0) + y * (b / 2.0) + z * (c / 2.0),
        _ => DVec3::ZERO,
    };
    let f = Frame {
        origin: centre - middle,
        x,
        y,
        z,
    };
    let body = match kind {
        0 => primitives::block(f, a, b, c, &t),
        1 => primitives::cylinder(f, a / 2.0, c, &t),
        2 => primitives::cone(f, a / 2.0, if b > 4.0 { 0.0 } else { b / 4.0 }, c, &t),
        3 => primitives::sphere(f, a / 2.0 + 0.5, &t),
        4 => primitives::torus(f, a / 2.0 + 1.0, b / 8.0, &t),
        _ => {
            let p = [
                DVec2::ZERO,
                DVec2::new(a, 0.0),
                DVec2::new(a * 0.8, b * 0.7),
                DVec2::new(a * 0.3, b),
                DVec2::new(-0.5, b * 0.5),
            ];
            primitives::prism(f, &p, c, &t)
        }
    };
    (kind, body.unwrap())
}

/// The reason without the numbers that differ from case to case.
fn class(e: &OpsError) -> String {
    let text = e.to_string();
    let text = text.split_once(": ").map_or(text.as_str(), |x| x.1);
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii_digit() {
            if !out.ends_with('#') {
                out.push('#');
            }
        } else {
            out.push(c);
        }
    }
    out.chars().take(160).collect()
}

/// What one pair did.
#[derive(Default)]
struct Outcome {
    reason: Option<String>,
    wrong: Option<String>,
    crossing: bool,
    worst: f64,
}

fn one(seed: u64) -> Outcome {
    let t = tol();
    let opts = BooleanOptions::default();
    let mut out = Outcome::default();
    let mut rng = Rng(seed);
    let (ka, a) = shape(&mut rng);
    let (kb, b) = shape(&mut rng);
    let a = a.with_feature(1);
    let b = b.with_feature(2);
    let ops = || {
        [
            union(&a, &b, &t, &opts),
            intersect(&a, &b, &t, &opts),
            subtract(&a, &b, &t, &opts),
            union(&b, &a, &t, &opts),
            intersect(&b, &a, &t, &opts),
        ]
    };
    let results = ops();
    // Bodies apart have an empty intersection, which is an answer.
    let empty = matches!(results[1], Err(OpsError::EmptyResult { .. }));
    for r in &results {
        match r {
            Ok(body) => assert!(body.check(&t).is_empty(), "seed {seed}"),
            Err(OpsError::EmptyResult { .. }) => {}
            Err(e) => {
                out.reason = Some(class(e));
                return out;
            }
        }
    }
    let measure = |r: &Result<Body, OpsError>| match r {
        Ok(body) => {
            let p = mass_properties(body, 1e-10).unwrap();
            (p.volume, p.area, body.face_ids().len())
        }
        Err(_) => (0.0, 0.0, 0),
    };
    let m = results.each_ref().map(measure);
    let va = mass_properties(&a, 1e-10).unwrap().volume;
    let vb = mass_properties(&b, 1e-10).unwrap().volume;
    let scale = va + vb;
    let residuals = [
        (m[0].0 + m[1].0 - va - vb).abs() / scale,
        (m[2].0 - (va - m[1].0)).abs() / scale,
        (m[0].0 - m[3].0).abs() / scale,
        (m[1].0 - m[4].0).abs() / scale,
        (m[0].1 - m[3].1).abs() / m[0].1,
        (m[1].1 - m[4].1).abs() / m[1].1.max(1.0),
    ];
    let off = residuals.iter().copied().fold(0.0, f64::max);
    let faces = m[0].2 == m[3].2 && m[1].2 == m[4].2;
    if !(off <= 1e-8 && faces) {
        let what = (seed, KINDS[ka], KINDS[kb], residuals, faces);
        out.wrong = Some(format!("{what:?}"));
        return out;
    }
    out.worst = off;
    assert_eq!(results, ops(), "seed {seed}: a repeated run differs");
    out.crossing = !empty && m[1].0 > 1e-9 && m[1].0 < va.min(vb) - 1e-6;
    out
}

#[test]
fn operations_agree_on_random_pairs() {
    let pairs: u64 = std::env::var("MF_BOOL_PAIRS")
        .ok()
        .and_then(|x| x.parse().ok())
        .unwrap_or(100);
    // The pairs are independent: share them out over the cores.
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()) as u64;
    let mut outcomes: Vec<(u64, Outcome)> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..threads)
            .map(|k| {
                s.spawn(move || {
                    (k..pairs)
                        .step_by(threads as usize)
                        .map(|seed| (seed, one(seed)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap())
            .collect()
    });
    outcomes.sort_by_key(|x| x.0);
    let mut reasons: BTreeMap<String, (usize, u64)> = BTreeMap::new();
    let mut wrong = Vec::new();
    let (mut good, mut crossing) = (0, 0);
    let mut worst: f64 = 0.0;
    for (seed, o) in outcomes {
        if let Some(r) = o.reason {
            reasons.entry(r).or_insert((0, seed)).0 += 1;
        } else if let Some(w) = o.wrong {
            wrong.push(w);
        } else {
            good += 1;
            crossing += usize::from(o.crossing);
            worst = worst.max(o.worst);
        }
    }
    println!("{good} of {pairs} pairs succeeded ({crossing} with crossing boundaries)");
    println!("worst residual {worst:e}");
    let mut list: Vec<_> = reasons.into_iter().collect();
    list.sort_by(|a, b| b.1.0.cmp(&a.1.0).then(a.0.cmp(&b.0)));
    for (reason, (n, seed)) in list {
        println!("{n:5} (seed {seed}) {reason}");
    }
    for w in wrong.iter().take(30) {
        println!("WRONG {w:?}");
    }
    assert!(wrong.is_empty(), "{} pairs gave wrong results", wrong.len());
}
