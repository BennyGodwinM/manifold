//! Times solving and dragging a large sketch:
//! `cargo run -p mf-sketch --release --example solve_bench`
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Instant;

use mf_math::{DVec2, Tol};
use mf_sketch::{ConstraintKind as K, EntityId, Sketch, SolveReport, SolverOptions, Status};

const RUNS: usize = 7;

/// Grid of points, each held by two constraints to earlier neighbours: one
/// rigid cluster with no freedom and no redundancy.
fn grid(columns: usize, rows: usize, fixed: bool) -> (Sketch, Vec<EntityId>) {
    let mut s = Sketch::new();
    let mut p: Vec<EntityId> = Vec::new();
    for j in 0..rows {
        for i in 0..columns {
            let at = DVec2::new(10.0 * i as f64, 10.0 * j as f64);
            p.push(s.add_point(at).unwrap());
        }
    }
    let mut add = |k| {
        s.add_constraint(k).unwrap();
    };
    for j in 0..rows {
        for i in 0..columns {
            let me = p[j * columns + i];
            match (i, j) {
                (0, 0) => {}
                (_, 0) | (0, _) => {
                    let a = if j == 0 {
                        p[i - 1]
                    } else {
                        p[(j - 1) * columns]
                    };
                    let (h, v) = if j == 0 { (10.0, 0.0) } else { (0.0, 10.0) };
                    add(K::HorizontalDistance { a, b: me, value: h });
                    add(K::VerticalDistance { a, b: me, value: v });
                }
                _ => {
                    let left = p[j * columns + i - 1];
                    let below = p[(j - 1) * columns + i];
                    add(K::Distance {
                        a: left,
                        b: me,
                        value: 10.0,
                    });
                    add(K::Distance {
                        a: below,
                        b: me,
                        value: 10.0,
                    });
                }
            }
        }
    }
    if fixed {
        add(K::Fix {
            entity: p[0],
            values: vec![0.0, 0.0],
        });
    }
    (s, p)
}

/// Dimensioned rectangles of four lines, each placed from the one before.
fn rectangles(count: usize, fixed: bool, sized: bool) -> (Sketch, Vec<EntityId>) {
    let mut s = Sketch::new();
    let mut corners = Vec::new();
    for n in 0..count {
        let o = DVec2::new(20.0 * (n % 7) as f64, 15.0 * (n / 7) as f64);
        let c = [(0.0, 0.0), (12.0, 0.0), (12.0, 8.0), (0.0, 8.0)];
        let mut ends = Vec::new();
        let mut lines = Vec::new();
        for i in 0..4 {
            let a = s.add_point(o + DVec2::from(c[i])).unwrap();
            let b = s.add_point(o + DVec2::from(c[(i + 1) % 4])).unwrap();
            lines.push(s.add_line(a, b).unwrap());
            ends.push([a, b]);
        }
        let mut add = |k| {
            s.add_constraint(k).unwrap();
        };
        for i in 0..4 {
            add(K::Coincident {
                a: ends[i][1],
                b: ends[(i + 1) % 4][0],
            });
        }
        add(K::Horizontal { line: lines[0] });
        add(K::Vertical { line: lines[1] });
        add(K::Horizontal { line: lines[2] });
        add(K::Vertical { line: lines[3] });
        if sized {
            add(K::Length {
                line: lines[0],
                value: 12.0,
            });
            add(K::Length {
                line: lines[1],
                value: 8.0,
            });
        }
        if let Some(&q) = corners.last() {
            let before = s.point(q).unwrap();
            let (h, v) = ((o.x - before.x).abs(), (o.y - before.y).abs());
            let b = ends[0][0];
            s.add_constraint(K::HorizontalDistance { a: q, b, value: h })
                .unwrap();
            s.add_constraint(K::VerticalDistance { a: q, b, value: v })
                .unwrap();
        } else if fixed {
            s.add_constraint(K::Fix {
                entity: ends[0][0],
                values: Vec::new(),
            })
            .unwrap();
        }
        corners.push(ends[0][0]);
    }
    (s, corners)
}

fn perturb(s: &mut Sketch) {
    let points: Vec<(EntityId, DVec2)> = s
        .entities()
        .filter_map(|(id, _)| s.point(id).ok().map(|p| (id, p)))
        .collect();
    for (k, (id, p)) in points.into_iter().enumerate() {
        let k = k as f64;
        let d = DVec2::new((k * 1.7).sin(), (k * 2.3).cos()) * 0.2;
        s.set_point(id, p + d).unwrap();
    }
}

/// Median time of `RUNS` runs on fresh copies, with the last report.
fn time(s: &Sketch, mut f: impl FnMut(&mut Sketch) -> SolveReport) -> (f64, SolveReport) {
    let mut times = Vec::new();
    let mut last = None;
    for _ in 0..RUNS {
        let mut copy = s.clone();
        let start = Instant::now();
        let r = f(&mut copy);
        times.push(start.elapsed().as_secs_f64() * 1e3);
        last = Some(r);
    }
    times.sort_by(f64::total_cmp);
    (times[RUNS / 2], last.expect("RUNS > 0"))
}

fn bench(name: &str, make: impl Fn(bool) -> (Sketch, Vec<EntityId>)) {
    let (tol, o) = (Tol::default(), SolverOptions::default());
    let (mut s, _) = make(true);
    println!(
        "{name}: {} entities, {} constraints",
        s.entities().count(),
        s.constraints().count()
    );
    perturb(&mut s);
    let (ms, r) = time(&s, |s| s.solve(&tol, &o).unwrap());
    assert_eq!(r.status, Status::Solved, "{:?}", r.conflicting);
    println!(
        "  solve         {ms:8.2} ms  ({} steps, residual {:.1e}, dof {}, redundant {})",
        r.iterations,
        r.residual,
        r.degrees_of_freedom,
        r.redundant.len()
    );
    // Free the anchor so that there is something to drag.
    let (loose, corners) = make(false);
    let point = corners[corners.len() - 1];
    let target = loose.point(point).unwrap() + DVec2::new(3.0, 2.0);
    let (ms, r) = time(&loose, |s| s.drag(point, target, &tol, &o).unwrap());
    assert_eq!(r.status, Status::Solved);
    println!(
        "  drag (free)   {ms:8.2} ms  ({} steps, dof {})",
        r.iterations, r.degrees_of_freedom
    );
}

fn main() {
    bench("point grid", |fixed| grid(22, 23, fixed));
    bench("rectangle chain", |fixed| rectangles(84, fixed, true));
    bench("under-constrained chain", |fixed| {
        rectangles(84, fixed, false)
    });
}
