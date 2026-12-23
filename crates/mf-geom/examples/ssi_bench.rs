//! Mean surface-surface intersection times:
//! `cargo run -p mf-geom --release --example ssi_bench`.

use std::f64::consts::TAU;
use std::hint::black_box;
use std::time::Instant;

use mf_geom::*;
use mf_math::{DVec3, Frame, Interval, Tol};

/// Runs `f` for about half a second and prints the mean time and curve count.
fn bench(name: &str, a: &Surface, b: &Surface) -> Result<(), GeomError> {
    let (tol, opts) = (Tol::default(), SolveOptions::default());
    let clip = |s: &Surface| match s {
        Surface::Plane(_) => (Interval::new(-10.0, 10.0), Interval::new(-10.0, 10.0)),
        Surface::Cylinder(_) => (Interval::new(0.0, TAU), Interval::new(-8.0, 8.0)),
        _ => s.domain(),
    };
    let run = || surface_surface(a, clip(a), b, clip(b), &tol, &opts);
    let curves = run()?.curves.len();
    let start = Instant::now();
    let mut runs = 0_u32;
    while runs < 10 || start.elapsed().as_secs_f64() < 0.5 {
        black_box(run()?);
        runs += 1;
    }
    let mean = start.elapsed().as_secs_f64() * 1e3 / f64::from(runs);
    println!("{name:<24} {mean:>10.3} ms  ({curves} curves, {runs} runs)");
    Ok(())
}

/// Bicubic sheet over `[-2.5, 2.5]` squared with the given heights.
fn sheet(f: impl Fn(f64, f64) -> f64) -> Result<Surface, GeomError> {
    let k = vec![0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 3.0, 3.0, 3.0];
    let mut net = Vec::new();
    for i in 0..6 {
        for j in 0..6 {
            let (x, y) = (f64::from(i) - 2.5, f64::from(j) - 2.5);
            net.push(DVec3::new(x, y, f(x, y)));
        }
    }
    Ok(Surface::Nurbs(NurbsSurface::new(
        (3, 3),
        k.clone(),
        k,
        net,
        None,
    )?))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let at = |o: DVec3, z: DVec3| Frame::from_origin_z(o, z);
    let plane = |o: DVec3, n: DVec3| -> Result<Surface, Box<dyn std::error::Error>> {
        Ok(Surface::Plane(Plane::new(at(o, n)?)))
    };
    let cylinder = |z: DVec3, r: f64| -> Result<Surface, Box<dyn std::error::Error>> {
        Ok(Surface::Cylinder(Cylinder::new(at(DVec3::ZERO, z)?, r)?))
    };
    let tilted = plane(DVec3::Z, DVec3::new(0.3, 0.1, 1.0))?;
    bench("plane-cylinder", &tilted, &cylinder(DVec3::Z, 2.0)?)?;
    bench(
        "skew cylinders",
        &cylinder(DVec3::X, 1.0)?,
        &cylinder(DVec3::new(0.0, 1.0, 0.3), 2.0)?,
    )?;
    let ball = Surface::Sphere(Sphere::new(at(DVec3::X * 0.5, DVec3::Z)?, 3.0)?);
    bench("sphere-cylinder", &ball, &cylinder(DVec3::Z, 1.0)?)?;
    let torus = Surface::Torus(Torus::new(at(DVec3::ZERO, DVec3::Z)?, 3.0, 1.0)?);
    let slant = plane(DVec3::ZERO, DVec3::new(0.2, 0.0, 1.0))?;
    bench("torus-plane oblique", &torus, &slant)?;
    let wavy = sheet(|x, y| 0.8 * (0.9 * x).sin() * (0.7 * y).cos())?;
    let level = plane(DVec3::Z * 0.1, DVec3::Z)?;
    bench("NURBS-plane", &wavy, &level)?;
    let other = sheet(|x, y| 0.15 * x * x + 0.1 * y - 0.4)?;
    bench("NURBS-NURBS", &wavy, &other)?;
    Ok(())
}
