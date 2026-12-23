//! Lever: two bosses joined by tangent lines (sketch tangent constraints),
//! pad, a lightening recess with rounded corners, a bore in each boss, a
//! fillet round the top rim.
//! The recess corners are filleted in its sketch.
//!
//! By hand, boss radii r1, r2, centres c apart: the tangent points lie at the
//! angle q = acos((r1 - r2) / c) from the centre line, the tangent length is
//! s = sqrt(c^2 - (r1 - r2)^2), and
//! outline area  r1^2 (pi - q) + r2^2 q + (r1 + r2) s
//! perimeter     2 s + 2 (pi - q) r1 + 2 q r2
//! recess        - ((x1 - x0) 2 hw - (4 - pi) rc^2) d
//! bore          - pi (d/2)^2 t
//! rim fillet    the corner section a = (1 - pi/4) r^2 has its centroid
//!               m inside the wall, a m = (5/6 - pi/4) r^3; swept round the
//!               convex outline (Pappus) - (a perimeter - 2 pi a m)
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod acceptance;

use std::f64::consts::PI;

use acceptance::{Built, build};
use serde_json::{Value, json};

#[derive(Clone, Copy)]
struct P {
    r1: f64,
    r2: f64,
    c: f64,
    t: f64,
    bore: [f64; 2],
    x: [f64; 2],
    hw: f64,
    rc: f64,
    depth: f64,
    rim: f64,
}

const P0: P = P {
    r1: 20.0,
    r2: 12.0,
    c: 80.0,
    t: 12.0,
    bore: [16.0, 10.0],
    x: [26.0, 62.0],
    hw: 7.0,
    rc: 3.0,
    depth: 4.0,
    rim: 2.0,
};

impl P {
    fn q(self) -> f64 {
        ((self.r1 - self.r2) / self.c).acos()
    }
    fn s(self) -> f64 {
        (self.c.powi(2) - (self.r1 - self.r2).powi(2)).sqrt()
    }
    fn pad(self) -> f64 {
        let q = self.q();
        let area =
            self.r1.powi(2) * (PI - q) + self.r2.powi(2) * q + (self.r1 + self.r2) * self.s();
        area * self.t
    }
    fn recess(self) -> f64 {
        let sharp = (self.x[1] - self.x[0]) * 2.0 * self.hw;
        (sharp - (4.0 - PI) * self.rc * self.rc) * self.depth
    }
    fn bore(self, i: usize) -> f64 {
        PI * (self.bore[i] / 2.0).powi(2) * self.t
    }
    fn rim(self) -> f64 {
        let q = self.q();
        let perimeter = 2.0 * self.s() + 2.0 * (PI - q) * self.r1 + 2.0 * q * self.r2;
        let a = (1.0 - PI / 4.0) * self.rim.powi(2);
        let moment = (5.0 / 6.0 - PI / 4.0) * self.rim.powi(3);
        a * perimeter - 2.0 * PI * moment
    }
    fn stages(self) -> [f64; 5] {
        let pad = self.pad();
        let recessed = pad - self.recess();
        let b1 = recessed - self.bore(0);
        let b2 = b1 - self.bore(1);
        [pad, recessed, b1, b2, b2 - self.rim()]
    }
    fn whole(self) -> f64 {
        self.stages()[4]
    }
}

fn built() -> Built {
    build("lever", &P0.stages())
}

#[test]
fn lever_builds() {
    built();
}

#[test]
fn lever_parametric_change() {
    let mut part = built();
    let p = P {
        c: 100.0,
        r2: 14.0,
        rim: 3.0,
        t: 15.0,
        ..P0
    };
    part.set("Centre", json!("100mm"));
    part.set("R2", json!("14mm"));
    part.set("RimR", json!("3mm"));
    part.set("Thk", json!("15mm"));
    part.expect(p.whole(), "Centre 100, R2 14, RimR 3, Thk 15");
    part.set("RecessR", json!("5mm"));
    part.expect(P { rc: 5.0, ..p }.whole(), "RecessR 5");
}

#[test]
fn lever_suppress() {
    suppressing(built());
}

fn suppressing(mut part: Built) {
    let whole = P0.whole();
    // The bores were picked on the recessed solid, the rim fillet on the
    // bored one.
    let back = [P0.recess(), P0.bore(0), P0.bore(1), P0.rim()];
    for (k, change) in (1..).zip(back) {
        part.suppress(k, whole + change, whole);
    }
}

#[test]
fn lever_undo_redo() {
    built().undo_redo(P0.whole());
}

#[test]
fn lever_save_reopen() {
    built().save_reopen(P0.whole());
}

/// Section of a fillet of radius r in a right angle.
fn section(r: f64) -> f64 {
    (1.0 - PI / 4.0) * r * r
}

/// That section times the distance of its centroid from either wall.
fn moment(r: f64) -> f64 {
    (5.0 / 6.0 - PI / 4.0) * r.powi(3)
}

/// The rest of the rim fillets, all of radius 1: the bottom rim, the mouths of
/// both bores, the mouth and the floor edges of the recess. By Pappus the
/// section's centroid runs outside the outline at a mouth (a P + 2 pi a m) and
/// inside it on the floor (a P - 2 pi a m, material added).
#[test]
fn lever_fillets_every_rim() {
    let mut part = built();
    let p = P0;
    let face = |feature: u64, role: &str, element: u64| json!({ "feature": feature, "role": role, "element": element });
    let edge = |node: u64, a: Value, b: Value| json!({ "node": node, "edge": { "faces": [a, b] } });
    let [pad, pocket, bore1, bore2] = [part.made[0], part.made[1], part.made[2], part.made[3]];
    let q = P { rim: 1.0, ..p };
    let bottom = p.whole() - q.rim();
    let e = edge(
        part.made[4],
        face(pad, "start_cap", 0),
        face(pad, "side", 6),
    );
    let n = part.feature("part.fillet", json!({ "edges": [e], "radius": 1 }), bottom);

    let mouth = |d: f64| section(1.0) * PI * d + 2.0 * PI * moment(1.0);
    let bores = bottom - mouth(p.bore[0]) - mouth(p.bore[1]);
    let edges = [bore1, bore2].map(|b| edge(n, face(pad, "end_cap", 0), face(b, "side", 2)));
    let n = part.feature("part.fillet", json!({ "edges": edges, "radius": 1 }), bores);

    let round =
        2.0 * (p.x[1] - p.x[0] - 2.0 * p.rc) + 2.0 * (2.0 * p.hw - 2.0 * p.rc) + 2.0 * PI * p.rc;
    let lipped = bores - section(1.0) * round - 2.0 * PI * moment(1.0);
    let e = edge(n, face(pad, "end_cap", 0), face(pocket, "side", 4));
    let n = part.feature("part.fillet", json!({ "edges": [e], "radius": 1 }), lipped);

    let floored = lipped + section(1.0) * round - 2.0 * PI * moment(1.0);
    let e = edge(n, face(pocket, "start_cap", 0), face(pocket, "side", 4));
    part.feature("part.fillet", json!({ "edges": [e], "radius": 1 }), floored);

    part.suppress(4, floored + p.rim(), floored);
    part.suppress(5, floored + q.rim(), floored);
    part.suppress(
        7,
        floored + section(1.0) * round + 2.0 * PI * moment(1.0),
        floored,
    );
    part.suppress(
        8,
        floored - section(1.0) * round + 2.0 * PI * moment(1.0),
        floored,
    );
    part.undo_redo(floored);
    part.save_reopen(floored);
}
