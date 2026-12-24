//! The short cuts of an operation (faces carried over from the operands are
//! not checked or integrated again) must not show: with `full_check` the same
//! bodies and the same refusals come out, and every body passes the whole
//! check.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

use mf_math::{DQuat, DVec3, Frame, Tol};
use mf_ops::{
    BlendOptions, BooleanOptions, ChamferSpec, OffsetOptions, OpsError, chamfer_edges,
    fillet_edges, intersect, mass_properties, primitives, shell, subtract, union,
};
use mf_topo::name::instance_marker;
use mf_topo::{Body, NameIndex};
use rayon::prelude::*;

/// Counts for an ordinary run; `MF_INC_PAIRS`, `MF_INC_CHAINS` and
/// `MF_INC_STEPS` set others (chains then take between that many steps and
/// three times as many).
const PAIRS: u64 = 500;
const CHAINS: u64 = 200;
const STEPS: u64 = 7;

fn setting(name: &str, otherwise: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(otherwise)
}

/// How often the booleans went each way, by the reason for going whole.
static ROUTES: Mutex<BTreeMap<&'static str, u64>> = Mutex::new(BTreeMap::new());

fn routed() {
    let way = mf_ops::route::last().unwrap_or("local");
    *ROUTES.lock().unwrap().entry(way).or_default() += 1;
}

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

    fn pick(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * ((self.next() >> 11) as f64 / (1u64 << 53) as f64)
    }
}

fn tol() -> Tol {
    Tol::default()
}

fn upright(x: f64, y: f64, z: f64) -> Frame {
    Frame {
        origin: DVec3::new(x, y, z),
        x: DVec3::X,
        y: DVec3::Y,
        z: DVec3::Z,
    }
}

/// A primitive turned any way, near the origin of `at`.
fn shape(rng: &mut Rng, at: DVec3) -> Body {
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
    let offset = DVec3::new(
        rng.range(-2.0, 2.0),
        rng.range(-2.0, 2.0),
        rng.range(-2.0, 2.0),
    );
    let f = Frame {
        origin: at + offset,
        x,
        y,
        z: x.cross(y),
    };
    let (a, b) = (rng.range(2.0, 6.0), rng.range(2.0, 6.0));
    match rng.pick(5) {
        0 => primitives::block(f, a, b, a, &t),
        1 => primitives::cylinder(f, a / 2.0, b, &t),
        2 => primitives::cone(f, a / 2.0, b / 4.0, a, &t),
        3 => primitives::sphere(f, a / 2.0 + 0.5, &t),
        _ => primitives::torus(f, a / 2.0 + 1.0, b / 8.0, &t),
    }
    .unwrap()
}

/// Where two bodies first differ.
fn first_difference(a: &Body, b: &Body) -> String {
    fn list<T: PartialEq + std::fmt::Debug>(name: &str, a: &[T], b: &[T]) -> Option<String> {
        let at = a.iter().zip(b).position(|(x, y)| x != y);
        match at {
            Some(i) => Some(format!("{name}[{i}] {:?} against {:?}", a[i], b[i])),
            None => {
                (a.len() != b.len()).then(|| format!("{name}: {} against {}", a.len(), b.len()))
            }
        }
    }
    let (x, y) = (a.data(), b.data());
    list("vertex", &x.vertices, &y.vertices)
        .or_else(|| list("edge", &x.edges, &y.edges))
        .or_else(|| list("face", &x.faces, &y.faces))
        .or_else(|| list("loop", &x.loops, &y.loops))
        .or_else(|| list("coedge", &x.coedges, &y.coedges))
        .unwrap_or_else(|| "in the shells".into())
}

