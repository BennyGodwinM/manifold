//! Every constraint type: analytic Jacobian against central differences, and a
//! solve from a perturbed start.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use mf_math::{DVec2, Tol};

use super::build::build;
use super::forms::Ctx;
use super::{SolverOptions, Status};
use crate::constraint::ConstraintKind as K;
use crate::entity::EntityId;
use crate::sketch::Sketch;

/// Small deterministic generator.
struct Rng(u64);

impl Rng {
    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        lo + (hi - lo) * (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

struct Scene<'a> {
    s: Sketch,
    rng: &'a mut Rng,
}

impl Scene<'_> {
    fn at(&mut self, x: f64, y: f64) -> EntityId {
        let p = DVec2::new(x + self.rng.range(-3.0, 3.0), y + self.rng.range(-3.0, 3.0));
        self.s.add_point(p).unwrap()
    }

    fn line(&mut self, x: f64, y: f64) -> EntityId {
        let a = self.at(x, y);
        let b = self.at(x + 12.0, y + 5.0);
        self.s.add_line(a, b).unwrap()
    }

    fn circle(&mut self, x: f64, y: f64, r: f64) -> EntityId {
        let c = self.at(x, y);
        let r = r + self.rng.range(-0.5, 0.5);
        self.s.add_circle(c, r).unwrap()
    }

    /// Arc with both ends on one circle.
    fn arc(&mut self, x: f64, y: f64, r: f64) -> (EntityId, [EntityId; 2]) {
        let c = self.at(x, y);
        let at = self.s.point(c).unwrap();
        let a0 = self.rng.range(-3.0, 3.0);
        let a = self.s.add_point(at + r * DVec2::from_angle(a0)).unwrap();
        let b = self
            .s
            .add_point(at + r * DVec2::from_angle(a0 + 2.0))
            .unwrap();
        (self.s.add_arc(c, a, b, true).unwrap(), [a, b])
    }

    fn ellipse(&mut self) -> EntityId {
        let c = self.at(3.0, 4.0);
        let angle = self.rng.range(-1.0, 1.0);
        self.s.add_ellipse(c, 8.0, 5.0, angle).unwrap()
    }
}

const CASES: usize = 40;

