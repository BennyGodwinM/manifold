//! Flange: a revolved profile (flange, hub and bore), six bolt holes by
//! circular pattern, a keyway through the bore, chamfers on both rim edges.
//!
//! By hand, with bore radius rb, rim radius ro, flange thickness tf, hub
//! radius rh and length h:
//! shaft    pi ((ro^2 - rb^2) tf + (rh^2 - rb^2) (h - tf))
//! hole     - pi (d/2)^2 tf each, n of them
//! keyway   - h integral_{-a}^{a} (f - sqrt(rb^2 - y^2)) dy
//!          = h (2 a f - a sqrt(rb^2 - a^2) - rb^2 asin(a / rb)),
//!          a half the width, f = rb + depth its flat from the axis
//! chamfer  - 2 (2 pi (ro - c/3) c^2 / 2)  (Pappus)
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod acceptance;

use std::f64::consts::PI;

use acceptance::{Built, build};
use serde_json::json;

#[derive(Clone, Copy)]
struct P {
    rb: f64,
    ro: f64,
    tf: f64,
    rh: f64,
    h: f64,
    d: f64,
    n: u32,
    kw: f64,
    kt: f64,
    c: f64,
}

const P0: P = P {
    rb: 15.0,
    ro: 50.0,
    tf: 12.0,
    rh: 25.0,
    h: 40.0,
    d: 9.0,
    n: 6,
    kw: 8.0,
    kt: 3.3,
    c: 1.5,
};

impl P {
    fn shaft(self) -> f64 {
        let flange = (self.ro.powi(2) - self.rb.powi(2)) * self.tf;
        let hub = (self.rh.powi(2) - self.rb.powi(2)) * (self.h - self.tf);
        PI * (flange + hub)
    }
    fn hole(self) -> f64 {
        PI * (self.d / 2.0).powi(2) * self.tf
    }
    fn keyway(self) -> f64 {
        let (a, f) = (self.kw / 2.0, self.rb + self.kt);
        let arc = a * (self.rb * self.rb - a * a).sqrt() + self.rb.powi(2) * (a / self.rb).asin();
        (2.0 * a * f - arc) * self.h
    }
    fn chamfers(self) -> f64 {
        2.0 * PI * self.c * self.c * (self.ro - self.c / 3.0)
    }
    fn stages(self) -> [f64; 5] {
        let shaft = self.shaft();
        let one = shaft - self.hole();
        let all = shaft - f64::from(self.n) * self.hole();
        let keyed = all - self.keyway();
        [shaft, one, all, keyed, keyed - self.chamfers()]
    }
    fn whole(self) -> f64 {
        self.stages()[4]
    }
}

fn built() -> Built {
    build("flange", &P0.stages())
}

#[test]
fn flange_builds() {
    built();
}

#[test]
fn flange_parametric_change() {
    let mut part = built();
    let p = P {
        n: 8,
        ro: 60.0,
        kw: 10.0,
        tf: 15.0,
        ..P0
    };
    part.set("BoltCount", json!(8));
    part.set("FlangeD", json!("120mm"));
    part.set("KeyW", json!("10mm"));
    part.set("FlangeT", json!("15mm"));
    part.expect(p.whole(), "8 bolts, D 120, key 10, T 15");
}

#[test]
fn flange_suppress() {
    let mut part = built();
    let whole = P0.whole();
    // The circular pattern: one bolt hole remains.
    part.suppress(2, whole + f64::from(P0.n - 1) * P0.hole(), whole);
}

#[test]
fn flange_undo_redo() {
    built().undo_redo(P0.whole());
}

#[test]
fn flange_save_reopen() {
    built().save_reopen(P0.whole());
}

/// A fillet of radius 3 where the hub meets the flange face: its section
/// (1 - pi/4) r^2 has its centroid m outside the hub, a m = (5/6 - pi/4) r^3,
/// and runs round 2 pi (rh + m).
#[test]
fn flange_fillets_the_hub_root() {
    let mut part = built();
    let r = 3.0_f64;
    let a = (1.0 - PI / 4.0) * r * r;
    let moment = (5.0 / 6.0 - PI / 4.0) * r.powi(3);
    let added = 2.0 * PI * (a * P0.rh + moment);
    let want = P0.whole() + added;
    let shaft = part.made[0];
    let edge = json!({ "node": part.made[4], "edge": { "faces": [
        { "feature": shaft, "role": "side", "element": 8 },
        { "feature": shaft, "role": "side", "element": 9 } ] } });
    part.feature("part.fillet", json!({ "edges": [edge], "radius": r }), want);
    let back = [
        f64::from(P0.n - 1) * P0.hole(),
        P0.keyway(),
        P0.chamfers(),
        -added,
    ];
    for (k, change) in (2..).zip(back) {
        part.suppress(k, want + change, want);
    }
    part.undo_redo(want);
    part.save_reopen(want);
}
