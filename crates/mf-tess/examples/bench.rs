//! Tessellation timings at default options:
//! `cargo run -p mf-tess --release --example bench`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::TAU;
use std::time::Instant;

use mf_math::{DVec2, Frame, Tol};
use mf_ops::primitives as p;
use mf_tess::{TessOptions, mesh_stats, tessellate};
use mf_topo::Body;

fn polygon(n: usize, r: f64) -> Vec<DVec2> {
    (0..n)
        .map(|i| DVec2::from_angle(TAU * i as f64 / n as f64) * r)
        .collect()
}

fn main() {
    let (f, t) = (Frame::world(), Tol::default());
    let bodies: Vec<(&str, Body)> = vec![
        ("block", p::block(f, 10.0, 20.0, 30.0, &t).unwrap()),
        ("cylinder", p::cylinder(f, 10.0, 30.0, &t).unwrap()),
        ("frustum", p::cone(f, 10.0, 4.0, 20.0, &t).unwrap()),
        ("cone", p::cone(f, 10.0, 0.0, 20.0, &t).unwrap()),
        ("sphere", p::sphere(f, 10.0, &t).unwrap()),
        ("torus", p::torus(f, 30.0, 8.0, &t).unwrap()),
        (
            "prism-250",
            p::prism(f, &polygon(250, 100.0), 20.0, &t).unwrap(),
        ),
        (
            "prism-498",
            p::prism(f, &polygon(498, 200.0), 20.0, &t).unwrap(),
        ),
    ];
    let options = TessOptions::default();
    println!("body        faces  triangles  ms (best of 7)  watertight");
    for (name, body) in &bodies {
        let mut best = f64::INFINITY;
        let mut mesh = None;
        for _ in 0..7 {
            let start = Instant::now();
            let m = tessellate(body, &options).unwrap();
            best = best.min(start.elapsed().as_secs_f64() * 1e3);
            mesh = Some(m);
        }
        let mesh = mesh.unwrap();
        println!(
            "{name:<10} {:>6} {:>10} {best:>15.3}  {}",
            body.face_ids().len(),
            mesh.triangle_count(),
            mesh_stats(&mesh).is_watertight()
        );
    }
}
