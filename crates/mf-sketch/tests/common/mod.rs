//! Sketch builders shared by the tests.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use mf_math::{DVec2, Tol};
use mf_sketch::{
    ConstraintId, ConstraintKind as K, EntityId, Sketch, SolveReport, SolverOptions, Status,
};

pub fn pt(s: &mut Sketch, x: f64, y: f64) -> EntityId {
    s.add_point(DVec2::new(x, y)).unwrap()
}

pub fn segment(s: &mut Sketch, a: (f64, f64), b: (f64, f64)) -> (EntityId, [EntityId; 2]) {
    let (p, q) = (pt(s, a.0, a.1), pt(s, b.0, b.1));
    (s.add_line(p, q).unwrap(), [p, q])
}

pub fn con(s: &mut Sketch, k: K) -> ConstraintId {
    s.add_constraint(k).unwrap()
}

pub fn solve(s: &mut Sketch) -> SolveReport {
    s.solve(&Tol::default(), &SolverOptions::default()).unwrap()
}

pub fn diagnose(s: &Sketch) -> SolveReport {
    s.diagnose(&Tol::default(), &SolverOptions::default())
        .unwrap()
}

pub fn solved(s: &mut Sketch) -> SolveReport {
    let r = solve(s);
    assert_eq!(r.status, Status::Solved, "{r:?}");
    r
}

/// Rectangle of four lines with their own end points joined by coincidences
/// (16 parameters, 8 equations), then horizontal and vertical sides (4).
pub struct Rect {
    pub lines: [EntityId; 4],
    /// Start and end of each line: bottom, right, top, left.
    pub ends: [[EntityId; 2]; 4],
}

pub fn rectangle(s: &mut Sketch, x: f64, y: f64, w: f64, h: f64) -> Rect {
    let c = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
    let made: Vec<_> = (0..4).map(|i| segment(s, c[i], c[(i + 1) % 4])).collect();
    let r = Rect {
        lines: std::array::from_fn(|i| made[i].0),
        ends: std::array::from_fn(|i| made[i].1),
    };
    for i in 0..4 {
        let (a, b) = (r.ends[i][1], r.ends[(i + 1) % 4][0]);
        con(s, K::Coincident { a, b });
    }
    con(s, K::Horizontal { line: r.lines[0] });
    con(s, K::Vertical { line: r.lines[1] });
    con(s, K::Horizontal { line: r.lines[2] });
    con(s, K::Vertical { line: r.lines[3] });
    r
}

/// Slot along x: two lines sharing their ends with two arcs, tangent.
pub struct Slot {
    pub lines: [EntityId; 2],
    pub arcs: [EntityId; 2],
    pub centres: [EntityId; 2],
}

pub fn slot(s: &mut Sketch, length: f64, r: f64) -> Slot {
    let c1 = pt(s, 0.0, 0.0);
    let c2 = pt(s, length, 0.0);
    let p1 = pt(s, 0.0, -r);
    let p2 = pt(s, length, -r);
    let p3 = pt(s, length, r);
    let p4 = pt(s, 0.0, r);
    let lines = [s.add_line(p1, p2).unwrap(), s.add_line(p3, p4).unwrap()];
    let arcs = [
        s.add_arc(c2, p2, p3, true).unwrap(),
        s.add_arc(c1, p4, p1, true).unwrap(),
    ];
    for l in lines {
        for a in arcs {
            con(s, K::Tangent { a: l, b: a });
        }
    }
    Slot {
        lines,
        arcs,
        centres: [c1, c2],
    }
}
