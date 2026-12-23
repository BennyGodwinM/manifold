//! Stepped shaft: a shaft feature of four diameters, chamfers on both ends,
//! two retaining-ring grooves, a keyseat cut from a plane offset from the
//! axis, a cross hole.
//!
//! By hand:
//! shaft    pi sum r_i^2 l_i
//! chamfer  - pi c^2 (r - c/3) at each end  (Pappus)
//! groove   - pi (r^2 - rg^2) w
//! keyseat  - L integral_{-a}^{a} (sqrt(R^2 - y^2) - f) dy
//!          = L (a sqrt(R^2 - a^2) + R^2 asin(a / R) - 2 a f),
//!          a half the width, f = R - depth the floor from the axis
//! cross    - integral over the hole's disc of 2 sqrt(R^2 - y^2)
//!          = 8 rho^2 integral_0^{pi/2} cos^2 u sqrt(R^2 - rho^2 sin^2 u) du
//!          (y = rho sin u); the integrand is even and of period pi, so the
//!          trapezium rule converges to machine precision.
//!
//! The keyseat's plane is offset from the xy plane by `D2 / 2 - KeyT`, so it
//! follows the step diameter.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod acceptance;

use std::f64::consts::{FRAC_PI_2, PI};

use acceptance::{Built, build};
use serde_json::json;

#[derive(Clone, Copy)]
struct P {
    d: [f64; 4],
    l: [f64; 4],
    w: f64,
    ring: [f64; 2],
    kw: f64,
    kl: f64,
    c: f64,
    cross: f64,
    /// Height of the keyseat's plane above the axis (D2 / 2 - 4 at first).
    floor: f64,
}

const P0: P = P {
    d: [25.0, 35.0, 30.0, 20.0],
    l: [30.0, 40.0, 35.0, 25.0],
    w: 1.6,
    ring: [23.0, 18.6],
    kw: 8.0,
    kl: 22.0,
    c: 1.5,
    cross: 6.0,
    floor: 13.5,
};

impl P {
    fn r(self, i: usize) -> f64 {
        self.d[i] / 2.0
    }
    fn shaft(self) -> f64 {
        (0..4).map(|i| PI * self.r(i).powi(2) * self.l[i]).sum()
    }
    fn chamfers(self) -> f64 {
        let one = |r: f64| PI * self.c * self.c * (r - self.c / 3.0);
        one(self.r(0)) + one(self.r(3))
    }
    fn groove(self, step: usize, ring: usize) -> f64 {
        PI * (self.r(step).powi(2) - (self.ring[ring] / 2.0).powi(2)) * self.w
    }
    fn keyseat(self) -> f64 {
        let (r, a) = (self.r(1), self.kw / 2.0);
        let arc = a * (r * r - a * a).sqrt() + r * r * (a / r).asin();
        (arc - 2.0 * a * self.floor) * self.kl
    }
    fn cross_hole(self) -> f64 {
        let (r, rho) = (self.r(2), self.cross / 2.0);
        let f = |u: f64| u.cos().powi(2) * (r * r - (rho * u.sin()).powi(2)).sqrt();
        let n = 64;
        let step = FRAC_PI_2 / f64::from(n);
        let inner: f64 = (1..n).map(|i| f(step * f64::from(i))).sum();
        8.0 * rho * rho * step * (inner + (f(0.0) + f(FRAC_PI_2)) / 2.0)
    }
    fn stages(self) -> [f64; 6] {
        let shaft = self.shaft();
        let ends = shaft - self.chamfers();
        let g1 = ends - self.groove(0, 0);
        let g4 = g1 - self.groove(3, 1);
        let key = g4 - self.keyseat();
        [shaft, ends, g1, g4, key, key - self.cross_hole()]
    }
    fn whole(self) -> f64 {
        self.stages()[5]
    }
}

fn built() -> Built {
    build("stepped_shaft", &P0.stages())
}

#[test]
fn stepped_shaft_builds() {
    built();
}

#[test]
fn stepped_shaft_parametric_change() {
    let mut part = built();
    let p = P {
        d: [25.0, 40.0, 30.0, 18.0],
        l: [30.0, 40.0, 45.0, 25.0],
        w: 2.0,
        ring: [23.0, 16.6],
        floor: 16.0,
        ..P0
    };
    part.set("D2", json!("40mm"));
    part.set("L3", json!("45mm"));
    part.set("GrooveDia4", json!("16.6mm"));
    part.set("D4", json!("18mm"));
    part.set("GrooveW", json!("2mm"));
    part.expect(p.whole(), "D2 40, L3 45, D4 18, grooves 2 wide");
}

#[test]
fn stepped_shaft_suppress() {
    let mut part = built();
    let whole = P0.whole();
    part.suppress(2, whole + P0.groove(0, 0), whole);
}

#[test]
fn stepped_shaft_undo_redo() {
    built().undo_redo(P0.whole());
}

#[test]
fn stepped_shaft_save_reopen() {
    built().save_reopen(P0.whole());
}

/// What fillets of radius r in the four corners of the keyseat leave behind.
/// Each corner holds the square-minus-quarter-circle, with the depth of the
/// slot, sqrt(R^2 - y^2) - f, over it. With d = r (1 - sin u) the distance
/// from the side wall, the width there is r (1 - cos u); Simpson in u.
fn corner_material(p: P, r: f64) -> f64 {
    let (big, a) = (p.r(1), p.kw / 2.0);
    let f = |u: f64| {
        let y = a - r * (1.0 - u.sin());
        r * r * (1.0 - u.cos()) * u.cos() * ((big * big - y * y).sqrt() - p.floor)
    };
    let n = 2000;
    let h = FRAC_PI_2 / f64::from(n);
    let sum: f64 = (0..=n)
        .map(|i| {
            let weight = if i == 0 || i == n {
                1.0
            } else if i % 2 == 1 {
                4.0
            } else {
                2.0
            };
            weight * f(h * f64::from(i))
        })
        .sum();
    4.0 * sum * h / 3.0
}

#[test]
#[ignore = "FINDING 7: fillet of slot corners that end on a cylinder leaves the loop open"]
fn stepped_shaft_fillets_the_keyseat_corners() {
    let mut part = built();
    let slot = part.made[4];
    let node = part.made[5];
    let edges: Vec<_> = (0..4)
        .map(|i| {
            json!({ "node": node, "edge": { "faces": [
                { "feature": slot, "role": "side", "element": 4 + i },
                { "feature": slot, "role": "side", "element": 4 + (i + 1) % 4 } ] } })
        })
        .collect();
    let want = P0.whole() + corner_material(P0, 2.0);
    part.feature("part.fillet", json!({ "edges": edges, "radius": 2 }), want);
    part.undo_redo(want);
    part.save_reopen(want);
}

#[test]
fn stepped_shaft_suppress_every_feature() {
    let mut part = built();
    let whole = P0.whole();
    let back = [
        P0.chamfers(),
        P0.groove(0, 0),
        P0.groove(3, 1),
        P0.keyseat(),
        P0.cross_hole(),
    ];
    for (k, change) in (1..).zip(back) {
        part.suppress(k, whole + change, whole);
    }
}
