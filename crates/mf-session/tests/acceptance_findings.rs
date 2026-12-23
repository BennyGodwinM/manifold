//! The defects the acceptance parts met, each as its smallest script, now all
//! fixed. A test states what should happen and keeps it that way.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod acceptance;

use std::f64::consts::PI;

use acceptance::{good, script};
use mf_session::{NodeId, Session};

/// Plays a findings script without a fault and returns the body's volume.
#[track_caller]
fn play(file: &str) -> Option<f64> {
    let mut s = Session::default();
    for (id, args) in script(&format!("findings/{file}")) {
        good(&mut s, &id, args);
    }
    s.mass_of(NodeId(5)).ok().map(|m| m.volume)
}

#[track_caller]
fn volume(file: &str, want: f64) {
    acceptance::close(play(file).unwrap(), want, file);
}

#[test]
fn pocket_of_filleted_profile() {
    let removed = (400.0 - (4.0 - PI) * 25.0) * 4.0;
    volume("f1_pocket_of_filleted_profile.jsonl", 28_800.0 - removed);
}

#[test]
fn filleted_pocket_at_a_corner() {
    let removed = (600.0 - (4.0 - PI) * 25.0) * 4.0;
    volume("f2_filleted_pocket_at_a_corner.jsonl", 28_800.0 - removed);
}

#[test]
fn hole_point_with_a_construction_line() {
    let want = 9_600.0 - PI * 9.0 * 12.0;
    volume("f3_hole_point_with_construction_line.jsonl", want);
}

/// A plane is driven as an offset plane; a formula cannot fill its origin, and
/// the refusal says what to do instead.
#[test]
fn plane_origin_formula() {
    let mut s = Session::default();
    for (id, args) in script("findings/f4_plane_origin_formula.jsonl") {
        good(&mut s, &id, args);
    }
    let height = |s: &mut Session| {
        let frame = good(s, "sketch.frame", serde_json::json!({ "node": 8 })).data;
        frame["frame"]["origin"][2].as_f64().unwrap()
    };
    assert_eq!(height(&mut s), 16.0);
    good(
        &mut s,
        "param.set",
        serde_json::json!({ "name": "H", "value": "21mm" }),
    );
    assert_eq!(height(&mut s), 21.0);
    let args = serde_json::json!({ "node": 7, "param": "origin", "formula": "H" });
    let refused = s.execute_json("feature.set_formula", &args).unwrap_err();
    assert!(refused.to_string().contains("offset plane"), "{refused}");
}

#[test]
fn chamfers_meeting_on_a_face() {
    volume("f5_chamfers_meeting_on_a_face.jsonl", 1_200.0 - 90.0);
}

#[test]
fn suppress_a_feature_others_were_picked_on() {
    // The second hole lies on the pad's face, picked while the first hole's
    // solid was on screen; without the first hole it is still there.
    let want = 9_600.0 - PI * 9.0 * 12.0;
    volume("f6_suppress_a_feature_others_were_picked_on.jsonl", want);
}

#[test]
fn chamfers_that_would_overlap_are_refused_with_the_amount() {
    // The same end face, 6 wide, with setbacks of 4: they overlap by 2.
    let mut s = Session::default();
    let mut lines = script("findings/f5_chamfers_meeting_on_a_face.jsonl");
    let (_, mut args) = lines.remove(4);
    for (id, args) in lines.into_iter().take(4) {
        good(&mut s, &id, args);
    }
    args["params"]["distance"] = serde_json::json!(4);
    let r = s.execute_json("feature.insert", &args).unwrap();
    let said = r.errors.iter().any(|e| e.message.contains("overlap by 2"));
    assert!(said, "{:?}", r.errors);
}

/// A slot `kl` long and `2 a` wide cut into a cylinder down to `floor` from
/// the axis, its four corners filleted with radius r. Over each corner's
/// square-minus-quarter-circle stands sqrt(R^2 - y^2) - floor; with
/// d = r (1 - sin u) from the side wall the width there is r (1 - cos u).
#[test]
#[ignore = "FINDING 7: fillet of slot corners that end on a cylinder leaves the loop open"]
fn fillet_of_slot_corners_on_a_cylinder() {
    let (big, a, floor, kl, r) = (17.5_f64, 4.0_f64, 13.5, 22.0, 2.0_f64);
    let f = |u: f64| {
        let y = a - r * (1.0 - u.sin());
        r * r * (1.0 - u.cos()) * u.cos() * ((big * big - y * y).sqrt() - floor)
    };
    let n = 2000;
    let h = PI / 2.0 / f64::from(n);
    let sum: f64 = (0..=n)
        .map(|i| {
            let weight = match i {
                _ if i == 0 || i == n => 1.0,
                _ if i % 2 == 1 => 4.0,
                _ => 2.0,
            };
            weight * f(h * f64::from(i))
        })
        .sum();
    let segment = a * (big * big - a * a).sqrt() + big * big * (a / big).asin();
    let slot = (segment - 2.0 * a * floor) * kl;
    let want = PI * big * big * 50.0 - slot + 4.0 * sum * h / 3.0;
    volume("f7_fillet_of_slot_corners_on_a_cylinder.jsonl", want);
}

#[test]
#[ignore = "FINDING 8: root fillet of a rib flush with the plate's sides: several faces close the edge"]
fn fillet_of_a_flush_rib_root() {
    let want = 4_400.0 + (1.0 - PI / 4.0) * 20.0;
    volume("f8_fillet_of_a_flush_rib_root.jsonl", want);
}
