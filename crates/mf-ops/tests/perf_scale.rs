//! Kernel scaling benchmarks: the cost of an operation must follow what it
//! touches, not the size of the solid or of the model. Run with
//! `cargo test --release -p mf-ops --test perf_scale -- --ignored --nocapture --test-threads=1`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use mf_math::{DVec3, Frame, Tol};
use mf_ops::{
    BlendOptions, BooleanOptions, OffsetOptions, fillet_edges, primitives, shell, subtract, union,
};
use mf_topo::{Body, EdgeId, FaceId, timing};

type Make = dyn Fn() -> Result<Body, mf_ops::OpsError>;

fn tol() -> Tol {
    Tol::default()
}

/// As the feature layer runs booleans.
fn opts() -> BooleanOptions {
    BooleanOptions {
        merge_faces: true,
        ..BooleanOptions::default()
    }
}

fn at(x: f64, y: f64, z: f64) -> Frame {
    Frame {
        origin: DVec3::new(x, y, z),
        x: DVec3::X,
        y: DVec3::Y,
        z: DVec3::Z,
    }
}

fn block(o: [f64; 3], s: [f64; 3]) -> Body {
    primitives::block(at(o[0], o[1], o[2]), s[0], s[1], s[2], &tol()).unwrap()
}

fn cylinder(o: [f64; 3], r: f64, h: f64) -> Body {
    primitives::cylinder(at(o[0], o[1], o[2]), r, h, &tol()).unwrap()
}

fn timed<T>(f: impl FnOnce() -> T) -> (Duration, T) {
    let start = Instant::now();
    let out = f();
    (start.elapsed(), out)
}

/// Runs `f` with the scoped timers on and prints the split.
fn profiled<T>(what: &str, f: impl FnOnce() -> T) -> T {
    timing::enable(true);
    timing::take();
    let (d, out) = timed(f);
    timing::enable(false);
    println!("  {what}: {d:?}");
    for (name, t, n) in timing::take() {
        println!("      {name:<28} {t:>12.3?}  x{n}");
    }
    out
}

fn side(n: usize) -> usize {
    (1..).find(|k| k * k >= n).unwrap()
}

/// Tool `i` of the grid: a boss on the plate (even) or a pocket into it (odd).
fn tool(n: usize, i: usize) -> (bool, Body) {
    let k = side(n);
    let (x, y) = ((i % k) as f64 * 10.0, (i / k) as f64 * 10.0);
    if i.is_multiple_of(2) {
        (true, block([x + 2.0, y + 2.0, 10.0], [6.0, 6.0, 4.0]))
    } else {
        (false, block([x + 3.0, y + 3.0, 6.0], [4.0, 4.0, 6.0]))
    }
}

fn apply(body: &Body, add: bool, tool: &Body) -> Body {
    let op = if add { union } else { subtract };
    op(body, tool, &tol(), &opts()).unwrap()
}

/// The plate with `n` features, built in two multi-lump operations so that
/// building it is not the thing measured. One grid place is left free.
fn featured(n: usize) -> Body {
    let k = side(n + 1);
    let mut body = block([0.0, 0.0, 0.0], [10.0 * k as f64, 10.0 * k as f64, 10.0]);
    for parity in [0, 1] {
        let tools: Vec<Body> = (0..n)
            .filter(|i| i % 2 == parity)
            .map(|i| tool(n + 1, i).1)
            .collect();
        let together = Body::merge(&tools, &tol()).unwrap();
        body = apply(&body, parity == 0, &together);
    }
    body
}

