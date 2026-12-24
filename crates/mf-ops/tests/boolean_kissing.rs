//! Random pairs built to be tangent: every answer is right or declined.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod boolean_common;

use std::collections::BTreeMap;
use std::f64::consts::PI;

use boolean_common::*;
use mf_math::{DQuat, DVec3, Frame};
use mf_ops::Cause;
use mf_ops::{BooleanOptions, OpsError, intersect, mass_properties, primitives, subtract, union};
use mf_topo::Body;

struct Rng(u64);

impl Rng {
    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        lo + (hi - lo) * ((z >> 11) as f64 / (1u64 << 53) as f64)
    }
}

/// What an operation must give, unless it declines.
#[derive(Clone, Copy)]
enum Want {
    Solid {
        volume: f64,
        area: f64,
    },
    Empty,
    /// Not manifold: only a refusal will do.
    Refusal,
}

struct Case {
    a: Body,
    b: Body,
    /// Union, intersection, `a - b` and `b - a`.
    want: [Want; 4],
}

const KINDS: [&str; 7] = [
    "spheres outside",
    "spheres inside",
    "sphere on a face",
    "sphere against a face inside",
    "cylinder on a face",
    "cylinder against a wall inside",
    "cylinder against a wall, poking out",
];

fn solid(volume: f64, area: f64) -> Want {
    Want::Solid { volume, area }
}

fn ball(r: f64) -> Want {
    solid(4.0 * PI * r * r * r / 3.0, 4.0 * PI * r * r)
}

fn rod(r: f64, h: f64) -> Want {
    solid(PI * r * r * h, 2.0 * PI * r * (r + h))
}

fn apart(a: Body, b: Body, va: Want, vb: Want) -> Case {
    let (Want::Solid { volume, area }, Want::Solid { volume: w, area: s }) = (va, vb) else {
        panic!("solids")
    };
    Case {
        a,
        b,
        want: [solid(volume + w, area + s), Want::Empty, va, vb],
    }
}

fn nested(a: Body, b: Body, va: Want, vb: Want) -> Case {
    Case {
        a,
        b,
        want: [va, vb, Want::Refusal, Want::Empty],
    }
}

fn case(kind: usize, rng: &mut Rng) -> Case {
    let t = tol();
    let q = DQuat::from_xyzw(
        rng.range(-1.0, 1.0),
        rng.range(-1.0, 1.0),
        rng.range(-1.0, 1.0),
        rng.range(-1.0, 1.0),
    )
    .normalize();
    let origin = DVec3::new(
        rng.range(-5.0, 5.0),
        rng.range(-5.0, 5.0),
        rng.range(-5.0, 5.0),
    );
    let x = (q * DVec3::X).normalize();
    let y0 = q * DVec3::Y;
    let y = (y0 - x * y0.dot(x)).normalize();
    let axes = [x, y, x.cross(y)];
    let world = |p: DVec3| origin + axes[0] * p.x + axes[1] * p.y + axes[2] * p.z;
    let frame = |o: DVec3, k: usize| Frame {
        origin: o,
        x: axes[(k + 1) % 3],
        y: axes[(k + 2) % 3],
        z: axes[k],
    };
    let sphere = |c: DVec3, r: f64| {
        // Turned a different way from its neighbour.
        primitives::sphere(frame(c, 1), r, &t).unwrap()
    };
    if kind < 2 {
        let r = rng.range(2.0, 4.0);
        let s = rng.range(0.5, 1.5);
        let d = DVec3::new(
            rng.range(-1.0, 1.0),
            rng.range(-1.0, 1.0),
            rng.range(-1.0, 1.0),
        )
        .normalize();
        let a = primitives::sphere(frame(origin, 2), r, &t).unwrap();
        return if kind == 0 {
            apart(a, sphere(origin + d * (r + s), s), ball(r), ball(s))
        } else {
            nested(a, sphere(origin + d * (r - s), s), ball(r), ball(s))
        };
    }
    let size = [
        rng.range(6.0, 10.0),
        rng.range(6.0, 10.0),
        rng.range(6.0, 10.0),
    ];
    let block = primitives::block(frame(origin, 2), size[0], size[1], size[2], &t).unwrap();
    let cube = solid(
        size[0] * size[1] * size[2],
        2.0 * (size[0] * size[1] + size[1] * size[2] + size[2] * size[0]),
    );
    // A face: normal along axis `k`, at the near or far side.
    let k = (rng.range(0.0, 3.0) as usize).min(2);
    let far = rng.range(0.0, 1.0) < 0.5;
    let (i, j) = ((k + 1) % 3, (k + 2) % 3);
    let out = if far { 1.0 } else { -1.0 };
    let at = |u: f64, v: f64, depth: f64| {
        let mut p = DVec3::ZERO;
        p[i] = u;
        p[j] = v;
        p[k] = if far { size[k] } else { 0.0 } + out * depth;
        world(p)
    };
    let r = rng.range(0.5, 2.0);
    let u = rng.range(r + 0.2, size[i] - r - 0.2);
    let v = rng.range(r + 0.2, size[j] - r - 0.2);
    match kind {
        2 => apart(block, sphere(at(u, v, r), r), cube, ball(r)),
        3 => nested(block, sphere(at(u, v, -r), r), cube, ball(r)),
        4 => {
            // Along axis `j`, possibly hanging over the ends.
            let h = rng.range(2.0, 10.0);
            let from = rng.range(-1.0, size[j] - 1.0);
            let c = primitives::cylinder(frame(at(u, from, r), j), r, h, &t).unwrap();
            apart(block, c, cube, rod(r, h))
        }
        5 => {
            let h = rng.range(1.0, size[j] - 0.4);
            let from = rng.range(0.2, size[j] - h - 0.2);
            let c = primitives::cylinder(frame(at(u, from, -r), j), r, h, &t).unwrap();
            nested(block, c, cube, rod(r, h))
        }
        _ => {
            // Along the face, from inside the block out through its side.
            let inside = rng.range(1.0, size[j] - 0.4);
            let beyond = rng.range(0.5, 4.0);
            let c = primitives::cylinder(
                frame(at(u, size[j] - inside, -r), j),
                r,
                inside + beyond,
                &t,
            )
            .unwrap();
            let (Want::Solid { volume, area }, over) = (cube, PI * r * r * beyond) else {
                panic!("solid")
            };
            Case {
                a: block,
                b: c,
                want: [
                    solid(volume + over, area + 2.0 * PI * r * beyond),
                    rod(r, inside),
                    Want::Refusal,
                    rod(r, beyond),
                ],
            }
        }
    }
}

