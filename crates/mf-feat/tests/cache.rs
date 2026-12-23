//! Shape cache and display cache.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::sync::Arc;

use mf_doc::{Codec, NodeId, Section};
use mf_feat::{
    DISP_TAG, DisplayCache, FeatError, NodeDisplay, ShapeCache, ShapeKey, hash::Fnv128,
    lod_fingerprint,
};
use mf_math::{Frame, Tol};
use mf_ops::primitives;
use mf_tess::LodSet;
use mf_topo::Body;
use proptest::prelude::*;

fn bodies() -> Vec<Arc<Body>> {
    let (f, t) = (Frame::world(), Tol::default());
    vec![
        Arc::new(primitives::block(f, 1.0, 2.0, 3.0, &t).unwrap()),
        Arc::new(primitives::sphere(f, 2.0, &t).unwrap()),
        Arc::new(primitives::block(f, 1.0, 2.0, 3.0, &t).unwrap()),
        Arc::new(primitives::torus(f, 5.0, 1.0, &t).unwrap()),
    ]
}

fn filled() -> DisplayCache {
    let mut cache = ShapeCache::new(LodSet::default());
    let keys: Vec<ShapeKey> = cache
        .ensure(&bodies()[..2])
        .into_iter()
        .map(Result::unwrap)
        .collect();
    let mut out = DisplayCache {
        lod_fingerprint: lod_fingerprint(cache.lods()).unwrap(),
        ..DisplayCache::default()
    };
    for (i, &key) in keys.iter().enumerate() {
        out.shapes.insert(key, cache.get(key).unwrap().clone());
        out.nodes.insert(
            NodeId(i as u64 + 2),
            NodeDisplay {
                fingerprint: 7,
                keys: vec![key],
                error: None,
            },
        );
    }
    out.nodes.insert(
        NodeId(9),
        NodeDisplay {
            fingerprint: 1,
            keys: vec![],
            error: Some("broken: reason".into()),
        },
    );
    out
}

#[test]
fn identical_bodies_share_one_mesh_set() {
    let mut cache = ShapeCache::new(LodSet::default());
    let keys: Vec<_> = cache
        .ensure(&bodies())
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(keys[0], keys[2]);
    assert_ne!(keys[0], keys[1]);
    assert_eq!(cache.len(), 3);
    assert_eq!(cache.tessellations(), 3);
    cache.ensure(&bodies());
    assert_eq!(cache.tessellations(), 3);
    assert_eq!(cache.get(keys[0]).unwrap().lods.len(), 3);
    assert!(!cache.get(keys[0]).unwrap().bounds.is_empty());
}

#[test]
fn meshing_does_not_depend_on_thread_count() {
    let run = |n| {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(n)
            .build()
            .unwrap();
        pool.install(|| {
            let mut cache = ShapeCache::new(LodSet::default());
            let keys = cache.ensure(&bodies());
            keys.into_iter()
                .map(|k| {
                    let k = k.unwrap();
                    (
                        k,
                        cache
                            .get(k)
                            .unwrap()
                            .lods
                            .iter()
                            .map(|m| m.to_bytes())
                            .collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(run(1), run(8));
}

#[test]
fn retain_keeps_used_and_some_spares() {
    let mut cache = ShapeCache::new(LodSet::default());
    let keys: Vec<_> = cache
        .ensure(&bodies())
        .into_iter()
        .map(Result::unwrap)
        .collect();
    cache.retain(&BTreeSet::from([keys[1]]), 1);
    assert_eq!(cache.len(), 2);
    assert!(cache.get(keys[1]).is_some());
    cache.retain(&BTreeSet::new(), 0);
    assert!(cache.is_empty());
}

#[test]
fn hash_is_fnv1a_128() {
    let mut h = Fnv128::default();
    h.update(b"");
    assert_eq!(h.finish(), 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d);
    h.update(b"a");
    assert_eq!(h.finish(), 0xd228_cb69_6f1a_8caf_7891_2b70_4e4a_8964);
}

#[test]
fn display_round_trip_is_exact() {
    let cache = filled();
    let bytes = cache.encode().unwrap();
    let again = DisplayCache::decode(&bytes).unwrap();
    assert_eq!(again, cache);
    assert_eq!(again.encode().unwrap(), bytes);
    let section = cache.to_section().unwrap();
    assert_eq!(section.tag(), DISP_TAG);
    assert_eq!(DisplayCache::from_section(&section).unwrap(), cache);
}

#[test]
fn newer_version_is_named() {
    let mut bytes = filled().encode().unwrap();
    bytes[4] = 9;
    assert!(matches!(
        DisplayCache::decode(&bytes),
        Err(FeatError::DisplayVersion(9))
    ));
}

#[test]
fn every_truncation_and_trailing_byte_is_refused() {
    let bytes = filled().encode().unwrap();
    for n in (0..bytes.len())
        .step_by(97)
        .chain(bytes.len() - 40..bytes.len())
    {
        assert!(DisplayCache::decode(&bytes[..n]).is_err(), "{n}");
    }
    let mut longer = bytes;
    longer.push(0);
    assert!(DisplayCache::decode(&longer).is_err());
}

#[test]
fn huge_counts_do_not_allocate() {
    let mut bytes = b"MDSP".to_vec();
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&[0; 16]);
    bytes.extend_from_slice(&u32::MAX.to_le_bytes());
    assert!(DisplayCache::decode(&bytes).is_err());
}

#[test]
fn missing_shape_reference_is_refused() {
    let mut cache = filled();
    cache.nodes.values_mut().next().unwrap().keys = vec![ShapeKey(5)];
    assert!(DisplayCache::decode(&cache.encode().unwrap()).is_err());
}

#[test]
fn garbage_section_is_refused() {
    let section = Section::new(DISP_TAG, Codec::Lz4, b"not a cache");
    assert!(DisplayCache::from_section(&section).is_err());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn random_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
        let _ = DisplayCache::decode(&bytes);
        let mut with_header = b"MDSP\x01\0\0\0".to_vec();
        with_header.extend(bytes);
        let _ = DisplayCache::decode(&with_header);
    }

    #[test]
    fn mutated_bytes_never_panic(edits in proptest::collection::vec((any::<usize>(), any::<u8>()), 1..8)) {
        static BYTES: std::sync::LazyLock<Vec<u8>> =
            std::sync::LazyLock::new(|| filled().encode().unwrap());
        let mut bytes = BYTES.clone();
        let n = bytes.len();
        for (i, b) in edits {
            // Favour the structural bytes near both ends.
            let at = if i % 2 == 0 { i / 2 % 200 } else { n - 1 - (i / 2 % 200) };
            bytes[at] = b;
        }
        let _ = DisplayCache::decode(&bytes);
    }
}