#[test]
#[ignore = "benchmark"]
fn features_one_at_a_time() {
    for n in [50usize, 200, 800] {
        let (build, body) = timed(|| featured(n));
        println!(
            "N = {n}: {} faces, built in {build:?}",
            body.face_ids().count()
        );
        for (what, add) in [("add pad", true), ("add pocket", false)] {
            let t = if add {
                let (x, y) = place(n + 1, n);
                block([x + 2.0, y + 2.0, 10.0], [6.0, 6.0, 4.0])
            } else {
                let (x, y) = place(n + 1, n);
                block([x + 3.0, y + 3.0, 6.0], [4.0, 4.0, 6.0])
            };
            let mut best = Duration::MAX;
            for _ in 0..3 {
                best = best.min(timed(|| apply(&body, add, &t)).0);
            }
            let out = profiled(what, || apply(&body, add, &t));
            println!("  {what}: best of 3 {best:?}");
            assert!(out.check(&tol()).is_empty());
        }
    }
}

fn place(n: usize, i: usize) -> (f64, f64) {
    let k = side(n);
    ((i % k) as f64 * 10.0, (i / k) as f64 * 10.0)
}

#[test]
#[ignore = "benchmark"]
fn hole_grids() {
    for n in [10usize, 30] {
        let size = 10.0 * n as f64;
        let base = block([0.0, 0.0, 0.0], [size, size, 10.0]);
        let holes: Vec<Body> = (0..n * n)
            .map(|i| {
                let (x, y) = ((i % n) as f64 * 10.0 + 5.0, (i / n) as f64 * 10.0 + 5.0);
                cylinder([x, y, -1.0], 3.0, 12.0)
            })
            .collect();
        let pattern = profiled(&format!("{n}x{n} holes as one pattern"), || {
            let together = Body::merge(&holes, &tol()).unwrap();
            apply(&base, false, &together)
        });
        assert!(pattern.check(&tol()).is_empty());
        let (d, one) = timed(|| holes.iter().fold(base.clone(), |b, h| apply(&b, false, h)));
        println!("  {n}x{n} holes one at a time: {d:?}");
        assert_eq!(one.face_ids().count(), pattern.face_ids().count());
    }
}

/// A vertical straight edge of one boss.
fn upright(body: &Body) -> EdgeId {
    body.edge_ids()
        .find(|&e| {
            let e = body.edge(e).unwrap();
            let p = body.vertex(e.start).unwrap().point;
            let q = body.vertex(e.end).unwrap().point;
            (p.z - q.z).abs() > 3.9 && p.z.min(q.z) > 9.9
        })
        .unwrap()
}

#[test]
#[ignore = "benchmark"]
fn fillet_one_edge() {
    for n in [50usize, 200, 800] {
        let body = featured(n);
        let edge = upright(&body);
        let run = || fillet_edges(&body, &[edge], 1.0, &tol(), &BlendOptions::default()).unwrap();
        let mut best = Duration::MAX;
        for _ in 0..3 {
            best = best.min(timed(run).0);
        }
        profiled(&format!("N = {n} fillet"), run);
        println!("  N = {n} fillet: best of 3 {best:?}");
    }
}

#[test]
#[ignore = "benchmark"]
fn shell_of_many_bosses() {
    for n in [16usize, 64, 144] {
        let k = side(n) as f64;
        let base = block([0.0, 0.0, 0.0], [10.0 * k, 10.0 * k, 10.0]);
        let bosses: Vec<Body> = (0..n)
            .map(|i| {
                let (x, y) = place(n, i);
                block([x + 2.0, y + 2.0, 10.0], [6.0, 6.0, 4.0])
            })
            .collect();
        let body = apply(&base, true, &Body::merge(&bosses, &tol()).unwrap());
        let bottom: Vec<FaceId> = body
            .face_ids()
            .filter(|&f| body.shell_bounding_box(body.face(f).unwrap().shell).min.z >= 0.0)
            .filter(|&f| {
                body.edges_of_face(f).iter().all(|&e| {
                    let e = body.edge(e).unwrap();
                    body.vertex(e.start).unwrap().point.z.abs() < 1e-9
                        && body.vertex(e.end).unwrap().point.z.abs() < 1e-9
                })
            })
            .collect();
        profiled(&format!("shell with {n} bosses"), || {
            shell(&body, &bottom, 0.5, &tol(), &OffsetOptions::default()).unwrap()
        });
    }
}