/// Both paths must say the same: the same body in every part (geometry, ids,
/// names), or the same refusal.
fn same(what: &str, fast: Result<Body, OpsError>, full: Result<Body, OpsError>) -> Option<Body> {
    match (fast, full) {
        (Ok(a), Ok(b)) => {
            if a != b {
                panic!("{what}: {}", first_difference(&a, &b));
            }
            assert_eq!(a.face_ids().len(), b.face_ids().len(), "{what}");
            let defects = a.check(&tol());
            assert!(defects.is_empty(), "{what}: {defects:?}");
            let volume = |x: &Body| mass_properties(x, 1e-9).map(|p| p.volume);
            if let (Ok(v), Ok(w)) = (volume(&a), volume(&b)) {
                assert!((v - w).abs() <= 1e-12 * w.abs(), "{what}: {v} {w}");
                // The volume summed from what is kept per face agrees.
                if let Some(s) = a.summed_volume() {
                    assert!((s - w).abs() <= 1e-5 * w.abs(), "{what}: {s} {w}");
                }
            }
            Some(a)
        }
        (Err(a), Err(b)) => {
            assert_eq!(a.to_string(), b.to_string(), "{what}");
            None
        }
        (a, b) => panic!(
            "{what}: the paths differ: {:?} against {:?}",
            a.map(|_| "a body"),
            b.map(|_| "a body")
        ),
    }
}

/// Names asked for one at a time are those of the whole index.
fn names_agree(body: &Body) {
    let index = NameIndex::new(body, &tol());
    let step = 1 + body.edge_ids().len() / 40;
    for e in body.edge_ids().step_by(step) {
        assert_eq!(
            body.edge_name(e, &tol()),
            index.name_of_edge(e).cloned(),
            "{e}"
        );
    }
    let step = 1 + body.vertex_ids().len() / 40;
    for v in body.vertex_ids().step_by(step) {
        assert_eq!(
            body.vertex_name(v, &tol()),
            index.name_of_vertex(v).cloned(),
            "{v}"
        );
    }
}

fn boolean(full_check: bool, merge_faces: bool) -> BooleanOptions {
    BooleanOptions {
        full_check,
        merge_faces,
        ..BooleanOptions::default()
    }
}

fn pair(seed: u64) {
    let mut rng = Rng(seed);
    let a = shape(&mut rng, DVec3::ZERO).with_feature(1);
    let b = shape(&mut rng, DVec3::ZERO).with_feature(2);
    for (n, op) in [union, subtract, intersect].into_iter().enumerate() {
        let run = |full| {
            let out = op(&a, &b, &tol(), &boolean(full, seed.is_multiple_of(2)));
            if !full {
                routed();
            }
            out
        };
        same(&format!("pair {seed} op {n}"), run(false), run(true));
    }
}

/// Plates with many features, made once.
fn plates() -> &'static [Body] {
    static PLATES: OnceLock<Vec<Body>> = OnceLock::new();
    PLATES.get_or_init(|| {
        let t = tol();
        (0..6u64)
            .map(|k| {
                let mut plate =
                    primitives::block(upright(0.0, 0.0, 0.0), 60.0, 60.0, 10.0, &t).unwrap();
                for i in 0..36u64 {
                    let (x, y) = (10.0 * (i % 6) as f64, 10.0 * (i / 6) as f64);
                    let tool = match (i + k) % 4 {
                        0 => primitives::cylinder(upright(x + 5.0, y + 5.0, -1.0), 3.0, 12.0, &t),
                        1 => primitives::block(upright(x + 2.0, y + 2.0, 10.0), 6.0, 6.0, 4.0, &t),
                        2 => primitives::block(upright(x + 2.0, y + 2.0, 6.0), 6.0, 6.0, 8.0, &t),
                        _ => primitives::cylinder(upright(x + 5.0, y + 5.0, 8.0), 3.0, 6.0, &t),
                    }
                    .unwrap()
                    .with_feature(i + 1);
                    let op = if (i + k) % 4 % 2 == 1 {
                        union
                    } else {
                        subtract
                    };
                    plate = op(&plate, &tool, &t, &boolean(false, true)).unwrap();
                }
                plate
            })
            .collect()
    })
}

