//! The degree-of-freedom count against the dense reference, and at singular
//! positions.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use mf_math::linalg::svd::row_dependencies;
use mf_math::{DVec2, Tol};
use proptest::prelude::*;

use super::build::build;
use super::{EntityStatus, SolveReport, SolverOptions};
use crate::constraint::{ConstraintId, ConstraintKind as K};
use crate::entity::EntityId;
use crate::sketch::Sketch;

fn diagnose(s: &Sketch) -> SolveReport {
    // Solving from a singular position must not fail either.
    s.clone()
        .solve(&Tol::default(), &SolverOptions::default())
        .unwrap();
    let r = s
        .diagnose(&Tol::default(), &SolverOptions::default())
        .unwrap();
    assert!(r.rank_confirmed);
    r
}

/// Free parameters less the rank of the dense Jacobian of all equations that
/// have a derivative.
fn reference_dof(s: &Sketch) -> usize {
    let (tol, o) = (Tol::default(), SolverOptions::default());
    let sys = build(s, &tol).unwrap();
    let x = &sys.params.x;
    let n = x.len();
    let mut dense = Vec::new();
    let mut m = 0;
    for cluster in &sys.clusters {
        for &i in &cluster.eqs {
            let grad = sys.row(i, x).1;
            let norm = grad.iter().map(|g| g.1 * g.1).sum::<f64>().sqrt();
            if sys.singular(i, x) || norm <= o.zero_gradient {
                continue;
            }
            let mut row = vec![0.0; n];
            for (c, v) in grad {
                row[cluster.vars[c]] = v / norm;
            }
            dense.extend(row);
            m += 1;
        }
    }
    let free = sys.params.locked.iter().filter(|&&l| !l).count();
    let d = row_dependencies(&dense, m, n, o.rank_tolerance, o.dependency_tolerance).unwrap();
    free - d.rank
}

fn point(s: &mut Sketch, x: f64, y: f64) -> EntityId {
    s.add_point(DVec2::new(x, y)).unwrap()
}

fn line(s: &mut Sketch, a: (f64, f64), b: (f64, f64)) -> EntityId {
    let (p, q) = (point(s, a.0, a.1), point(s, b.0, b.1));
    s.add_line(p, q).unwrap()
}

fn con(s: &mut Sketch, k: K) -> ConstraintId {
    s.add_constraint(k).unwrap()
}

/// Points on a coarse grid (so that coincidences, collinearity and zero
/// lengths happen), lines and circles on them, and random constraints.
fn random_sketch(
    points: &[(i8, i8)],
    lines: &[(usize, usize)],
    circles: &[(usize, u8)],
    constraints: &[(u8, usize, usize, usize)],
) -> Sketch {
    let mut s = Sketch::new();
    let p: Vec<EntityId> = points
        .iter()
        .map(|&(x, y)| point(&mut s, 5.0 * f64::from(x), 5.0 * f64::from(y)))
        .collect();
    let l: Vec<EntityId> = lines
        .iter()
        .filter_map(|&(a, b)| s.add_line(p[a % p.len()], p[b % p.len()]).ok())
        .collect();
    let c: Vec<EntityId> = circles
        .iter()
        .map(|&(at, r)| s.add_circle(p[at % p.len()], f64::from(r)).unwrap())
        .collect();
    for &(kind, i, j, k) in constraints {
        let (a, b) = (p[i % p.len()], p[j % p.len()]);
        let line = |n: usize| l.get(n % l.len().max(1)).copied().unwrap_or(a);
        let circle = |n: usize| c.get(n % c.len().max(1)).copied().unwrap_or(a);
        let value = 5.0 * (k % 4) as f64;
        let kind = match kind % 16 {
            0 => K::Coincident { a, b },
            1 => K::Coincident { a, b: line(j) },
            2 => K::Coincident { a, b: circle(j) },
            3 => K::Horizontal { line: line(i) },
            4 => K::Parallel {
                a: line(i),
                b: line(j),
            },
            5 => K::Perpendicular {
                a: line(i),
                b: line(j),
            },
            6 => K::EqualLength {
                a: line(i),
                b: line(j),
            },
            7 => K::Distance { a, b, value },
            8 => K::Tangent {
                a: line(i),
                b: circle(j),
            },
            9 => K::Midpoint {
                point: a,
                line: line(j),
            },
            10 => K::Collinear {
                a: line(i),
                b: line(j),
            },
            11 => K::Length {
                line: line(i),
                value,
            },
            12 => K::Symmetric {
                a,
                b,
                line: line(k),
            },
            13 => K::EqualRadius {
                a: circle(i),
                b: circle(j),
            },
            14 => K::HorizontalDistance { a, b, value },
            _ => K::Tangent {
                a: circle(i),
                b: circle(j),
            },
        };
        // Combinations of the wrong kinds are refused and skipped.
        let _ = s.add_constraint(kind);
    }
    s
}