#[test]
#[ignore = "benchmark"]
fn sizes() {
    let only = std::env::var("MF_SIZE")
        .ok()
        .and_then(|x| x.parse::<f64>().ok());
    for s in [1.0, 1e3, 1e6, 1e9]
        .into_iter()
        .filter(|s| only.is_none_or(|o| o == *s))
    {
        println!("size {s:e}");
        let t = tol();
        let f = at(0.0, 0.0, 0.0);
        let cases: Vec<(&str, Box<Make>)> = vec![
            ("block", Box::new(move || primitives::block(f, s, s, s, &t))),
            (
                "cylinder r",
                Box::new(move || primitives::cylinder(f, s, 10.0, &t)),
            ),
            (
                "cylinder h",
                Box::new(move || primitives::cylinder(f, 10.0, s, &t)),
            ),
            ("sphere", Box::new(move || primitives::sphere(f, s, &t))),
            (
                "torus",
                Box::new(move || primitives::torus(f, s, s * 0.25, &t)),
            ),
            (
                "cone",
                Box::new(move || primitives::cone(f, s, s * 0.5, s, &t)),
            ),
        ];
        for (name, make) in cases {
            let (d, r) = timed(&make);
            println!(
                "  {name:<12} {d:?} {}",
                r.err().map_or(String::new(), |e| e.to_string())
            );
        }
        // A keyway: a tube with a pocket along it, and a flange of that height.
        let keyway = || {
            let outer = primitives::cylinder(f, 30.0, s, &t)?;
            let bore = primitives::cylinder(at(0.0, 0.0, -1.0), 20.0, s + 2.0, &t)?;
            let tube = subtract(&outer, &bore, &t, &opts())?;
            let slot = primitives::block(at(18.0, -3.0, 0.1 * s), 6.0, 6.0, 0.5 * s, &t)?;
            subtract(&tube, &slot, &t, &opts())
        };
        let flange = || {
            let outer = primitives::cylinder(f, s, s, &t)?;
            let bore = primitives::cylinder(at(0.0, 0.0, -0.1 * s), 0.2 * s, 1.2 * s, &t)?;
            let tube = subtract(&outer, &bore, &t, &opts())?;
            let hole = primitives::cylinder(at(0.6 * s, 0.0, -0.1 * s), 0.1 * s, 1.2 * s, &t)?;
            subtract(&tube, &hole, &t, &opts())
        };
        for (name, run) in [
            (
                "keyway",
                &keyway as &dyn Fn() -> Result<Body, mf_ops::OpsError>,
            ),
            ("flange", &flange),
        ] {
            let r = profiled(name, run);
            if let Err(e) = r {
                println!("    error: {e}");
            }
        }
    }
}

/// A history of features added one at a time, every body kept, as the
/// document's history keeps them. `MF_HISTORY` sets the number of features.
/// Peak memory is read from outside (the process's peak working set).
#[test]
#[ignore = "benchmark"]
fn history_kept() {
    let n: usize = std::env::var("MF_HISTORY")
        .ok()
        .and_then(|x| x.parse().ok())
        .unwrap_or(200);
    let k = side(n);
    let size = 10.0 * k as f64;
    let mut bodies = vec![block([0.0, 0.0, 0.0], [size, size, 10.0])];
    let (d, ()) = timed(|| {
        for i in 0..n {
            let (add, t) = tool(n, i);
            let t = t.with_feature(i as u64 + 1);
            let next = apply(bodies.last().unwrap(), add, &t);
            bodies.push(next);
        }
    });
    let faces: usize = bodies.iter().map(|b| b.face_ids().count()).sum();
    println!("{n} features in {d:?}, {faces} faces held over all bodies");
}
