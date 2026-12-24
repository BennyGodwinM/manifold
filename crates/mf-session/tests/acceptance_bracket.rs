//! Mounting bracket: an L profile padded by the width, fillets on the inner and
//! outer corners, two holes in each leg (one counterbored), chamfers on the
//! four vertical edges at the ends of the legs, each pair meeting in a ridge
//! (3 and 3 on a leg 6 thick).
//!
//! By hand, with legs a (x) and b (y), thickness t, width w:
//! pad      (a t + (b - t) t) w
//! inner    + (1 - pi/4) ri^2 w          (material in a concave corner)
//! outer    - (1 - pi/4) ro^2 w, ro = ri + t, concentric with the inner arc
//! hole     - pi (d/2)^2 t
//! c'bore   - pi ((d/2)^2 t + ((D/2)^2 - (d/2)^2) h)
//! chamfer  - 4 (c^2 / 2) w
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod acceptance;

use std::f64::consts::PI;

use acceptance::{Built, build};
use serde_json::json;

#[derive(Clone, Copy)]
struct P {
    a: f64,
    b: f64,
    t: f64,
    w: f64,
    ri: f64,
    d: f64,
    cbd: f64,
    cbh: f64,
    c: f64,
}

const P0: P = P {
    a: 60.0,
    b: 45.0,
    t: 6.0,
    w: 40.0,
    ri: 5.0,
    d: 6.6,
    cbd: 11.0,
    cbh: 3.0,
    c: 3.0,
};

impl P {
    fn pad(self) -> f64 {
        (self.a * self.t + (self.b - self.t) * self.t) * self.w
    }
    fn inner(self) -> f64 {
        (1.0 - PI / 4.0) * self.ri * self.ri * self.w
    }
    fn outer(self) -> f64 {
        (1.0 - PI / 4.0) * (self.ri + self.t).powi(2) * self.w
    }
    fn hole(self) -> f64 {
        PI * (self.d / 2.0).powi(2) * self.t
    }
    fn bored(self) -> f64 {
        self.hole() + PI * ((self.cbd / 2.0).powi(2) - (self.d / 2.0).powi(2)) * self.cbh
    }
    fn chamfers(self) -> f64 {
        4.0 * self.c * self.c / 2.0 * self.w
    }
    fn stages(self) -> [f64; 8] {
        let pad = self.pad();
        let inner = pad + self.inner();
        let outer = inner - self.outer();
        let h1 = outer - self.hole();
        let h2 = h1 - self.bored();
        let h3 = h2 - self.hole();
        let h4 = h3 - self.bored();
        [pad, inner, outer, h1, h2, h3, h4, h4 - self.chamfers()]
    }
    fn whole(self) -> f64 {
        self.stages()[7]
    }
}

fn built() -> Built {
    build("bracket", &P0.stages())
}

#[test]
fn bracket_builds() {
    built();
}

#[test]
fn bracket_parametric_change() {
    let mut part = built();
    let p = P {
        t: 8.0,
        a: 75.0,
        ri: 4.0,
        ..P0
    };
    part.set("Thk", json!("8mm"));
    part.set("LegA", json!("75mm"));
    part.set("RInner", json!("4mm"));
    part.expect(p.whole(), "Thk 8, LegA 75, RInner 4");
    // The end chamfers meet in a ridge again on the thicker leg.
    part.set("Cham", json!("4mm"));
    part.expect(P { c: 4.0, ..p }.whole(), "Cham 4 on Thk 8");
}

#[test]
fn bracket_suppress() {
    suppressing(built());
}

fn suppressing(mut part: Built) {
    let whole = P0.whole();
    // The first counterbored hole, then the inner fillet. The outer arc
    // (radius 11 about (11, 11)) stays clear of the sharp corner at (6, 6).
    part.suppress(4, whole + P0.bored(), whole);
    part.suppress(1, whole - P0.inner(), whole);
}

#[test]
fn bracket_undo_redo() {
    built().undo_redo(P0.whole());
}

#[test]
fn bracket_save_reopen() {
    built().save_reopen(P0.whole());
}

#[test]
fn bracket_suppress_every_feature() {
    let mut part = built();
    let whole = P0.whole();
    let back = [
        -P0.inner(),
        P0.outer(),
        P0.hole(),
        P0.bored(),
        P0.hole(),
        P0.bored(),
        P0.chamfers(),
    ];
    for (k, change) in (1..).zip(back) {
        part.suppress(k, whole + change, whole);
    }
}

/// What a chamfer of `c` takes off the whole outline of one face of the pad.
/// The area left at inset s is A - P s + K s^2, so the volume removed is
/// P c^2 / 2 - K c^3 / 3, with P the perimeter and K the sum of tan(turn / 2)
/// over the sharp corners plus or minus half the angle of every arc. The arcs
/// (ro convex, ri concave) cancel in K.
fn outline_chamfer(p: P, c: f64) -> f64 {
    let ro = p.ri + p.t;
    // What the end chamfers leave of the end face of a leg.
    let face = p.t - 2.0 * p.c;
    let eighth = (PI / 8.0).tan();
    // Four turns of 45 degrees at an end; on a ridge two of 45 and one of 90.
    let end = if face > 0.0 {
        4.0 * eighth
    } else {
        2.0 * eighth + 1.0
    };
    let perimeter = (p.a - ro - p.c)
        + (p.b - ro - p.c)
        + (p.a - p.c - p.t - p.ri)
        + (p.b - p.c - p.t - p.ri)
        + 2.0 * (2.0 * 2f64.sqrt() * p.c + face)
        + PI / 2.0 * (ro + p.ri);
    perimeter * c * c / 2.0 - 2.0 * end * c * c * c / 3.0
}

/// Chamfers every edge round both faces of the L, after the end chamfers.
fn every_outer_edge(p: P, size: &str, edges: usize) {
    let mut part = built();
    // Its own files: the tests of one run share a folder by name.
    part.name = format!("bracket-outline-{edges}");
    if p.c != P0.c {
        part.set("Cham", json!(size));
    }
    let flat = |z: f64| (z.abs() < 1e-6) || ((z - p.w).abs() < 1e-6);
    let picked = part.edges(|a, b| flat(a[2]) && (a[2] - b[2]).abs() < 1e-6);
    assert_eq!(picked.len(), edges);
    let want = p.whole() - 2.0 * outline_chamfer(p, 1.0);
    part.feature(
        "part.chamfer",
        json!({ "edges": picked, "distance": 1 }),
        want,
    );
    part.undo_redo(want);
    part.save_reopen(want);
}

#[test]
fn bracket_chamfers_every_outer_edge_round_the_ridges() {
    every_outer_edge(P0, "3mm", 20);
}

#[test]
fn bracket_chamfers_every_outer_edge_with_end_faces() {
    every_outer_edge(P { c: 2.0, ..P0 }, "2mm", 24);
}
