//! The constrained Delaunay triangulator.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::f64::consts::TAU;

use mf_math::{DVec2, Sign, incircle, orient2d};
use mf_tess::cdt::{Cdt, CdtError, triangulate};
use proptest::prelude::*;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn area(p: &[DVec2], t: [u32; 3]) -> f64 {
    let [a, b, c] = t.map(|i| p[i as usize]);
    0.5 * (b - a).perp_dot(c - a)
}

fn inside_area(p: &[DVec2], c: &Cdt) -> f64 {
    c.triangles
        .iter()
        .zip(&c.inside)
        .filter(|(_, inside)| **inside)
        .map(|(&t, _)| area(p, t))
        .sum()
}

fn edges(c: &Cdt) -> BTreeSet<(u32, u32)> {
    c.triangles
        .iter()
        .flat_map(|t| (0..3).map(move |k| (t[k], t[(k + 1) % 3])))
        .map(|(a, b)| (a.min(b), a.max(b)))
        .collect()
}

/// Counter-clockwise triangles, each edge shared by at most two consistently.
fn well_formed(p: &[DVec2], c: &Cdt) {
    let mut directed = BTreeSet::new();
    for &t in &c.triangles {
        let [a, b, d] = t.map(|i| p[i as usize]);
        assert_eq!(orient2d(a, b, d), Sign::Positive);
        for k in 0..3 {
            assert!(directed.insert((t[k], t[(k + 1) % 3])));
        }
    }
    assert_eq!(c.inside.len(), c.triangles.len());
}

/// No vertex lies strictly inside the circle of any triangle.
fn delaunay(p: &[DVec2], c: &Cdt) {
    let used: BTreeSet<u32> = c.triangles.iter().flatten().copied().collect();
    for &t in &c.triangles {
        let [a, b, d] = t.map(|i| p[i as usize]);
        for &q in &used {
            assert_ne!(incircle(a, b, d, p[q as usize]), Sign::Positive);
        }
    }
}

fn hull_area(p: &[DVec2]) -> f64 {
    let mut s = p.to_vec();
    s.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    s.dedup();
    if s.len() < 3 {
        return 0.0;
    }
    let mut hull: Vec<DVec2> = Vec::new();
    for pass in 0..2 {
        let start = hull.len();
        for &q in &s {
            while hull.len() >= start + 2
                && orient2d(hull[hull.len() - 2], hull[hull.len() - 1], q) != Sign::Positive
            {
                hull.pop();
            }
            hull.push(q);
        }
        hull.pop();
        if pass == 0 {
            s.reverse();
        }
    }
    (1..hull.len().saturating_sub(1))
        .map(|i| 0.5 * (hull[i] - hull[0]).perp_dot(hull[i + 1] - hull[0]))
        .sum()
}

fn check_hull(p: &[DVec2]) {
    let c = triangulate(p, &[]).unwrap();
    well_formed(p, &c);
    delaunay(p, &c);
    let total: f64 = c.triangles.iter().map(|&t| area(p, t)).sum();
    let hull = hull_area(p);
    assert!(
        (total - hull).abs() <= 1e-9 * hull.max(1.0),
        "{total} {hull}"
    );
    // Every distinct point is a vertex when there is any area.
    if hull > 0.0 {
        let used: BTreeSet<_> = c
            .triangles
            .iter()
            .flatten()
            .map(|&i| {
                (
                    (p[i as usize].x + 0.0).to_bits(),
                    (p[i as usize].y + 0.0).to_bits(),
                )
            })
            .collect();
        let all: BTreeSet<_> = p
            .iter()
            .map(|q| ((q.x + 0.0).to_bits(), (q.y + 0.0).to_bits()))
            .collect();
        assert_eq!(used, all);
    }
}

fn ring(n: usize, r: f64) -> Vec<DVec2> {
    (0..n)
        .map(|i| DVec2::from_angle(TAU * i as f64 / n as f64) * r)
        .collect()
}