#[test]
fn kissing_pairs_are_right_or_declined() {
    let t = tol();
    let opts = BooleanOptions::default();
    let pairs: u64 = std::env::var("MF_KISS_PAIRS")
        .ok()
        .and_then(|x| x.parse().ok())
        .unwrap_or(301);
    let mut wrong = Vec::new();
    let mut declined: BTreeMap<String, (usize, u64)> = BTreeMap::new();
    let mut counts = [[0usize; 3]; 7];
    for seed in 0..pairs {
        if std::env::var("SEED").is_ok_and(|s| s != seed.to_string()) {
            continue;
        }
        let kind = (seed % 7) as usize;
        let mut rng = Rng(seed);
        let Case { a, b, want } = case(kind, &mut rng);
        let got = [
            union(&a, &b, &t, &opts),
            intersect(&a, &b, &t, &opts),
            subtract(&a, &b, &t, &opts),
            subtract(&b, &a, &t, &opts),
        ];
        for (n, (g, w)) in got.iter().zip(want).enumerate() {
            let ok = match (g, w) {
                (Ok(body), Want::Solid { volume, area }) => {
                    assert!(body.check(&t).is_empty(), "seed {seed}");
                    let p = mass_properties(body, 1e-11).unwrap();
                    let close = (p.volume - volume).abs() <= 1e-8 * volume
                        && (p.area - area).abs() <= 1e-8 * area;
                    if !close {
                        wrong.push(format!(
                            "seed {seed} op {n}: volume {} for {volume}, area {} for {area}",
                            p.volume, p.area
                        ));
                    }
                    counts[kind][0] += 1;
                    continue;
                }
                (Err(OpsError::EmptyResult { .. }), Want::Empty) => {
                    counts[kind][0] += 1;
                    continue;
                }
                (Err(OpsError::EmptyResult { .. }), _) => false,
                (Err(e), _) => {
                    // The refusal of a zero wall is the right answer.
                    if matches!(w, Want::Refusal) && Cause::ops(e).code() == "ops.boolean.zero_wall"
                    {
                        counts[kind][1] += 1;
                    } else {
                        counts[kind][2] += 1;
                        let text = e.to_string().replace(|c: char| c.is_ascii_digit(), "#");
                        declined.entry(text).or_insert((0, seed)).0 += 1;
                    }
                    true
                }
                (Ok(_), _) => false,
            };
            if !ok {
                wrong.push(format!(
                    "seed {seed} op {n}: {:?}",
                    g.as_ref().map(|_| "a body")
                ));
            }
        }
    }
    println!("{pairs} pairs, 4 operations each: right, zero-wall refusals, other declines");
    for (name, c) in KINDS.iter().zip(counts) {
        println!("{name:38} {:4} {:4} {:4}", c[0], c[1], c[2]);
    }
    for (reason, (n, seed)) in declined {
        println!("{n:5} (seed {seed}) {reason}");
    }
    for w in wrong.iter().take(30) {
        println!("WRONG {w}");
    }
    assert!(wrong.is_empty(), "{} wrong answers", wrong.len());
}
