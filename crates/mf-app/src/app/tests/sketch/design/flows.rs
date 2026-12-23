//! A sketch, a pad, a sketch on its face and a pocket.

use super::*;
use glam::DVec3;

use crate::pick::SubKind;

#[test]
fn pad_sketch_on_its_top_face_pocket_and_undo() {
    let mut h = drawn_rectangle();
    pad(&mut h, "10");
    close(volume(&mut h), 24_000.0);

    top_view(&mut h);
    let at_face = seen(&h, [20.0, 15.0, 10.0]);
    h.click(at_face);
    let selected = h.app.state.picks.selected.clone();
    assert_eq!(selected.len(), 1, "{}", h.app.state.prompt);
    assert_eq!(selected[0].kind(), SubKind::Face);
    assert_eq!(h.app.state.selection().len(), 1);
    assert!(h.find("Pad.1 / end face").is_some());

    h.click_on("Sketch");
    h.wait();
    let k = h.app.state.sketch.as_ref().expect("a sketch on the face");
    let (frame, sketch) = (k.frame, k.node);
    assert!((frame.origin.z - 10.0).abs() < 1e-6 && frame.z.z > 0.999);
    let open = h.app.state.session.active().unwrap();
    let support = open.document().node(sketch).unwrap();
    assert!(matches!(
        support.params.value("support"),
        Some(mf_doc::Value::SubShape(_))
    ));

    let middle = DVec3::new(30.0, 20.0, 10.0) - frame.origin;
    let (x, y) = (middle.dot(frame.x), middle.dot(frame.y));
    h.click_on("Circle");
    at(&mut h, x, y);
    at(&mut h, x + 10.0, y);
    let s = current(&h);
    let radius = s
        .entities()
        .find_map(|(_, e)| match e.geometry {
            Geometry::Circle { radius, .. } => Some(radius),
            _ => None,
        })
        .expect("a circle");
    h.click_on("Exit Workbench");
    h.wait();

    h.click_on("Pocket");
    if panel_error(&h).is_some() {
        h.click_on("Sketch.2");
    }
    h.retype("Length", "10");
    h.click_on("OK");
    h.wait();
    assert!(h.app.state.panel.is_none(), "{:?}", panel_error(&h));
    let cut = std::f64::consts::PI * radius * radius * 10.0;
    close(volume(&mut h), 24_000.0 - cut);

    // One step per OK, then the sketching, then the pad.
    undo(&mut h);
    assert!(!has(&h, "Pocket.1") && has(&h, "Sketch.2"));
    close(volume(&mut h), 24_000.0);
    undo(&mut h);
    undo(&mut h);
    assert!(!has(&h, "Sketch.2") && has(&h, "Pad.1"));
    undo(&mut h);
    assert!(!has(&h, "Pad.1") && has(&h, "Sketch.1"));
}
