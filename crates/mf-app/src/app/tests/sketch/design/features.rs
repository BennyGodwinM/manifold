//! Each dress-up, the hole and the transformations through their panels, down
//! to a volume worked out by hand.

use std::f64::consts::PI;

use glam::DVec3;

use super::*;

const BLOCK: f64 = 40.0 * 30.0 * 20.0;

/// The corners of the block's box.
fn extent(h: &mut Harness) -> (DVec3, DVec3) {
    let placed = crate::pick::Picks::placed(&mut h.app.state);
    let corners = placed[0].corners.iter().copied();
    let lo = corners.clone().reduce(DVec3::min).unwrap();
    (lo, corners.reduce(DVec3::max).unwrap())
}

/// Clicks a point of the model.
fn click_at(h: &mut Harness, point: DVec3) {
    let target = seen(h, point.to_array());
    h.time += 1.0;
    h.click(target);
    h.wait();
}

/// Opens a feature of the named action-bar section.
fn open(h: &mut Harness, section: &str, name: &str) {
    h.click_on(section);
    h.click_on(name);
}

fn accept(h: &mut Harness) {
    h.wait();
    assert_eq!(panel_error(h), None);
    h.click_on("OK");
    h.wait();
    assert!(h.app.state.panel.is_none(), "{:?}", panel_error(h));
}

fn offers(h: &Harness, field: &str) -> bool {
    let with_unit = format!("{field} (");
    h.fields
        .iter()
        .any(|f| f.0 == field || f.0.starts_with(&with_unit))
}

#[test]
fn a_counterbored_hole_in_the_picked_face() {
    let mut h = block();
    let (lo, hi) = extent(&mut h);
    open(&mut h, "Model", "Hole");
    let middle = (lo + hi) / 2.0;
    click_at(&mut h, DVec3::new(middle.x, middle.y, hi.z));
    // The position is measured in the face's own axes from its origin.
    let (u, v) = ((middle.x - 0.0).to_string(), middle.y.to_string());
    h.retype("Position U", &u);
    h.retype("Position V", &v);
    assert!(offers(&h, "Depth") && !offers(&h, "Counterbore diameter"));
    assert!(!offers(&h, "Bottom angle") && !offers(&h, "Taper angle"));
    h.click_on("Type: Simple");
    h.click_on("Counterbored");
    assert!(offers(&h, "Counterbore diameter") && offers(&h, "Counterbore depth"));
    assert!(!offers(&h, "Countersink angle"));
    h.retype("Diameter", "6");
    h.retype("Depth", "10");
    h.retype("Counterbore diameter", "11");
    h.retype("Counterbore depth", "3");
    accept(&mut h);
    let removed = PI * (5.5 * 5.5 * 3.0 + 3.0 * 3.0 * 7.0);
    close(volume(&mut h), BLOCK - removed);
}

#[test]
fn two_edges_picked_for_a_fillet_are_listed_and_rounded() {
    let mut h = block();
    let (lo, hi) = extent(&mut h);
    open(&mut h, "Dress-Up", "Edge Fillet");
    let y = (lo.y + hi.y) / 2.0;
    click_at(&mut h, DVec3::new(hi.x, y, hi.z));
    click_at(&mut h, DVec3::new(lo.x, y, hi.z));
    assert!(h.find("Edges: 2 picked").is_some());
    assert_eq!(crate::panel::referenced(&h.app.state).len(), 2);
    h.retype("Radius", "2");
    accept(&mut h);
    close(volume(&mut h), BLOCK - 2.0 * 30.0 * 4.0 * (1.0 - PI / 4.0));
}

#[test]
fn a_chamfer_offers_what_its_mode_needs() {
    let mut h = block();
    let (lo, hi) = extent(&mut h);
    open(&mut h, "Dress-Up", "Chamfer");
    click_at(&mut h, DVec3::new(hi.x, (lo.y + hi.y) / 2.0, hi.z));
    assert!(!offers(&h, "Second distance") && !offers(&h, "Angle"));
    h.retype("Distance", "2");
    h.click_on("Mode: Distance");
    h.click_on("Two distances");
    assert!(offers(&h, "Second distance") && !offers(&h, "Angle"));
    h.retype("Second distance", "3");
    accept(&mut h);
    close(volume(&mut h), BLOCK - 30.0 * 2.0 * 3.0 / 2.0);
}

