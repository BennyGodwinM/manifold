//! The binary mesh form, including hostile input.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use mf_math::Frame;
use mf_tess::{FORMAT_VERSION, Mesh, TessError, TessOptions};
use proptest::prelude::*;

fn sample(kind: usize) -> Mesh {
    mesh(
        &primitive(kind, Frame::world(), 10.0, 0.4, 0.5),
        &TessOptions::default(),
    )
}

/// What a successful read guarantees.
fn assert_valid(m: &Mesh) {
    assert_eq!(m.positions.len(), m.normals.len());
    assert!(m.indices.len().is_multiple_of(3) && m.edge_lines.len().is_multiple_of(2));
    assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()));
    assert!(
        m.positions
            .iter()
            .chain(&m.normals)
            .chain(&m.edge_lines)
            .flatten()
            .all(|x| x.is_finite())
    );
    assert!(
        m.face_ranges
            .iter()
            .all(|(_, r)| r.end as usize <= m.indices.len())
    );
    assert!(
        m.edge_ranges
            .iter()
            .all(|(_, r)| r.end as usize <= m.edge_lines.len())
    );
}

#[test]
fn round_trip_is_exact() {
    for kind in 0..KINDS {
        let m = sample(kind);
        let bytes = m.to_bytes();
        let back = Mesh::from_bytes(&bytes).unwrap();
        assert_eq!(back, m);
        assert_eq!(back.to_bytes(), bytes);
    }
}

#[test]
fn empty_mesh_round_trips() {
    let m = Mesh::default();
    assert_eq!(Mesh::from_bytes(&m.to_bytes()).unwrap(), m);
}

#[test]
fn other_versions_are_refused() {
    let mut bytes = sample(0).to_bytes();
    bytes[3] = FORMAT_VERSION + 1;
    assert_eq!(
        Mesh::from_bytes(&bytes),
        Err(TessError::Decode("tess.data.unsupported_version"))
    );
}

#[test]
fn every_truncation_is_an_error() {
    let bytes = sample(0).to_bytes();
    for n in 0..bytes.len() {
        assert!(Mesh::from_bytes(&bytes[..n]).is_err(), "{n}");
    }
    let mut longer = bytes;
    longer.push(0);
    assert!(Mesh::from_bytes(&longer).is_err());
}

#[test]
fn huge_counts_are_refused_before_allocating() {
    for slot in 0..5 {
        let mut bytes = Mesh::default().to_bytes();
        bytes[4 + 4 * slot..8 + 4 * slot].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(Mesh::from_bytes(&bytes).is_err());
    }
}

#[test]
fn bad_contents_are_refused() {
    let good = sample(0);
    let mut m = good.clone();
    m.indices[0] = m.positions.len() as u32;
    assert!(Mesh::from_bytes(&m.to_bytes()).is_err());
    let mut m = good.clone();
    m.positions[0][1] = f32::NAN;
    assert!(Mesh::from_bytes(&m.to_bytes()).is_err());
    let mut m = good.clone();
    m.face_ranges[0].1.end += 3;
    assert!(Mesh::from_bytes(&m.to_bytes()).is_err());
    let mut m = good.clone();
    m.face_ranges.swap(0, 1);
    assert!(Mesh::from_bytes(&m.to_bytes()).is_err());
    let mut m = good;
    m.edge_ranges.pop();
    assert!(Mesh::from_bytes(&m.to_bytes()).is_err());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn random_bytes_never_panic(bytes in prop::collection::vec(any::<u8>(), 0..512)) {
        if let Ok(m) = Mesh::from_bytes(&bytes) {
            assert_valid(&m);
        }
    }

    #[test]
    fn random_bodies_after_a_good_header_never_panic(
        counts in prop::array::uniform5(0u32..6),
        tail in prop::collection::vec(any::<u8>(), 0..600),
    ) {
        let mut bytes = b"MFM\x01".to_vec();
        for c in counts {
            bytes.extend_from_slice(&c.to_le_bytes());
        }
        let [nv, ni, nf, nl, ne] = counts;
        let need = 24 * nv + 4 * ni + 12 * (nf + nl + ne);
        let mut body = tail;
        body.resize(need as usize, 0);
        bytes.extend(body);
        if let Ok(m) = Mesh::from_bytes(&bytes) {
            assert_valid(&m);
        }
    }

    #[test]
    fn mutated_buffers_never_panic(
        kind in 0..3usize,
        changes in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..8),
    ) {
        let mut bytes = sample(kind).to_bytes();
        for (at, value) in changes {
            let i = at.index(bytes.len());
            bytes[i] = value;
        }
        if let Ok(m) = Mesh::from_bytes(&bytes) {
            assert_valid(&m);
        }
    }
}
