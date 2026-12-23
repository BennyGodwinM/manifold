//! Random profiles.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod sweep_common;

use std::f64::consts::TAU;

use mf_math::DVec2;
use mf_ops::primitives;
use mf_ops::sweep::{Profile, extrude};
use proptest::prelude::*;
use sweep_common::*;

/// A star-shaped polygon about `c` with radii in `[0.5, 1] r`, and one of its
/// vertex counts. Convex when all radii are equal.
fn polygon_points(c: DVec2, r: f64, radii: &[f64]) -> Vec<DVec2> {
    let n = radii.len();
    radii
        .iter()
        .enumerate()
        .map(|(i, k)| c + DVec2::from_angle(TAU * i as f64 / n as f64) * r * k)
        .collect()
}

fn radii() -> impl Strategy<Value = Vec<f64>> {
    prop_oneof![
        (3usize..12).prop_map(|n| vec![1.0; n]),
        prop::collection::vec(0.5f64..1.0, 5..14),
    ]
}

/// Star outer loop with up to four holes well inside it, to the right of the
/// `y` axis.
fn profiles() -> impl Strategy<Value = Profile> {
    (
        radii(),
        1.0f64..40.0,
        prop::collection::vec((radii(), any::<bool>()), 0..5),
    )
        .prop_map(|(outer, r, holes)| {
            let c = v(2.0 * r, 0.0);
            let mut p = polygon(&polygon_points(c, r, &outer));
            // A star of at least five points of radius 0.5 holds this disc.
            let core = 0.5
                * r
                * (TAU / 6.0)
                    .cos()
                    .min((TAU / (2.0 * outer.len() as f64)).cos());
            for (i, (hole, round)) in holes.into_iter().enumerate() {
                let centre = c + DVec2::from_angle(TAU * i as f64 / 4.0) * core * 0.5;
                let size = core * 0.3;
                let first = 100 * (i as u64 + 1);
                p.holes.push(if round {
                    circle(centre, size, first)
                } else {
                    chain(&polygon_points(centre, size, &hole), first)
                });
            }
            p
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn extrusions_are_area_times_height(p in profiles(), a in -20.0f64..20.0, h in 0.5f64..30.0) {
        check_prism(&p, a, a + h);
    }

    #[test]
    fn revolutions_obey_pappus(p in profiles(), start in -6.0f64..6.0, angle in 0.01f64..6.2) {
        check_turn(&p, start, angle);
        check_turn(&p, start, TAU);
    }

    #[test]
    fn extrusion_matches_the_prism(outer in radii(), r in 1.0f64..40.0, h in 0.5f64..30.0) {
        let points = polygon_points(DVec2::ZERO, r, &outer);
        let f = tilted();
        let a = mass(&extrude(&polygon(&points), f, 0.0, h, None, 0.0, &tol()).unwrap());
        let b = mass(&primitives::prism(f, &points, h, &tol()).unwrap());
        close("volume", a.volume, b.volume, 1e-10);
        close("area", a.area, b.area, 1e-10);
        prop_assert!(a.centroid.distance(b.centroid) < 1e-9 * (1.0 + b.centroid.length()));
        prop_assert!(a.inertia.abs_diff_eq(b.inertia, 1e-9 * b.inertia.x_axis.length()));
    }
}
