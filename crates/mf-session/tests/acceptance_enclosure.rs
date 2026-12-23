//! Enclosure: a box pad, draft on the four walls, fillets on the four corner
//! edges, a shell open at the top, four bosses on the inner floor by
//! rectangular pattern, a blind hole in each, a window through one wall.
//!
//! By hand, length l, width w, height h, draft angle q, k = tan q:
//! the section at height z is (l - 2kz - cut) x (w - 2kz - cut); it is
//! quadratic in z, so Simpson's rule P(z0, z1, cut) is exact.
//! A corner edge runs along (k, k, 1), so along z it is e = sqrt(1 + 2k^2)
//! times the height. The outward normals of two neighbouring walls make the
//! angle psi = acos(k^2 / (1 + k^2)), and a fillet of radius r removes the
//! cross-section r^2 (tan(psi/2) - psi/2). Two parallel planes cut a prism of
//! section S along the edge to the volume S x (length of edge between them).
//! corner(r, H) = 4 r^2 (tan(psi/2) - psi/2) H e
//! Shelling by t moves walls and corners t along their normals: the section
//! loses 2 t sqrt(1 + k^2) in each direction, corners become radius r - t and
//! the floor is at z = t.
//! solid  = P(0, h, 0) - corner(r, h)
//! shell  = solid - (P(t, h, 2 t sqrt(1 + k^2)) - corner(r - t, h - t))
//! bosses + n pi R^2 hb, holes - n pi rho^2 depth
//! window - ww wh t sqrt(1 + k^2)  (a slanted wall of horizontal thickness
//!          t sqrt(1 + k^2))
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod acceptance;

use std::f64::consts::PI;

use acceptance::{Built, build};
use serde_json::json;

#[derive(Clone, Copy)]
struct P {
    l: f64,
    w: f64,
    h: f64,
    q: f64,
    r: f64,
    t: f64,
    rb: f64,
    hb: f64,
    rho: f64,
    depth: f64,
    ww: f64,
    wh: f64,
}

const P0: P = P {
    l: 100.0,
    w: 70.0,
    h: 30.0,
    q: 3.0 * PI / 180.0,
    r: 8.0,
    t: 2.0,
    rb: 5.0,
    hb: 8.0,
    rho: 1.5,
    depth: 6.0,
    ww: 20.0,
    wh: 10.0,
};

impl P {
    fn k(self) -> f64 {
        self.q.tan()
    }
    fn slant(self) -> f64 {
        (1.0 + self.k() * self.k()).sqrt()
    }
    fn prismatoid(self, z0: f64, z1: f64, cut: f64) -> f64 {
        let area = |z: f64| {
            let d = 2.0 * self.k() * z + cut;
            (self.l - d) * (self.w - d)
        };
        (z1 - z0) / 6.0 * (area(z0) + 4.0 * area((z0 + z1) / 2.0) + area(z1))
    }
    fn corners(self, r: f64, height: f64) -> f64 {
        if r <= 0.0 {
            return 0.0;
        }
        let k2 = self.k() * self.k();
        let psi = (k2 / (1.0 + k2)).acos();
        4.0 * r * r * ((psi / 2.0).tan() - psi / 2.0) * height * (1.0 + 2.0 * k2).sqrt()
    }
    fn boss(self) -> f64 {
        PI * self.rb * self.rb * self.hb
    }
    fn pilot(self) -> f64 {
        PI * self.rho * self.rho * self.depth
    }
    fn window(self) -> f64 {
        self.ww * self.wh * self.t * self.slant()
    }
    fn stages(self) -> [f64; 9] {
        let pad = self.l * self.w * self.h;
        let draft = self.prismatoid(0.0, self.h, 0.0);
        let fillet = draft - self.corners(self.r, self.h);
        let cavity = self.prismatoid(self.t, self.h, 2.0 * self.t * self.slant())
            - self.corners(self.r - self.t, self.h - self.t);
        let shell = fillet - cavity;
        let boss = shell + self.boss();
        let bosses = shell + 4.0 * self.boss();
        let hole = bosses - self.pilot();
        let holes = bosses - 4.0 * self.pilot();
        [
            pad,
            draft,
            fillet,
            shell,
            boss,
            bosses,
            hole,
            holes,
            holes - self.window(),
        ]
    }
    fn whole(self) -> f64 {
        self.stages()[8]
    }
}

fn built() -> Built {
    build("enclosure", &P0.stages())
}

#[test]
fn enclosure_builds() {
    built();
}

#[test]
fn enclosure_parametric_change() {
    let mut part = built();
    let p = P {
        h: 36.0,
        t: 2.5,
        l: 120.0,
        q: 5.0 * PI / 180.0,
        ..P0
    };
    part.set("Ht", json!("36mm"));
    part.set("Wall", json!("2.5mm"));
    part.set("Len", json!("120mm"));
    part.set("Draft", json!("5deg"));
    part.expect(p.whole(), "Ht 36, Wall 2.5, Len 120, Draft 5");
}

#[test]
fn enclosure_suppress_boss_pattern() {
    without_boss_pattern(built());
}

fn without_boss_pattern(mut part: Built) {
    let whole = P0.whole();
    // Three bosses go; the three patterned holes then lie in empty space and
    // remove nothing.
    part.suppress(5, whole - 3.0 * P0.boss() + 3.0 * P0.pilot(), whole);
}

#[test]
fn enclosure_suppress_draft() {
    without_draft(built());
}

fn without_draft(mut part: Built) {
    part.suppress(1, P { q: 0.0, ..P0 }.whole(), P0.whole());
}

#[test]
fn enclosure_undo_redo() {
    built().undo_redo(P0.whole());
}

#[test]
fn enclosure_save_reopen() {
    built().save_reopen(P0.whole());
}

#[test]
fn enclosure_suppress_every_free_feature() {
    let mut part = built();
    let whole = P0.whole();
    // Without the fillet (radius 0) the corners are sharp inside and out.
    part.suppress(2, P { r: 0.0, ..P0 }.whole(), whole);
    part.suppress(7, whole + 3.0 * P0.pilot(), whole);
    part.suppress(8, whole + P0.window(), whole);
}

#[test]
fn enclosure_window_up_to_next() {
    let mut part = built();
    let node = part.made[8];
    part.run(
        "feature.set_param",
        json!({ "node": node, "name": "limit", "value": "up_to_next" }),
    );
    part.expect(P0.whole(), "window up to next");
}

/// Four feet under the floor, then the shell: each foot is hollow to the wall
/// thickness, its bore running from t above the foot's end up to the floor,
/// z = t: a cylinder of radius R - t and length hb.
#[test]
fn enclosure_shell_after_the_feet() {
    let p = P0;
    let pad = p.l * p.w * p.h;
    let draft = p.prismatoid(0.0, p.h, 0.0);
    let fillet = draft - p.corners(p.r, p.h);
    let feet = fillet + 4.0 * p.boss();
    let cavity = p.prismatoid(p.t, p.h, 2.0 * p.t * p.slant()) - p.corners(p.r - p.t, p.h - p.t);
    let hollow = 4.0 * PI * (p.rb - p.t).powi(2) * p.hb;
    let shell = feet - cavity - hollow;
    let mut part = build(
        "enclosure_feet",
        &[pad, draft, fillet, fillet + p.boss(), feet, shell],
    );
    part.undo_redo(shell);
    part.save_reopen(shell);
}