fn closed(first: u32, n: u32) -> Vec<[u32; 2]> {
    (0..n).map(|i| [first + i, first + (i + 1) % n]).collect()
}

#[test]
fn square_with_a_square_hole() {
    let p = [
        v(0.0, 0.0),
        v(10.0, 0.0),
        v(10.0, 10.0),
        v(0.0, 10.0),
        v(4.0, 4.0),
        v(4.0, 6.0),
        v(6.0, 6.0),
        v(6.0, 4.0),
    ];
    let mut segs = closed(0, 4);
    segs.extend(closed(4, 4));
    let c = triangulate(&p, &segs).unwrap();
    well_formed(&p, &c);
    assert_eq!(inside_area(&p, &c), 96.0);
    let e = edges(&c);
    assert!(segs.iter().all(|&[a, b]| e.contains(&(a.min(b), a.max(b)))));
}

#[test]
fn ring_with_many_holes() {
    let mut p = ring(64, 100.0);
    let mut segs = closed(0, 64);
    let mut hole_area = 0.0;
    for i in 0..5 {
        for j in 0..5 {
            let o = v(f64::from(i) * 20.0 - 45.0, f64::from(j) * 20.0 - 45.0);
            let first = p.len() as u32;
            p.extend([o, o + v(0.0, 7.0), o + v(7.0, 7.0), o + v(7.0, 0.0)]);
            segs.extend(closed(first, 4));
            hole_area += 49.0;
        }
    }
    let c = triangulate(&p, &segs).unwrap();
    well_formed(&p, &c);
    let outer: f64 = 0.5 * 64.0 * 100.0 * 100.0 * (TAU / 64.0).sin();
    assert!((inside_area(&p, &c) - outer + hole_area).abs() < 1e-8);
}

#[test]
fn concave_polygon_area() {
    let p: Vec<DVec2> = (0..40)
        .map(|i| {
            let r = if i % 2 == 0 { 10.0 } else { 3.0 };
            DVec2::from_angle(TAU * f64::from(i) / 40.0) * r
        })
        .collect();
    let exact: f64 = (0..40).map(|i| 0.5 * p[i].perp_dot(p[(i + 1) % 40])).sum();
    let c = triangulate(&p, &closed(0, 40)).unwrap();
    well_formed(&p, &c);
    assert!((inside_area(&p, &c) - exact).abs() < 1e-10);
}

#[test]
fn long_constraint_through_a_grid() {
    let mut p: Vec<DVec2> = (0..20)
        .flat_map(|i| (0..20).map(move |j| v(f64::from(i), f64::from(j))))
        .collect();
    let first = p.len() as u32;
    p.extend([v(-1.0, 0.3), v(21.0, 17.9)]);
    let c = triangulate(&p, &[[first, first + 1]]).unwrap();
    well_formed(&p, &c);
    assert!(edges(&c).contains(&(first, first + 1)));
}

#[test]
fn constraint_through_points_is_split() {
    let p = [
        v(0.0, 0.0),
        v(4.0, 0.0),
        v(1.0, 0.0),
        v(3.0, 0.0),
        v(2.0, 2.0),
        v(2.0, -2.0),
    ];
    let c = triangulate(&p, &[[0, 1]]).unwrap();
    well_formed(&p, &c);
    let e = edges(&c);
    for pair in [(0, 2), (2, 3), (1, 3)] {
        assert!(e.contains(&pair), "{pair:?}");
    }
}

#[test]
fn collinear_input_gives_nothing() {
    let p: Vec<DVec2> = (0..10)
        .map(|i| v(f64::from(i), 2.0 * f64::from(i)))
        .collect();
    assert!(triangulate(&p, &[[0, 9]]).unwrap().triangles.is_empty());
    assert!(triangulate(&[], &[]).unwrap().triangles.is_empty());
    assert!(triangulate(&p[..2], &[]).unwrap().triangles.is_empty());
}

