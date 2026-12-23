//! Property tests: perturbed sketches, dragging, serde and hostile input.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use mf_math::{DVec2, Tol};
use mf_sketch::{ConstraintKind as K, EntityId, Sketch, SolverOptions, Status};
use proptest::prelude::*;

#[derive(Debug, Clone)]
enum Part {
    Rect { w: f64, h: f64, sized: bool },
    Slot { length: f64, r: f64, sized: bool },
    Circle { r: f64, sized: bool },
    Triangle { a: f64, b: f64 },
}

fn part() -> impl Strategy<Value = Part> {
    let d = 6.0f64..30.0;
    prop_oneof![
        (d.clone(), d.clone(), any::<bool>()).prop_map(|(w, h, sized)| Part::Rect { w, h, sized }),
        (d.clone(), d.clone(), any::<bool>()).prop_map(|(length, r, sized)| Part::Slot {
            length,
            r,
            sized
        }),
        (d.clone(), any::<bool>()).prop_map(|(r, sized)| Part::Circle { r, sized }),
        (d.clone(), d).prop_map(|(a, b)| Part::Triangle { a, b }),
    ]
}

/// A sketch whose constraints are all met as built.
fn satisfied(parts: &[Part]) -> Sketch {
    let mut s = Sketch::new();
    let mut previous: Option<EntityId> = None;
    for (i, part) in parts.iter().enumerate() {
        let x = 80.0 * i as f64;
        let anchor = match *part {
            Part::Rect { w, h, sized } => {
                let r = rectangle(&mut s, x, 0.0, w, h);
                if sized {
                    con(
                        &mut s,
                        K::Length {
                            line: r.lines[0],
                            value: w,
                        },
                    );
                    con(
                        &mut s,
                        K::Length {
                            line: r.lines[1],
                            value: h,
                        },
                    );
                }
                r.ends[0][0]
            }
            Part::Slot { length, r, sized } => {
                let k = slot(&mut s, length, r);
                // Move it into place.
                let points: Vec<EntityId> = k
                    .arcs
                    .iter()
                    .flat_map(|&a| s.entity(a).unwrap().geometry.points())
                    .collect();
                for p in points {
                    let at = s.point(p).unwrap();
                    s.set_point(p, at + DVec2::new(x, 0.0)).unwrap();
                }
                if sized {
                    con(
                        &mut s,
                        K::Radius {
                            curve: k.arcs[0],
                            value: r,
                        },
                    );
                    con(
                        &mut s,
                        K::EqualRadius {
                            a: k.arcs[0],
                            b: k.arcs[1],
                        },
                    );
                }
                k.centres[0]
            }
            Part::Circle { r, sized } => {
                let c = pt(&mut s, x, 3.0);
                let curve = s.add_circle(c, r).unwrap();
                if sized {
                    con(
                        &mut s,
                        K::Diameter {
                            curve,
                            value: 2.0 * r,
                        },
                    );
                }
                c
            }
            Part::Triangle { a, b } => {
                let p = [pt(&mut s, x, 0.0), pt(&mut s, x + a, 0.0), pt(&mut s, x, b)];
                for (i, value) in [a, a.hypot(b), b].into_iter().enumerate() {
                    let line = s.add_line(p[i], p[(i + 1) % 3]).unwrap();
                    con(&mut s, K::Length { line, value });
                }
                p[0]
            }
        };
        if let Some(q) = previous {
            let (a, b) = (s.point(q).unwrap(), s.point(anchor).unwrap());
            con(
                &mut s,
                K::HorizontalDistance {
                    a: q,
                    b: anchor,
                    value: (b.x - a.x).abs(),
                },
            );
        }
        previous = Some(anchor);
    }
    s
}

fn points(s: &Sketch) -> Vec<(EntityId, DVec2)> {
    s.entities()
        .filter_map(|(id, _)| s.point(id).ok().map(|p| (id, p)))
        .collect()
}