fn scene(case: usize, sc: &mut Scene<'_>) -> Vec<K> {
    let value = sc.rng.range(6.0, 14.0);
    match case {
        0 => {
            let (a, b) = (sc.at(0.0, 0.0), sc.at(9.0, 4.0));
            vec![K::Coincident { a, b }]
        }
        1 => {
            let (a, b) = (sc.at(5.0, 9.0), sc.line(0.0, 0.0));
            vec![K::Coincident { a, b }]
        }
        2 => {
            let (a, b) = (sc.at(15.0, 9.0), sc.circle(0.0, 0.0, 9.0));
            vec![K::Coincident { a: b, b: a }]
        }
        3 => {
            let (a, b) = (sc.at(15.0, 9.0), sc.arc(0.0, 0.0, 9.0).0);
            vec![K::Coincident { a, b }]
        }
        4 => {
            let (a, b) = (sc.at(12.0, 11.0), sc.ellipse());
            vec![K::Coincident { a, b }]
        }
        5 => vec![K::Horizontal {
            line: sc.line(0.0, 0.0),
        }],
        6 => vec![K::Vertical {
            line: sc.line(0.0, 0.0),
        }],
        7..=9 | 17 => {
            let (a, b) = (sc.line(0.0, 0.0), sc.line(4.0, 14.0));
            vec![match case {
                7 => K::Parallel { a, b },
                8 => K::Perpendicular { a, b },
                9 => K::Collinear { a, b },
                _ => K::EqualLength { a, b },
            }]
        }
        10 => {
            let (a, b) = (sc.line(0.0, 0.0), sc.circle(5.0, 14.0, 7.0));
            vec![K::Tangent { a, b }]
        }
        11 => {
            let (a, b) = (sc.arc(5.0, -14.0, 7.0).0, sc.line(0.0, 0.0));
            vec![K::Tangent { a, b }]
        }
        12 => {
            let (a, b) = (sc.circle(0.0, 0.0, 6.0), sc.circle(18.0, 3.0, 4.0));
            vec![K::Tangent { a, b }]
        }
        13 => {
            let (a, b) = (sc.circle(0.0, 0.0, 16.0), sc.circle(7.0, 3.0, 4.0));
            vec![K::Tangent { a, b }]
        }
        14 => {
            let (a, b) = (sc.arc(0.0, 0.0, 9.0).0, sc.arc(22.0, 3.0, 6.0).0);
            vec![K::Tangent { a, b }]
        }
        15 => {
            // Line leaving an arc at its end point.
            let (arc, [_, end]) = sc.arc(0.0, 0.0, 9.0);
            let far = sc.at(20.0, 20.0);
            let line = sc.s.add_line(end, far).unwrap();
            vec![K::Tangent { a: line, b: arc }]
        }
        16 => {
            // Two arcs sharing an end point.
            let (a, [_, end]) = sc.arc(0.0, 0.0, 9.0);
            let p = sc.s.point(end).unwrap();
            let c = sc.at(p.x + 8.0, p.y + 2.0);
            let r = sc.s.point(c).unwrap().distance(p);
            let q = sc.s.point(c).unwrap() + DVec2::new(0.0, -r);
            let q = sc.s.add_point(q).unwrap();
            let b = sc.s.add_arc(c, end, q, false).unwrap();
            vec![K::Tangent { a, b }]
        }
        18 => {
            let (a, b) = (sc.circle(0.0, 0.0, 6.0), sc.arc(9.0, 3.0, 4.0).0);
            vec![K::Concentric { a, b }]
        }
        19 => {
            let (a, b) = (sc.circle(0.0, 0.0, 6.0), sc.arc(19.0, 3.0, 4.0).0);
            vec![K::EqualRadius { a, b }]
        }
        20 => {
            let (a, b) = (sc.at(2.0, 12.0), sc.at(14.0, -6.0));
            let line = sc.line(0.0, 0.0);
            vec![K::Symmetric { a, b, line }]
        }
        21 => {
            let (point, line) = (sc.at(5.0, 9.0), sc.line(0.0, 0.0));
            vec![K::Midpoint { point, line }]
        }
        22..=27 => {
            let entity = match case {
                22 => sc.at(1.0, 2.0),
                23 => sc.line(0.0, 0.0),
                24 => sc.circle(2.0, 2.0, 5.0),
                25 => sc.arc(2.0, 2.0, 5.0).0,
                26 => sc.ellipse(),
                _ => {
                    let p = [sc.at(0.0, 0.0), sc.at(10.0, 5.0), sc.at(20.0, 0.0)];
                    sc.s.add_spline(&p).unwrap()
                }
            };
            vec![K::Fix {
                entity,
                values: Vec::new(),
            }]
        }
        28 => {
            let (a, b) = (sc.at(0.0, 0.0), sc.at(9.0, 4.0));
            vec![K::Distance { a, b, value }]
        }
        29 => {
            let (point, line) = (sc.at(5.0, 14.0), sc.line(0.0, 0.0));
            vec![K::PointLineDistance { point, line, value }]
        }
        30 | 31 => {
            let (a, b) = (sc.at(0.0, 0.0), sc.at(11.0, -9.0));
            vec![if case == 30 {
                K::HorizontalDistance { a, b, value }
            } else {
                K::VerticalDistance { a, b, value }
            }]
        }
        32 => vec![K::Length {
            line: sc.line(0.0, 0.0),
            value,
        }],
        33 => {
            let (a, b) = (sc.line(0.0, 0.0), sc.line(4.0, 14.0));
            let value = sc.rng.range(-2.5, 2.5);
            vec![K::Angle { a, b, value }]
        }
        34..=37 => {
            let curve = if case < 36 {
                sc.circle(0.0, 0.0, 5.0)
            } else {
                sc.arc(0.0, 0.0, 5.0).0
            };
            vec![if case.is_multiple_of(2) {
                K::Radius { curve, value }
            } else {
                K::Diameter { curve, value }
            }]
        }
        38 => {
            // Line joined to an arc end by a coincidence instead of an id.
            let (arc, [a, _]) = sc.arc(0.0, 0.0, 9.0);
            let line = sc.line(10.0, 0.0);
            let (start, _) = sc.s.line_ends(line).unwrap();
            vec![
                K::Coincident { a, b: start },
                K::Tangent { a: arc, b: line },
            ]
        }
        _ => {
            // Circles joined at a point lying on both.
            let (a, b) = (sc.circle(0.0, 0.0, 6.0), sc.circle(10.0, 2.0, 5.0));
            let p = sc.at(5.0, 1.0);
            vec![
                K::Coincident { a: p, b: a },
                K::Coincident { a: p, b },
                K::Tangent { a, b },
            ]
        }
    }
}