#[test]
fn collinear_start_and_duplicates() {
    let p = [
        v(0.0, 0.0),
        v(0.0, 1.0),
        v(0.0, 2.0),
        v(0.0, 1.0),
        v(1.0, 1.0),
        v(-0.0, 0.0),
    ];
    check_hull(&p);
    let c = triangulate(&p, &[[3, 4], [5, 2]]).unwrap();
    well_formed(&p, &c);
    assert_eq!(c.triangles.len(), 2);
}

#[test]
fn cocircular_points() {
    check_hull(&ring(100, 7.0));
    let grid: Vec<DVec2> = (0..15)
        .flat_map(|i| (0..15).map(move |j| v(f64::from(i), f64::from(j))))
        .collect();
    check_hull(&grid);
}

#[test]
fn nearly_collinear_points() {
    let p: Vec<DVec2> = (0..50)
        .map(|i| {
            let x = f64::from(i) * 0.1;
            v(x, x * 3.0 + if i % 7 == 0 { 1e-15 } else { 0.0 })
        })
        .collect();
    check_hull(&p);
}

#[test]
fn errors_are_reported() {
    let p = [v(0.0, 0.0), v(2.0, 2.0), v(0.0, 2.0), v(2.0, 0.0)];
    assert_eq!(
        triangulate(&p, &[[0, 1], [2, 3]]),
        Err(CdtError::CrossingConstraints)
    );
    assert_eq!(triangulate(&p, &[[0, 9]]), Err(CdtError::BadIndex));
    assert_eq!(
        triangulate(&[v(f64::NAN, 0.0)], &[]),
        Err(CdtError::NotFinite)
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn random_points_are_delaunay(
        raw in prop::collection::vec((-100.0f64..100.0, -100.0f64..100.0), 3..120),
    ) {
        check_hull(&raw.iter().map(|&(x, y)| v(x, y)).collect::<Vec<_>>());
    }

    #[test]
    fn lattice_points_are_delaunay(
        raw in prop::collection::vec((0i8..8, 0i8..8), 3..80),
    ) {
        check_hull(&raw.iter().map(|&(x, y)| v(x.into(), y.into())).collect::<Vec<_>>());
    }

    #[test]
    fn random_star_polygons_with_constraints(
        radii in prop::collection::vec(5.0f64..10.0, 3..60),
        inner in prop::collection::vec((-2.0f64..2.0, -2.0f64..2.0), 0..30),
    ) {
        let n = radii.len();
        let mut p: Vec<DVec2> = (0..n)
            .map(|i| DVec2::from_angle(TAU * i as f64 / n as f64) * radii[i])
            .collect();
        let exact: f64 = (0..n).map(|i| 0.5 * p[i].perp_dot(p[(i + 1) % n])).sum();
        // Inside the inscribed circle only when the polygon has enough sides.
        if n >= 8 {
            p.extend(inner.iter().map(|&(x, y)| v(x, y)));
        }
        let segs = closed(0, n as u32);
        let c = triangulate(&p, &segs).unwrap();
        well_formed(&p, &c);
        prop_assert!((inside_area(&p, &c) - exact).abs() < 1e-8);
        let e = edges(&c);
        prop_assert!(segs.iter().all(|&[a, b]| e.contains(&(a.min(b), a.max(b)))));
        // Delaunay away from constraints: across every free edge the far
        // vertex is outside the circle.
        let fixed: BTreeSet<_> = segs.iter().map(|&[a, b]| (a.min(b), a.max(b))).collect();
        for &t in &c.triangles {
            for &u in &c.triangles {
                let shared: Vec<u32> = u.iter().copied().filter(|i| t.contains(i)).collect();
                if shared.len() == 2 && !fixed.contains(&(shared[0].min(shared[1]), shared[0].max(shared[1]))) {
                    let far = u.iter().copied().find(|i| !t.contains(i)).unwrap();
                    let [a, b, d] = t.map(|i| p[i as usize]);
                    prop_assert!(incircle(a, b, d, p[far as usize]) != Sign::Positive);
                }
            }
        }
    }
}
