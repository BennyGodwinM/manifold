//! One case per kind of snap: the pointer near a target produces exactly that
//! snap and that constraint, and Shift or the setting suppresses it.

use egui::Modifiers;
use mf_cmd::SettingValue;
use mf_math::DVec2;
use mf_sketch::{ConstraintKind as K, EntityId};
use serde_json::json;

use super::*;
use crate::sketcher::snap::{At, Dir, Snap};

/// A slanted line, a vertical one crossing it and a circle.
fn scene() -> (Harness, [EntityId; 3]) {
    let mut h = sketching();
    let sketch = node(&h);
    h.run(
        "sketch.edit",
        json!({"node": sketch, "ops": [
            {"op": "add_point", "at": [-40.0, -30.0]},
            {"op": "add_point", "at": [-10.0, -12.0]},
            {"op": "add_line", "start": 0, "end": 1},
            {"op": "add_point", "at": [-20.0, -30.0]},
            {"op": "add_point", "at": [-20.0, 4.0]},
            {"op": "add_line", "start": 3, "end": 4},
            {"op": "add_point", "at": [20.0, 16.0]},
            {"op": "add_circle", "center": 6, "radius": 8.0},
        ]}),
    );
    let s = current(&h);
    let lines = line_ids(&s);
    let circle = ids(&s, |g| matches!(g, mf_sketch::Geometry::Circle { .. }))[0];
    (h, [lines[0], lines[1], circle])
}

#[derive(Debug, Clone, Copy)]
enum Kind {
    Grid,
    Point,
    Midpoint,
    Centre,
    Curve,
    Intersection,
    Horizontal,
    Vertical,
    Alignment,
    Parallel,
    Perpendicular,
    Tangent,
}

impl Kind {
    const ALL: [Self; 12] = [
        Self::Grid,
        Self::Point,
        Self::Midpoint,
        Self::Centre,
        Self::Curve,
        Self::Intersection,
        Self::Horizontal,
        Self::Vertical,
        Self::Alignment,
        Self::Parallel,
        Self::Perpendicular,
        Self::Tangent,
    ];

    /// The tool, the clicks before, and where the pointer goes.
    fn case(self) -> (&'static str, Option<[f64; 2]>, [f64; 2]) {
        match self {
            Self::Grid => ("point", None, [10.4, 6.5]),
            Self::Point => ("line", Some([6.0, 30.0]), [-39.4, -30.5]),
            Self::Midpoint => ("point", None, [-24.6, -21.4]),
            Self::Centre => ("line", Some([6.0, 30.0]), [20.5, 15.6]),
            Self::Curve => ("point", None, [-30.3, -23.6]),
            Self::Intersection => ("point", None, [-19.5, -17.6]),
            Self::Horizontal => ("line", Some([6.0, -4.0]), [30.3, -3.5]),
            Self::Vertical => ("line", Some([6.0, -30.0]), [6.6, -8.3]),
            Self::Alignment => ("point", None, [-10.6, 34.3]),
            Self::Parallel => ("line", Some([-4.0, 26.0]), [11.2, 34.6]),
            Self::Perpendicular => ("line", Some([14.0, -34.0]), [2.4, -14.4]),
            Self::Tangent => ("line", Some([-10.0, 16.0]), [18.2, 23.4]),
        }
    }

    fn matches(self, snap: &Snap, [slant, upright, circle]: [EntityId; 3]) -> bool {
        match self {
            Self::Grid => {
                snap.at == Some(At::Grid) && snap.pos.distance(DVec2::new(10.0, 6.0)) < 1e-9
            }
            Self::Point => matches!(snap.at, Some(At::Point(_))),
            Self::Midpoint => snap.at == Some(At::Midpoint(slant)),
            Self::Centre => matches!(snap.at, Some(At::Centre(_))),
            Self::Curve => snap.at == Some(At::Curve(slant)),
            Self::Intersection => snap.at == Some(At::Intersection(slant, upright)),
            Self::Horizontal => snap.dir == Some(Dir::Horizontal),
            Self::Vertical => snap.dir == Some(Dir::Vertical),
            Self::Alignment => !snap.aligned.is_empty() && snap.pos.x == -10.0,
            Self::Parallel => snap.dir == Some(Dir::Parallel(slant)),
            Self::Perpendicular => snap.dir == Some(Dir::Perpendicular(slant)),
            Self::Tangent => snap.dir == Some(Dir::Tangent(circle)),
        }
    }