#[test]
fn jacobians_match_central_differences() {
    let tol = Tol::default();
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for case in 0..CASES {
        for round in 0..30 {
            let mut sc = Scene {
                s: Sketch::new(),
                rng: &mut rng,
            };
            for kind in scene(case, &mut sc) {
                sc.s.add_constraint(kind).unwrap();
            }
            // Arc closures and fixes are only interesting off their solution.
            let mut s = sc.s;
            let sys = build(&s, &tol).unwrap();
            let x: Vec<f64> = sys
                .params
                .x
                .iter()
                .map(|v| v + rng.range(-0.3, 0.3))
                .collect();
            for (i, eq) in sys.eqs.iter().enumerate() {
                let mut ctx = Ctx::new(&x);
                let d = eq.form.eval(&mut ctx);
                for slot in 0..ctx.used {
                    let v = ctx.vars[slot];
                    let h = 1e-6 * x[v].abs().max(1.0);
                    let (mut up, mut down) = (x.clone(), x.clone());
                    up[v] += h;
                    down[v] -= h;
                    let fd = (sys.residual(i, &up) - sys.residual(i, &down)) / (up[v] - down[v]);
                    let an = eq.weight * d.g[slot];
                    let scale = an.abs().max(fd.abs()).max(1.0);
                    assert!(
                        (an - fd).abs() <= 1e-6 * scale,
                        "case {case} round {round} eq {i} var {v}: {an} vs {fd} ({:?})",
                        eq.form
                    );
                }
            }
            s.constraints.clear();
        }
    }
}

#[test]
fn every_constraint_solves_from_a_perturbed_start() {
    let tol = Tol::default();
    let o = SolverOptions::default();
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    for case in 0..CASES {
        for round in 0..25 {
            let mut sc = Scene {
                s: Sketch::new(),
                rng: &mut rng,
            };
            for kind in scene(case, &mut sc) {
                sc.s.add_constraint(kind).unwrap();
            }
            let mut s = sc.s;
            let first = s.solve(&tol, &o).unwrap();
            assert_eq!(
                first.status,
                Status::Solved,
                "case {case}/{round}: {first:?}"
            );
            let points: Vec<(EntityId, DVec2)> = s
                .entities()
                .filter_map(|(id, _)| s.point(id).ok().map(|p| (id, p)))
                .collect();
            for (id, p) in points {
                let d = DVec2::new(rng.range(-0.4, 0.4), rng.range(-0.4, 0.4));
                s.set_point(id, p + d).unwrap();
            }
            let again = s.solve(&tol, &o).unwrap();
            assert_eq!(
                again.status,
                Status::Solved,
                "case {case}/{round}: {again:?}"
            );
            let sys = build(&s, &tol).unwrap();
            for i in 0..sys.eqs.len() {
                let r = sys.residual(i, &sys.params.x).abs();
                assert!(r <= tol.linear, "case {case}/{round} eq {i}: {r}");
            }
        }
    }
}