fn agree(s: &Sketch) -> Result<(), TestCaseError> {
    let r = diagnose(s);
    prop_assert_eq!(r.degrees_of_freedom, reference_dof(s), "{:?} {:?}", s, r);
    for status in r.entities.values() {
        if let EntityStatus::Under { free } = *status {
            prop_assert!(free <= r.degrees_of_freedom);
        }
    }
    if r.degrees_of_freedom == 0 {
        prop_assert!(
            r.entities
                .values()
                .all(|e| !matches!(e, EntityStatus::Under { .. })),
            "movable entity at zero freedom"
        );
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn count_matches_the_dense_reference(
        points in prop::collection::vec((0i8..5, 0i8..5), 2..9),
        lines in prop::collection::vec((0usize..9, 0usize..9), 0..6),
        circles in prop::collection::vec((0usize..9, 1u8..9), 0..3),
        constraints in prop::collection::vec((0u8..16, 0usize..9, 0usize..9, 0usize..9), 0..16),
    ) {
        let mut s = random_sketch(&points, &lines, &circles, &constraints);
        agree(&s)?;
        // Again where the solver leaves it, often a special position.
        let _ = s.solve(&Tol::default(), &SolverOptions::default());
        agree(&s)?;
    }
}

#[test]
fn tangent_where_two_crossings_merge() {
    // A point on a line and on a circle that the line touches. Circle 3, line
    // 4, point 2 are 9 parameters; the circle and line with one tangency have
    // 6 freedoms and the contact point is then determined: 6. Written as a
    // plain distance this is singular (the count would read 7).
    let mut s = Sketch::new();
    let c = point(&mut s, 0.0, 0.0);
    let circle = s.add_circle(c, 5.0).unwrap();
    let l = line(&mut s, (-8.0, 5.0), (8.0, 5.0));
    let p = point(&mut s, 0.0, 5.0);
    con(&mut s, K::Coincident { a: p, b: l });
    con(&mut s, K::Coincident { a: p, b: circle });
    con(&mut s, K::Tangent { a: l, b: circle });
    let r = diagnose(&s);
    assert_eq!(r.degrees_of_freedom, 6);
    assert!(r.redundant.is_empty() && r.degenerate.is_empty(), "{r:?}");
}

#[test]
fn tangent_between_coincident_circles() {
    // Internal and external contact merge into "everywhere": the distance of
    // the centres has no direction. Two circles, 6 parameters; the tangency
    // cannot act here and is reported, not counted: 6.
    let mut s = Sketch::new();
    let (c, d) = (point(&mut s, 1.0, 1.0), point(&mut s, 1.0, 1.0));
    let a = s.add_circle(c, 4.0).unwrap();
    let b = s.add_circle(d, 4.0).unwrap();
    let t = con(&mut s, K::Tangent { a, b });
    let r = diagnose(&s);
    assert_eq!(r.degrees_of_freedom, 6);
    assert_eq!(r.degenerate, vec![t]);
    assert!(r.redundant.is_empty());
}

#[test]
fn flat_triangle() {
    // Sides 4, 6 and 10 on one straight line. The three gradients all lie
    // along that line, so to first order only two act: 6 - 2 = 4 (the middle
    // point can leave the line at first order). The third is not redundant,
    // since anywhere off the line it does remove a freedom: degenerate.
    let mut s = Sketch::new();
    let p = [
        point(&mut s, 0.0, 0.0),
        point(&mut s, 4.0, 0.0),
        point(&mut s, 10.0, 0.0),
    ];
    con(
        &mut s,
        K::Distance {
            a: p[0],
            b: p[1],
            value: 4.0,
        },
    );
    con(
        &mut s,
        K::Distance {
            a: p[1],
            b: p[2],
            value: 6.0,
        },
    );
    let third = con(
        &mut s,
        K::Distance {
            a: p[0],
            b: p[2],
            value: 10.0,
        },
    );
    let r = diagnose(&s);
    assert_eq!(r.degrees_of_freedom, 4);
    assert_eq!(r.degenerate, vec![third]);
    assert!(r.redundant.is_empty() && r.conflicting.is_empty());

    // Barely off the line (by 1 nm) the rank is doubtful and the dense
    // reference decides; it must say the same.
    s.set_point(p[1], DVec2::new(4.0, 1e-9)).unwrap();
    let r = diagnose(&s);
    assert_eq!(r.degrees_of_freedom, reference_dof(&s));
    assert_eq!(r.degrees_of_freedom, 4);
}

#[test]
fn parallel_with_a_zero_length_line() {
    // A line without length has no direction: nothing to make parallel. All 8
    // parameters stay free and the constraint is reported as unable to act.
    let mut s = Sketch::new();
    let a = line(&mut s, (2.0, 2.0), (2.0, 2.0));
    let b = line(&mut s, (0.0, 0.0), (7.0, 3.0));
    let k = con(&mut s, K::Parallel { a, b });
    let r = diagnose(&s);
    assert_eq!(r.degrees_of_freedom, 8);
    assert_eq!(r.degenerate, vec![k]);
}

#[test]
fn point_on_a_zero_length_line() {
    // There is no line to lie on: point 2 + line ends 4, all free.
    let mut s = Sketch::new();
    let l = line(&mut s, (2.0, 2.0), (2.0, 2.0));
    let p = point(&mut s, 5.0, 1.0);
    let k = con(&mut s, K::Coincident { a: p, b: l });
    let r = diagnose(&s);
    assert_eq!(r.degrees_of_freedom, 6);
    assert_eq!(r.degenerate, vec![k]);
    assert_eq!(r.entities[&p], EntityStatus::Under { free: 2 });
}

#[test]
fn angle_of_zero_and_pi() {
    // The angle equation is regular at both: one freedom of 8 goes.
    for (end, value) in [(9.0, 0.0), (-9.0, std::f64::consts::PI)] {
        let mut s = Sketch::new();
        let a = line(&mut s, (0.0, 0.0), (9.0, 0.0));
        let b = line(&mut s, (0.0, 4.0), (end, 4.0));
        con(&mut s, K::Angle { a, b, value });
        let r = diagnose(&s);
        assert_eq!(r.degrees_of_freedom, 7, "{value}");
        assert!(r.degenerate.is_empty() && r.redundant.is_empty());
    }
}

#[test]
fn equal_length_on_zero_length_segments() {
    // Length is not differentiable at zero; counting the convention the solver
    // uses to push ends apart would remove a freedom that is not removed. 8.
    let mut s = Sketch::new();
    let a = line(&mut s, (1.0, 1.0), (1.0, 1.0));
    let b = line(&mut s, (3.0, 1.0), (3.0, 1.0));
    let k = con(&mut s, K::EqualLength { a, b });
    let r = diagnose(&s);
    assert_eq!(r.degrees_of_freedom, 8);
    assert_eq!(r.degenerate, vec![k]);
}

#[test]
fn a_real_repeat_stays_redundant() {
    // Concentric circles on one centre point: void everywhere, not only here.
    let mut s = Sketch::new();
    let c = point(&mut s, 1.0, 1.0);
    let a = s.add_circle(c, 2.0).unwrap();
    let b = s.add_circle(c, 4.0).unwrap();
    let k = con(&mut s, K::Concentric { a, b });
    let r = diagnose(&s);
    assert_eq!(r.redundant, vec![k]);
    assert!(r.degenerate.is_empty());
}