/// A tool that touches a little of a many-faced body, nothing of it, all of
/// it, lies inside it or lies on its faces.
fn on_a_plate(seed: u64) {
    let t = tol();
    let mut rng = Rng(seed.wrapping_mul(0xD134_2543_DE82_EF95));
    let plates = plates();
    let a = &plates[rng.pick(plates.len() as u64) as usize];
    let x = rng.pick(61) as f64 - 2.0;
    let y = rng.pick(61) as f64 - 2.0;
    let w = 1.0 + rng.pick(12) as f64;
    let d = 1.0 + rng.pick(12) as f64;
    let kind = rng.pick(12);
    let tool = match kind {
        // On the top, the bottom, a pad's top, a pocket's floor.
        0 => primitives::block(upright(x, y, 10.0), w, d, 3.0, &t),
        1 => primitives::block(upright(x, y, -3.0), w, d, 3.0, &t),
        2 => primitives::block(upright(x, y, 14.0), w, d, 2.0, &t),
        3 => primitives::block(upright(x, y, 6.0), w, d, 5.0, &t),
        4 => primitives::cylinder(upright(x, y, -1.0), w / 2.0, 20.0, &t),
        // Inside, clear of everything or not.
        5 => primitives::block(upright(x, y, 2.0), w / 2.0, d / 2.0, 2.0, &t),
        // Nothing near.
        6 => primitives::block(upright(x + 100.0, y, 0.0), w, d, 3.0, &t),
        // Everything.
        7 => primitives::block(upright(-5.0, -5.0, -5.0), 70.0, 70.0, 30.0, &t),
        // Across a side.
        8 => primitives::block(upright(-2.0, y, 4.0), w, d, 10.0, &t),
        // Flush with the grid of the features.
        9 => {
            let (i, j) = (rng.pick(6) as f64, rng.pick(6) as f64);
            let z = [6.0, 8.0, 10.0, 14.0][rng.pick(4) as usize];
            primitives::block(
                upright(10.0 * i + 2.0, 10.0 * j + 2.0, z),
                6.0,
                6.0,
                4.0,
                &t,
            )
        }
        10 => Ok(shape(&mut rng, DVec3::new(x, y, 10.0))),
        _ => primitives::cylinder(upright(x, y, 10.0), w / 2.0, 3.0, &t),
    }
    .unwrap()
    .with_feature(100);
    for (n, op) in [union, subtract, intersect].into_iter().enumerate() {
        let run = |full| {
            let out = op(a, &tool, &t, &boolean(full, !seed.is_multiple_of(3)));
            if !full {
                routed();
            }
            out
        };
        same(
            &format!("plate {seed} op {n} kind {kind}"),
            run(false),
            run(true),
        );
    }
}

/// Tools of several lumps with more faces than the part of the body they
/// reach, as patterns make: copies that overlap, touch or stand clear of one
/// another and of the body, flush with its faces and with faces it keeps.
fn instances(seed: u64) {
    let t = tol();
    let mut rng = Rng(seed.wrapping_mul(0x2545_F491_4F6C_DD1D));
    let on_plate = seed.is_multiple_of(3);
    let base = if on_plate {
        plates()[rng.pick(6) as usize].clone()
    } else {
        primitives::block(upright(0.0, 0.0, 0.0), 10.0, 10.0, 5.0, &t)
            .unwrap()
            .with_feature(1)
    };
    // Where the first copy goes, and how far the next ones are from it.
    let (origin, size, spacing) = if on_plate {
        let z = [6.0, 10.0, 14.0, 3.0][rng.pick(4) as usize];
        let at = DVec3::new(
            10.0 * rng.pick(4) as f64 + 2.0,
            10.0 * rng.pick(6) as f64 + 2.0,
            z,
        );
        (
            at,
            [6.0, 6.0, 4.0],
            [3.0, 6.0, 8.0, 10.0][rng.pick(4) as usize],
        )
    } else {
        let at = DVec3::new(0.0, 0.0, [0.0, 2.0, 5.0][rng.pick(3) as usize]);
        (
            at,
            [10.0, 10.0, 5.0],
            [6.0, 10.0, 12.0, 20.0][rng.pick(4) as usize],
        )
    };
    let round = rng.pick(4) == 0;
    let count = 1 + rng.pick(7);
    let first = u64::from(seed.is_multiple_of(2));
    let mut groups: [Vec<Body>; 2] = [Vec::new(), Vec::new()];
    for i in first..first + count {
        let f = upright(origin.x + spacing * i as f64, origin.y, origin.z);
        let copy = if round {
            primitives::cylinder(f, size[0] / 2.0, size[2], &t)
        } else {
            primitives::block(f, size[0], size[1], size[2], &t)
        }
        .unwrap()
        .with_feature(100)
        .with_instance(instance_marker(100, i as u32, 0));
        // Copies that may touch go into different tools.
        let group = usize::from(spacing <= size[0] && i % 2 == 1);
        groups[group].push(copy);
    }
    for (n, op) in [union, subtract, intersect].into_iter().enumerate() {
        let mut body = base.clone();
        for group in groups.iter().filter(|g| !g.is_empty()) {
            let tool = Body::merge(group, &t).unwrap();
            let run = |full| {
                let options = BooleanOptions {
                    merge_instances: true,
                    ..boolean(full, seed.is_multiple_of(5))
                };
                let out = op(&body, &tool, &t, &options);
                if !full {
                    routed();
                }
                out
            };
            let what = format!("instances {seed} op {n} spacing {spacing} count {count}");
            match same(&what, run(false), run(true)) {
                Some(next) => body = next,
                None => break,
            }
        }
    }
}

