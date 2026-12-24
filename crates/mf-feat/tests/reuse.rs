//! Display meshes built from face meshes kept from the solid before are the
//! meshes of the solid from scratch, triangle for triangle, and cost only the
//! faces the change made.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use mf_feat::ShapeCache;
use mf_math::{DVec3, Frame, Tol};
use mf_ops::primitives::{block, cylinder};
use mf_tess::{LodSet, Mesh};
use mf_topo::Body;

/// Triangles of every face of every shape, by their corner positions, in an
/// order that does not depend on how the faces are divided into shapes.
fn faces(cache: &mut ShapeCache, body: &Arc<Body>, level: usize) -> Vec<Vec<[u32; 9]>> {
    let mut out = Vec::new();
    for (_, key) in cache.ensure_split(body).unwrap() {
        let meshes = cache.get(key).unwrap();
        let mesh: &Mesh = &meshes.lods[level];
        for (_, range) in &mesh.face_ranges {
            let indices = &mesh.indices[range.start as usize..range.end as usize];
            let corner = |i: u32| mesh.positions[i as usize].map(f32::to_bits);
            out.push(
                indices
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|t| {
                        let [a, b, c] = [corner(t[0]), corner(t[1]), corner(t[2])];
                        [a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2]]
                    })
                    .collect(),
            );
        }
    }
    out.sort();
    out
}

fn drilled(plate: &Arc<Body>, x: f64, y: f64, tol: &Tol) -> Arc<Body> {
    let at = Frame::from_origin_z(DVec3::new(x, y, -1.0), DVec3::Z).unwrap();
    let tool = cylinder(at, 3.0, 12.0, tol).unwrap();
    Arc::new(mf_ops::subtract(plate, &tool, tol, &Default::default()).unwrap())
}

#[test]
fn a_change_meshes_its_faces_only_and_gives_the_same_triangles() {
    let tol = Tol::default();
    let mut before = Arc::new(block(Frame::world(), 200.0, 200.0, 10.0, &tol).unwrap());
    for i in 0..6 {
        before = drilled(&before, 20.0 + 25.0 * f64::from(i), 30.0, &tol);
    }
    let after = drilled(&before, 100.0, 150.0, &tol);

    let mut kept = ShapeCache::new(LodSet::default());
    faces(&mut kept, &before, 0);
    let first = kept.faces_meshed();
    let levels = LodSet::default().levels().len();
    for level in 0..levels {
        let mut fresh = ShapeCache::new(LodSet::default());
        assert_eq!(
            faces(&mut kept, &after, level),
            faces(&mut fresh, &after, level)
        );
        let whole = mf_tess::tessellate(&after, &LodSet::default().levels()[level]).unwrap();
        assert_eq!(
            faces(&mut kept, &after, level).iter().flatten().count(),
            whole.triangle_count()
        );
    }
    // The new hole and the two faces it goes through, at each level.
    let again = kept.faces_meshed() - first;
    assert!(again < after.face_ids().len() * levels, "{again}");
    assert!(again <= 5 * levels, "{again}");
}

#[test]
fn a_feature_of_many_faces_is_shown_in_parts_and_a_change_rebuilds_few() {
    let tol = Tol::default();
    let lumps = |tall: usize| {
        let parts: Vec<Body> = (0..150)
            .map(|i| {
                let at = DVec3::new(f64::from(i % 15) * 20.0, f64::from(i / 15) * 20.0, 0.0);
                let frame = Frame::from_origin_z(at, DVec3::Z).unwrap();
                let high = if i as usize == tall { 7.0 } else { 5.0 };
                block(frame, 10.0, 10.0, high, &tol).unwrap()
            })
            .collect();
        Arc::new(Body::merge(&parts, &tol).unwrap())
    };
    let (before, after) = (lumps(usize::MAX), lumps(70));
    let mut kept = ShapeCache::new(LodSet::default());
    let first = kept.ensure_split(&before).unwrap();
    assert!(first.len() > 2, "{}", first.len());
    let second = kept.ensure_split(&after).unwrap();
    let new = second
        .iter()
        .filter(|(_, key)| !first.iter().any(|(_, k)| k == key))
        .count();
    assert!((1..=2).contains(&new), "{new} of {}", second.len());
    let mut fresh = ShapeCache::new(LodSet::default());
    assert_eq!(faces(&mut kept, &after, 0), faces(&mut fresh, &after, 0));
}