#[test]
fn a_shell_opens_the_picked_face() {
    let mut h = block();
    let (lo, hi) = extent(&mut h);
    open(&mut h, "Dress-Up", "Shell");
    let middle = (lo + hi) / 2.0;
    click_at(&mut h, DVec3::new(middle.x, middle.y, hi.z));
    assert!(h.find("Faces to remove: 1 picked").is_some());
    h.retype("Thickness", "2");
    accept(&mut h);
    close(volume(&mut h), BLOCK - 36.0 * 26.0 * 18.0);
}

#[test]
fn thickness_moves_the_picked_face_and_one_with_its_own_value() {
    let mut h = block();
    let (lo, hi) = extent(&mut h);
    open(&mut h, "Dress-Up", "Thickness");
    let middle = (lo + hi) / 2.0;
    click_at(&mut h, DVec3::new(middle.x, middle.y, hi.z));
    h.retype("Thickness", "3");
    h.wait();
    close(volume(&mut h), 40.0 * 30.0 * 23.0);
    h.click_on("Other thickness faces: Pick in view or tree");
    h.run("view.right", json!({}));
    h.wait();
    click_at(&mut h, DVec3::new(hi.x, middle.y, middle.z));
    let own = h.fields.iter().find(|f| f.0.starts_with("Thickness of"));
    let own = own.expect("a value of its own").0.clone();
    h.retype(&own, "-2");
    accept(&mut h);
    close(volume(&mut h), 38.0 * 30.0 * 23.0);
}

#[test]
fn draft_takes_faces_and_a_neutral_plane() {
    let mut h = block();
    let (lo, hi) = extent(&mut h);
    let middle = (lo + hi) / 2.0;
    open(&mut h, "Dress-Up", "Draft Angle");
    h.run("view.right", json!({}));
    h.wait();
    click_at(&mut h, DVec3::new(hi.x, middle.y, middle.z));
    h.run("view.left", json!({}));
    h.wait();
    click_at(&mut h, DVec3::new(lo.x, middle.y, middle.z));
    assert!(h.find("Faces: 2 picked").is_some());
    h.click_on("Neutral element: Pick in view or tree");
    h.click_on("xy plane");
    h.retype("Angle", "5");
    accept(&mut h);
    // Each face turns about its line in the neutral plane.
    let lever = ((hi.z * hi.z) - (lo.z * lo.z)) / 2.0;
    let wedge = 30.0 * 5f64.to_radians().tan() * lever;
    let found = volume(&mut h);
    close((BLOCK - found).abs(), 2.0 * wedge.abs());
}

#[test]
fn a_mirror_and_a_pattern_of_the_whole_solid() {
    let mut h = block();
    let (lo, hi) = extent(&mut h);
    open(&mut h, "Transform", "Mirror");
    h.click_on("yz plane");
    accept(&mut h);
    // Twice the block less what the two halves share.
    let shared = (hi.x.min(-lo.x) - lo.x.max(-hi.x)).max(0.0) * 30.0 * 20.0;
    close(volume(&mut h), 2.0 * BLOCK - shared);
    undo(&mut h);
    let (lo, hi) = extent(&mut h);
    open(&mut h, "Transform", "Rectangular Pattern");
    click_at(
        &mut h,
        DVec3::new((lo.x + hi.x) / 2.0, lo.y.max(hi.y), hi.z),
    );
    h.retype("Instances in first direction", "2");
    h.retype("Spacing in first direction", "100");
    accept(&mut h);
    close(volume(&mut h), 2.0 * BLOCK);
}

/// The view draws the last feature's solid; a click on an earlier feature's
/// face stores the feature that made the face.
#[test]
fn a_clicked_reference_names_the_generating_feature() {
    let mut h = block();
    let (lo, hi) = extent(&mut h);
    // A small cylinder inside the block changes no face.
    let placement = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 10.0, 10.0, 5.0, 1.0,
    ];
    h.run(
        "feature.insert",
        json!({ "kind": "prim.cylinder",
                "params": { "radius": 2, "height": 4, "placement": placement } }),
    );
    let drawn = crate::pick::Picks::placed(&mut h.app.state)[0].solid;
    assert_eq!(drawn.0, h.id_of("Cylinder.1"));
    open(&mut h, "Model", "Hole");
    let middle = (lo + hi) / 2.0;
    click_at(&mut h, DVec3::new(middle.x, middle.y, hi.z));
    h.retype("Position U", &middle.x.to_string());
    h.retype("Position V", &middle.y.to_string());
    accept(&mut h);
    let mf_doc::Value::SubShape(support) = param(&h, "Hole.1", "support").value else {
        panic!("no support");
    };
    assert_eq!(support.node.0, h.id_of("Block.1"));
}