/// A plate with features added one after another, each step on what the fast
/// path made before.
fn chain(seed: u64) {
    let t = tol();
    let mut rng = Rng(seed.wrapping_mul(0x5851_F42D_4C95_7F2D));
    let mut body = primitives::block(upright(0.0, 0.0, 0.0), 40.0, 40.0, 10.0, &t).unwrap();
    let least = setting("MF_INC_STEPS", STEPS);
    let steps = least + rng.pick(2 * least + 1);
    for step in 0..steps {
        let what = format!("chain {seed} step {step}");
        // Whole and even places, so that faces often coincide or touch.
        let x = 2.0 * rng.pick(17) as f64;
        let y = 2.0 * rng.pick(17) as f64;
        let h = 2.0 + 2.0 * rng.pick(3) as f64;
        let w = 4.0 + 2.0 * rng.pick(3) as f64;
        let feature = step + 1;
        let kind = rng.pick(14);
        let next = if (9..13).contains(&kind) {
            let edges: Vec<_> = body.edge_ids().collect();
            let e = edges[rng.pick(edges.len() as u64) as usize];
            let size = if kind.is_multiple_of(2) { 0.5 } else { 0.25 };
            let run = |full_check| {
                let options = BlendOptions {
                    feature,
                    full_check,
                    ..BlendOptions::default()
                };
                let out = if kind < 11 {
                    fillet_edges(&body, &[e], size, &t, &options)
                } else {
                    chamfer_edges(&body, &[e], ChamferSpec::Distance(size), &t, &options)
                };
                if !full_check && out.is_ok() {
                    routed();
                }
                out
            };
            same(&what, run(false), run(true))
        } else if kind == 13 {
            // Trim the plate, or what stands on it.
            let trim = 1.0 + rng.pick(3) as f64;
            let tool = if rng.pick(2) == 0 {
                primitives::block(upright(-1.0, -1.0, -2.0), 42.0 - trim, 50.0, 40.0, &t)
            } else {
                primitives::cylinder(upright(20.0, 20.0, -2.0), 30.0 - trim, 40.0, &t)
            }
            .unwrap()
            .with_feature(feature);
            let run = |full| {
                let out = intersect(&body, &tool, &t, &boolean(full, true));
                if !full {
                    routed();
                }
                out
            };
            same(&what, run(false), run(true))
        } else {
            let tool = match kind {
                0 | 1 => primitives::block(upright(x, y, 10.0), w, w, h, &t),
                2 => primitives::cylinder(upright(x + 3.0, y + 3.0, 8.0), w / 2.0, h + 2.0, &t),
                3 | 4 => primitives::block(upright(x, y, 10.0 - h), w, w, h + 4.0, &t),
                5 | 6 => primitives::cylinder(upright(x + 3.0, y + 3.0, -1.0), w / 2.0, 20.0, &t),
                7 => primitives::block(upright(x, y, 4.0), w, w, h, &t),
                _ => Ok(shape(&mut rng, DVec3::new(x, y, 10.0))),
            }
            .unwrap()
            .with_feature(feature);
            let add = matches!(kind, 0..=2) || (kind == 8 && step % 2 == 0);
            let op = if add { union } else { subtract };
            let merge = !seed.is_multiple_of(5);
            let run = |full| {
                let out = op(&body, &tool, &t, &boolean(full, merge));
                if !full {
                    routed();
                }
                out
            };
            same(&what, run(false), run(true))
        };
        if let Some(next) = next {
            body = next;
        }
    }
    names_agree(&body);
    if seed.is_multiple_of(4) {
        let open = body.face_ids().next();
        let run = |full_check| {
            let options = OffsetOptions {
                full_check,
                ..OffsetOptions::default()
            };
            shell(&body, open.as_slice(), 0.25, &t, &options)
        };
        same(&format!("chain {seed} shell"), run(false), run(true));
    }
}

