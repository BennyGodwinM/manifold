//! Mean intersection times: `cargo run -p mf-geom --release --example intersect_bench`.

use std::f64::consts::TAU;
use std::hint::black_box;
use std::time::Instant;

use mf_geom::*;
use mf_math::{DVec2, DVec3, Frame, Interval, Tol};

/// Runs `f` for about half a second and prints the mean time and hit count.
fn bench(name: &str, f: impl Fn() -> Result<usize, GeomError>) -> Result<(), GeomError> {
    let hits = f()?;
    let start = Instant::now();
    let mut runs = 0_u32;
    while runs < 10 || start.elapsed().as_secs_f64() < 0.5 {
        black_box(f()?);
        runs += 1;
    }
    let mean = start.elapsed().as_secs_f64() * 1e6 / f64::from(runs);
    println!("{name:<32} {mean:>10.1} us  ({hits} hits, {runs} runs)");
    Ok(())
}

/// Clamped cubic knots with 20 spans.
fn knots() -> Vec<f64> {
    let mut k = vec![0.0; 3];
    k.extend((0..=20).map(f64::from));
    k.extend([20.0; 3]);
    k
}

/// A wave of 23 control points along `along`, swinging along `across`.
fn wave(along: DVec2, across: DVec2, swing: f64) -> Result<Curve2, GeomError> {
    let points = (0..23)
        .map(|i| {
            let x = f64::from(i) - 11.0;
            along * x + across * (swing * (f64::from(i) * 1.1).sin())
        })
        .collect();
    Ok(Curve2::Nurbs(NurbsCurve2::new(3, knots(), points, None)?))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (tol, opts) = (Tol::default(), SolveOptions::default());
    let full = Interval::new(0.0, TAU);
    let frame = Frame::from_origin_z(DVec3::ZERO, DVec3::Z)?;

    let line = Curve2::Line(Line2::new(DVec2::new(-20.0, 1.0), DVec2::X)?);
    let circle = Curve2::Circle(Circle2::new(DVec2::ZERO, DVec2::X, 5.0, false)?);
    bench("line-circle", || {
        let r = curve_curve_2d(&line, Interval::new(0.0, 40.0), &circle, full, &tol, &opts)?;
        Ok(r.points.len())
    })?;

    let e1 = Curve2::Ellipse(Ellipse2::new(DVec2::ZERO, DVec2::X, 4.0, 1.0, false)?);
    let e2 = Curve2::Ellipse(Ellipse2::new(DVec2::ZERO, DVec2::Y, 4.0, 1.0, false)?);
    bench("ellipse-ellipse", || {
        Ok(curve_curve_2d(&e1, full, &e2, full, &tol, &opts)?
            .points
            .len())
    })?;

    let a = wave(DVec2::X, DVec2::Y, 2.0)?;
    let b = wave(DVec2::new(1.0, 0.05), DVec2::new(-0.05, 1.0), -1.5)?;
    let span = Interval::new(0.0, 20.0);
    bench("cubic NURBS x cubic NURBS (20)", || {
        Ok(curve_curve_2d(&a, span, &b, span, &tol, &opts)?
            .points
            .len())
    })?;

    let torus = Surface::Torus(Torus::new(frame, 5.0, 1.0)?);
    let through = Curve3::Line(Line3::new(DVec3::new(-20.0, 0.3, 0.2), DVec3::X)?);
    let uv = torus.domain();
    bench("line-torus", || {
        let r = curve_surface(&through, Interval::new(0.0, 40.0), &torus, uv, &tol, &opts)?;
        Ok(r.points.len())
    })?;

    let k = vec![0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 4.0, 4.0, 4.0];
    let mut net = Vec::new();
    for i in 0..7 {
        for j in 0..7 {
            let (x, y) = (f64::from(i) * 2.0 - 6.0, f64::from(j) * 2.0 - 6.0);
            net.push(DVec3::new(x, y, (0.7 * x).sin() * (0.5 * y).cos()));
        }
    }
    let sheet = Surface::Nurbs(NurbsSurface::new((3, 3), k.clone(), k, net, None)?);
    let arch = Curve3::Nurbs(NurbsCurve3::new(
        3,
        vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        vec![
            DVec3::new(-5.0, 0.4, -3.0),
            DVec3::new(-2.0, 0.6, 4.0),
            DVec3::new(2.0, -0.6, 4.0),
            DVec3::new(5.0, -0.4, -3.0),
        ],
        None,
    )?);
    let uv = sheet.domain();
    bench("NURBS curve x NURBS surface", || {
        let r = curve_surface(&arch, Interval::new(0.0, 1.0), &sheet, uv, &tol, &opts)?;
        Ok(r.points.len())
    })?;
    Ok(())
}