/// Every dimension reads its value; coincident points coincide.
fn assert_holds(s: &Sketch) {
    let r = diagnose(s);
    assert_eq!(r.status, Status::Solved, "{r:?}");
    for (id, c) in s.constraints() {
        if let Some(v) = c.kind.value() {
            assert!((s.measure(id).unwrap() - v).abs() < 1e-4);
        }
        if let K::Coincident { a, b } = c.kind
            && let (Ok(p), Ok(q)) = (s.point(a), s.point(b))
        {
            assert!(p.distance(q) < 1e-4);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn perturbed_sketches_solve(
        parts in prop::collection::vec(part(), 1..5),
        noise in prop::collection::vec((-0.8f64..0.8, -0.8f64..0.8), 64),
    ) {
        let mut s = satisfied(&parts);
        assert_holds(&s);
        for (i, (id, p)) in points(&s).into_iter().enumerate() {
            let (x, y) = noise[i % noise.len()];
            s.set_point(id, p + DVec2::new(x, y)).unwrap();
        }
        let r = solve(&mut s);
        prop_assert_eq!(r.status, Status::Solved, "{:?}", r);
        prop_assert!(r.residual < 1e-4);
        assert_holds(&s);
    }

    #[test]
    fn dragging_keeps_constraints(
        parts in prop::collection::vec(part(), 1..4),
        which in any::<prop::sample::Index>(),
        dx in -15.0f64..15.0,
        dy in -15.0f64..15.0,
    ) {
        let mut s = satisfied(&parts);
        let all = points(&s);
        let (id, p) = all[which.index(all.len())];
        let target = p + DVec2::new(dx, dy);
        let r = s.drag(id, target, &Tol::default(), &SolverOptions::default()).unwrap();
        prop_assert_eq!(r.status, Status::Solved, "{:?}", r);
        // Never further from the target than it started.
        prop_assert!(s.point(id).unwrap().distance(target) <= p.distance(target) + 1e-9);
        assert_holds(&s);
    }

    #[test]
    fn serde_round_trip_is_exact(parts in prop::collection::vec(part(), 0..4)) {
        let mut s = satisfied(&parts);
        let p = pt(&mut s, 0.1 + 0.2, 1.0 / 3.0);
        con(&mut s, K::Fix { entity: p, values: vec![] });
        let extra = pt(&mut s, 0.0, 0.0);
        s.remove_entity(extra).unwrap();
        let text = serde_json::to_string(&s).unwrap();
        let back: Sketch = serde_json::from_str(&text).unwrap();
        prop_assert_eq!(&back, &s);
        prop_assert_eq!(serde_json::to_string(&back).unwrap(), text);
    }

    #[test]
    fn arbitrary_bytes_never_panic(bytes in prop::collection::vec(any::<u8>(), 0..300)) {
        let _ = serde_json::from_slice::<Sketch>(&bytes);
    }

    #[test]
    fn mutated_json_never_panics(
        parts in prop::collection::vec(part(), 1..3),
        edits in prop::collection::vec((any::<prop::sample::Index>(), any::<prop::sample::Index>()), 1..4),
    ) {
        const TOKENS: [&str; 10] = ["0", "1", "2", "7", "999", "-1", "1e308", "null", "true", "[]"];
        let mut text = serde_json::to_string(&satisfied(&parts)).unwrap();
        for (at, with) in edits {
            // Replace one number by another token.
            let starts: Vec<usize> = text
                .char_indices()
                .filter(|&(i, c)| c.is_ascii_digit()
                    && !text[..i].ends_with(|p: char| p.is_ascii_digit() || p == '.' || p == '-'))
                .map(|(i, _)| i)
                .collect();
            let from = starts[at.index(starts.len())];
            let to = text[from..]
                .find(|c: char| !(c.is_ascii_digit() || c == '.'))
                .map_or(text.len(), |n| from + n);
            text.replace_range(from..to, TOKENS[with.index(TOKENS.len())]);
        }
        if let Ok(mut s) = serde_json::from_str::<Sketch>(&text) {
            let tol = Tol::default();
            let _ = s.profiles(&tol);
            let _ = s.solve(&tol, &SolverOptions::default());
            for (id, _) in s.clone().constraints() {
                let _ = s.measure(id);
            }
        }
    }
}

#[test]
fn bad_documents_are_refused() {
    let mut s = Sketch::new();
    let (line, _) = segment(&mut s, (0.0, 0.0), (1.0, 0.0));
    con(&mut s, K::Horizontal { line });
    let good = serde_json::to_value(&s).unwrap();
    let load = |v: &serde_json::Value| serde_json::from_value::<Sketch>(v.clone());
    assert!(load(&good).is_ok());
    for (path, value) in [
        ("/entities/1/0", serde_json::json!(0)), // duplicate id
        ("/next_entity", serde_json::json!(1)),  // stale counter
        ("/entities/2/1/geometry/Line/end", serde_json::json!(9)), // dangling
        (
            "/constraints/0/1/kind/Horizontal/line",
            serde_json::json!(0),
        ), // wrong kind
        ("/entities/0/1/geometry/Point/at/0", serde_json::Value::Null),
    ] {
        let mut bad = good.clone();
        *bad.pointer_mut(path).unwrap() = value;
        assert!(load(&bad).is_err(), "{path}");
    }
}