fn shared_out(count: u64, one: fn(u64)) {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()) as u64;
    let done = std::sync::atomic::AtomicU64::new(0);
    std::thread::scope(|s| {
        for k in 0..threads {
            let done = &done;
            s.spawn(move || {
                for seed in (k..count).step_by(threads as usize) {
                    one(seed);
                    let n = 1 + done.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if n.is_multiple_of((count / 10).max(1)) || n == count {
                        // Over all the tests running: alone, those of this one.
                        println!("{n} of {count}: {:?}", ROUTES.lock().unwrap());
                    }
                }
            });
        }
    });
}

#[test]
fn random_pairs_come_out_as_with_every_check() {
    shared_out(setting("MF_INC_PAIRS", PAIRS), pair);
}

#[test]
fn patterned_tools_come_out_as_with_every_check() {
    shared_out(setting("MF_INC_PAIRS", PAIRS), instances);
}

#[test]
fn tools_on_many_faced_bodies_come_out_as_with_every_check() {
    shared_out(setting("MF_INC_PAIRS", PAIRS), on_a_plate);
}

#[test]
fn feature_chains_come_out_as_with_every_check() {
    shared_out(setting("MF_INC_CHAINS", CHAINS), chain);
}

/// The trees, names and integrals kept with a body are the same whichever
/// thread built them, and so are the results.
#[test]
fn threads_do_not_show() {
    let run = || {
        let t = tol();
        let mut plate = primitives::block(upright(0.0, 0.0, 0.0), 60.0, 60.0, 10.0, &t).unwrap();
        for i in 0..36u32 {
            let (x, y) = (f64::from(i % 6) * 10.0, f64::from(i / 6) * 10.0);
            let tool = primitives::cylinder(upright(x + 5.0, y + 5.0, -1.0), 3.0, 12.0, &t)
                .unwrap()
                .with_feature(u64::from(i) + 1);
            plate = subtract(&plate, &tool, &t, &boolean(false, true)).unwrap();
        }
        plate
    };
    let pool = |threads| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
    };
    let (single, many) = (pool(1), pool(8));
    let one = single.install(run);
    let eight: Vec<Body> = many.install(|| (0..8).into_par_iter().map(|_| run()).collect());
    assert!(eight.iter().all(|b| *b == one));
    // Eight threads working out the caches of one body at once.
    let shared = run();
    let tool = primitives::block(upright(20.0, 20.0, 5.0), 10.0, 10.0, 10.0, &tol()).unwrap();
    let cut = || subtract(&shared, &tool, &tol(), &boolean(false, true)).unwrap();
    let eight: Vec<Body> = many.install(|| (0..8).into_par_iter().map(|_| cut()).collect());
    let alone = single.install(cut);
    assert!(eight.iter().all(|b| *b == alone));
}
