//! Heat sink: a base plate, one fin patterned along it, an ear with two holes
//! mirrored to the other end.
//!
//! By hand, base l x w x t, n fins of thickness f and height h, ears e x g:
//! base l w t, each fin + f w h, each ear + e g t, each hole - pi rho^2 t.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod acceptance;

use std::f64::consts::PI;

use acceptance::{Built, build};
use serde_json::json;

#[derive(Clone, Copy)]
struct P {
    l: f64,
    w: f64,
    t: f64,
    f: f64,
    h: f64,
    n: u32,
    e: f64,
    g: f64,
    rho: f64,
}

const P0: P = P {
    l: 100.0,
    w: 60.0,
    t: 5.0,
    f: 1.5,
    h: 25.0,
    n: 20,
    e: 12.0,
    g: 20.0,
    rho: 2.25,
};

impl P {
    fn base(self) -> f64 {
        self.l * self.w * self.t
    }
    fn fin(self) -> f64 {
        self.f * self.w * self.h
    }
    fn ear(self) -> f64 {
        self.e * self.g * self.t
    }
    fn hole(self) -> f64 {
        PI * self.rho * self.rho * self.t
    }
    fn stages(self) -> [f64; 7] {
        let base = self.base();
        let fin = base + self.fin();
        let fins = base + f64::from(self.n) * self.fin();
        let ear = fins + self.ear();
        let h1 = ear - self.hole();
        let h2 = h1 - self.hole();
        [
            base,
            fin,
            fins,
            ear,
            h1,
            h2,
            h2 + self.ear() - 2.0 * self.hole(),
        ]
    }
    fn whole(self) -> f64 {
        self.stages()[6]
    }
}

fn built() -> Built {
    build("heat_sink", &P0.stages())
}

#[test]
fn heat_sink_builds() {
    built();
}

#[test]
fn heat_sink_parametric_change() {
    let mut part = built();
    let p = P {
        n: 16,
        h: 30.0,
        l: 120.0,
        w: 50.0,
        ..P0
    };
    part.set("FinCount", json!(16));
    part.set("FinH", json!("30mm"));
    part.set("BaseL", json!("120mm"));
    part.set("BaseW", json!("50mm"));
    part.expect(p.whole(), "16 fins of 30, base 120 x 50");
}

#[test]
fn heat_sink_suppress() {
    let mut part = built();
    let whole = P0.whole();
    part.suppress(2, whole - f64::from(P0.n - 1) * P0.fin(), whole);
}

#[test]
fn heat_sink_undo_redo() {
    built().undo_redo(P0.whole());
}

#[test]
fn heat_sink_save_reopen() {
    built().save_reopen(P0.whole());
}

/// Fillets in every fin root: 20 fins have 38 roots (the two outer faces are
/// flush with the base), each adds (1 - pi/4) r^2 w.
#[test]
fn heat_sink_fillets_every_fin_root() {
    let mut part = built();
    let p = P0;
    let roots = part.edges(|a, b| {
        (a[2] - p.t).abs() < 1e-6
            && (b[2] - p.t).abs() < 1e-6
            && (a[0] - b[0]).abs() < 1e-6
            && a[0].abs() < p.l / 2.0 - 0.1
            && ((a[1] - b[1]).abs() - p.w).abs() < 1e-6
    });
    assert_eq!(roots.len(), 38);
    let want = p.whole() + 38.0 * (1.0 - PI / 4.0) * p.w;
    part.feature("part.fillet", json!({ "edges": roots, "radius": 1 }), want);
    part.undo_redo(want);
    // A file of its own: the plain save and reopen test writes at the same time.
    part.name = "heat_sink-filleted".into();
    part.save_reopen(want);
}

#[test]
fn heat_sink_suppress_mirror() {
    let mut part = built();
    let whole = P0.whole();
    part.suppress(6, whole - P0.ear() + 2.0 * P0.hole(), whole);
}