    /// Whether the sketch holds what the snap should have made of it.
    fn constrained(self, s: &Sketch, [slant, upright, circle]: [EntityId; 3]) -> bool {
        let new_line = line_ids(s).get(2).copied();
        let kinds = kinds(s);
        match self {
            Self::Grid | Self::Alignment => kinds.is_empty(),
            // The new line shares the existing point.
            Self::Point | Self::Centre => {
                let target = if matches!(self, Self::Point) {
                    point_at(s, -40.0, -30.0)
                } else {
                    point_at(s, 20.0, 16.0)
                };
                new_line.is_some_and(|l| s.entity(l).unwrap().geometry.points().contains(&target))
                    && kinds.is_empty()
            }
            Self::Midpoint => has(
                s,
                |c| matches!(c, K::Midpoint { line, .. } if *line == slant),
            ),
            Self::Curve => {
                kinds == ["Coincident"]
                    && has(s, |c| matches!(c, K::Coincident { b, .. } if *b == slant))
            }
            Self::Intersection => {
                kinds == ["Coincident", "Coincident"]
                    && has(s, |c| matches!(c, K::Coincident { b, .. } if *b == upright))
            }
            Self::Horizontal => kinds == ["Horizontal"],
            Self::Vertical => kinds == ["Vertical"],
            Self::Parallel => has(
                s,
                |c| matches!(c, K::Parallel { a, b } if *a == slant && Some(*b) == new_line),
            ),
            Self::Perpendicular => has(
                s,
                |c| matches!(c, K::Perpendicular { a, b } if *a == slant && Some(*b) == new_line),
            ),
            Self::Tangent => has(
                s,
                |c| matches!(c, K::Tangent { a, b } if *a == circle && Some(*b) == new_line),
            ),
        }
    }

    fn setting(self) -> String {
        format!("sketch.snap.{}", format!("{self:?}").to_lowercase())
    }
}

/// Draws up to the last click, moves there and returns the snap, then clicks.
fn run(kind: Kind, modifiers: Modifiers, off: bool) -> (Harness, [EntityId; 3], Snap) {
    let (mut h, made) = scene();
    if off {
        h.app
            .state
            .config
            .settings
            .set(&kind.setting(), SettingValue::Bool(false))
            .unwrap();
    }
    let (id, first, [x, y]) = kind.case();
    tool(&mut h, id);
    if let Some([x, y]) = first {
        at(&mut h, x, y);
    }
    let p = screen(&h, x, y);
    h.time += 1.0;
    modifier(&mut h, p, modifiers, None);
    h.settle();
    let snap = h.app.state.sketch.as_ref().unwrap().snap.clone().unwrap();
    click_with(&mut h, p, modifiers);
    (h, made, snap)
}

#[test]
fn every_kind_snaps_and_constrains() {
    for kind in Kind::ALL {
        let (h, made, snap) = run(kind, Modifiers::NONE, false);
        assert!(kind.matches(&snap, made), "{kind:?}: {snap:?}");
        let s = current(&h);
        assert!(kind.constrained(&s, made), "{kind:?}: {:?}", kinds(&s));
    }
}

#[test]
fn shift_suspends_every_kind() {
    for kind in Kind::ALL {
        let (h, _, snap) = run(kind, Modifiers::SHIFT, false);
        let (_, _, [x, y]) = kind.case();
        assert!(
            snap.at.is_none() && snap.dir.is_none(),
            "{kind:?}: {snap:?}"
        );
        assert!(
            snap.pos.distance(DVec2::new(x, y)) < 1e-3,
            "{kind:?}: {snap:?}"
        );
        assert_eq!(current(&h).constraints().count(), 0, "{kind:?}");
    }
}

#[test]
fn each_kind_has_its_own_switch() {
    for kind in Kind::ALL {
        let (_, made, snap) = run(kind, Modifiers::NONE, true);
        assert!(!kind.matches(&snap, made), "{kind:?}: {snap:?}");
    }
}

#[test]
fn without_detected_constraints_a_snap_only_places() {
    let (mut h, _) = scene();
    h.app
        .state
        .config
        .settings
        .set("sketch.constraints_detected", SettingValue::Bool(false))
        .unwrap();
    tool(&mut h, "line");
    at(&mut h, -39.4, -30.5);
    at(&mut h, -39.8, 20.0);
    let s = current(&h);
    assert_eq!(s.constraints().count(), 0);
    assert_eq!(points(&s), 7);
}
