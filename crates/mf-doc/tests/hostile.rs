//! Malformed containers and journals must produce errors, never panics,
//! hangs or unbounded allocations.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;
use common::*;
use mf_doc::container::{MAX_DECODED_BYTES, MAX_SECTIONS};
use mf_doc::*;
use proptest::prelude::*;
use std::io::Cursor;

/// A valid file with a raw manifest, LZ4 tree and LZ4 and raw extras.
fn sample() -> &'static [u8] {
    static BYTES: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    BYTES.get_or_init(|| {
        let mut d = part();
        d.mark_order_dependent("feat").unwrap();
        let a = add(&mut d, "feat", 1.5, &[]);
        let b = add(&mut d, "feat", 2.0, &[a]);
        add(&mut d, "f", 3.0, &[a, b]);
        let root = d.root();
        d.transact("i", |tx| {
            tx.add_instance(root, "i", "p.mfd", SourceNode::External(1), IDENTITY)?;
            tx.add_instance(root, "j", "", SourceNode::Embedded(a), IDENTITY)
        })
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.mfd");
        let extra = [
            Section::new(*b"DISP", Codec::Lz4, &[5u8; 600]),
            Section::new(*b"THMB", Codec::Raw, b"png bytes"),
        ];
        save_document(&path, &d, &extra).unwrap();
        std::fs::read(path).unwrap()
    })
}

/// Uses whatever loaded, so that latent panics surface.
fn exercise(mut doc: Document) {
    let _ = doc.instances().with_limit(10_000).count();
    let _ = doc.topological_order();
    let root = doc.root();
    let _ = doc.transact("add", |tx| tx.add(root, NodeSpec::new("feat", "z")));
    doc.rebuild(&EvaluatorRegistry::new());
    doc.undo();
}

/// Feeds bytes to every reader.
fn feed(bytes: &[u8]) {
    let raw = Container::from_bytes(bytes);
    if let Ok(c) = &raw {
        let stored: usize = c.sections.iter().map(|s| s.stored().len()).sum();
        assert!(stored <= bytes.len());
        for s in &c.sections {
            if let Ok(data) = s.data() {
                assert!(data.len() <= s.stored().len() * 255 + 16);
            }
        }
    }
    let _ = Container::from_reader(Cursor::new(bytes));
    // As a file, and as the journal of a document.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.mfd");
    let journal = recovery_path(&path);
    std::fs::write(&journal, bytes).unwrap();
    if let Ok(mut f) = ContainerFile::open(&journal) {
        for tag in f.tags().collect::<Vec<_>>() {
            let _ = f.section(tag);
        }
    }
    let found = find_recovery(&path).unwrap().unwrap();
    if let Ok(loaded) = load_document(&found.journal) {
        exercise(loaded.document);
    }
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

/// Recomputes checksums so that damage reaches the decoders behind them.
fn reseal(b: &mut [u8]) {
    if b.len() < 12 {
        return;
    }
    let count = u32::from_le_bytes(b[8..12].try_into().unwrap()) as usize;
    for i in 0..count.min(8) {
        let at = 12 + i * 33;
        if at + 33 > b.len() {
            return;
        }
        let offset = u64_at(b, at + 4) as usize;
        let Some(end) = offset.checked_add(u64_at(b, at + 12) as usize) else {
            continue;
        };
        if let Some(body) = b.get(offset..end) {
            let crc = crc32fast::hash(body).to_le_bytes();
            b[at + 28..at + 32].copy_from_slice(&crc);
        }
    }
}

fn number() -> impl Strategy<Value = u64> {
    prop_oneof![
        Just(u64::MAX),
        Just(u64::MAX - 8),
        Just(1u64 << 62),
        Just(u64::from(u32::MAX)),
        0u64..5000,
        any::<u64>(),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn flipped_bytes(
        flips in prop::collection::vec((any::<prop::sample::Index>(), 1u8..), 1..=8),
        seal in any::<bool>(),
    ) {
        let mut b = sample().to_vec();
        for (at, bits) in flips {
            let i = at.index(b.len());
            b[i] ^= bits;
        }
        if seal {
            reseal(&mut b);
        }
        feed(&b);
    }

    #[test]
    fn truncated(at in any::<prop::sample::Index>()) {
        let len = at.index(sample().len());
        let b = &sample()[..len];
        prop_assert!(Container::from_bytes(b).is_err());
        feed(b);
    }

    #[test]
    fn overwritten_table_fields(
        writes in prop::collection::vec((0usize..4, 0usize..6, number()), 1..6),
        seal in any::<bool>(),
    ) {
        let mut b = sample().to_vec();
        for (entry, field, value) in writes {
            let base = 12 + entry * 33;
            // Version, count, then offset, stored length, raw length, crc+codec.
            let (at, len) = match field {
                0 => (4, 4),
                1 => (8, 4),
                2 => (base + 4, 8),
                3 => (base + 12, 8),
                4 => (base + 20, 8),
                _ => (base + 28, 5),
            };
            b[at..at + len].copy_from_slice(&value.to_le_bytes()[..len]);
        }
        if seal {
            reseal(&mut b);
        }
        feed(&b);
    }

    /// Correct checksums around damaged JSON reach the parser and validator.
    #[test]
    fn damaged_json(
        edits in prop::collection::vec(
            (any::<prop::sample::Index>(), prop_oneof![
                Just(""), Just("9"), Just("18446744073709551615"), Just("-1"), Just("["),
                Just("{}"), Just("null"), Just("\""), Just("../"), Just("1"), Just("2"),
            ], 0usize..4),
            1..5,
        ),
        which in 0usize..2,
    ) {
        let mut c = Container::from_bytes(sample()).unwrap();
        let tag = c.sections[which].tag();
        let mut text = c.sections[which].data().unwrap();
        for (at, insert, remove) in edits {
            let i = at.index(text.len().max(1)).min(text.len());
            let end = (i + remove).min(text.len());
            text.splice(i..end, insert.bytes());
        }
        c.sections[which] = Section::new(tag, Codec::Lz4, &text);
        feed(&c.to_bytes().unwrap());
    }

    #[test]
    fn random_bytes(mut b in prop::collection::vec(any::<u8>(), 0..300), magic in any::<bool>()) {
        if magic && b.len() >= 8 {
            b[..8].copy_from_slice(b"MFLD\x01\0\0\0");
        }
        feed(&b);
    }
}

fn table(entries: &[(&[u8; 4], u64, u64)], tail: usize) -> Vec<u8> {
    let mut b = b"MFLD\x01\0\0\0".to_vec();
    b.extend((entries.len() as u32).to_le_bytes());
    for (tag, offset, len) in entries {
        b.extend(*tag);
        b.extend(offset.to_le_bytes());
        b.extend(len.to_le_bytes());
        b.extend(len.to_le_bytes());
        b.extend(crc32fast::hash(&vec![0; *len as usize]).to_le_bytes());
        b.push(0);
    }
    b.resize(b.len() + tail, 0);
    b
}

fn table_error(bytes: &[u8]) -> bool {
    matches!(
        Container::from_bytes(bytes),
        Err(DocError::BadSectionTable(_))
    )
}

#[test]
fn overlapping_and_disordered_tables_are_rejected() {
    let start = 12 + 2 * 33;
    let good = table(&[(b"AAAA", start, 4), (b"BBBB", start + 4, 4)], 8);
    assert!(Container::from_bytes(&good).is_ok());
    // Same bytes twice, partial overlap, reversed order, inside the table.
    for [a, b] in [
        [(start, 8), (start, 8)],
        [(start, 6), (start + 4, 4)],
        [(start + 4, 4), (start, 4)],
        [(0, 8), (start, 4)],
    ] {
        let bad = table(&[(b"AAAA", a.0, a.1), (b"BBBB", b.0, b.1)], 8);
        assert!(table_error(&bad), "{a:?} {b:?}");
    }
}

#[test]
fn section_count_is_capped() {
    let mut b = b"MFLD\x01\0\0\0".to_vec();
    b.extend(u32::MAX.to_le_bytes());
    assert!(table_error(&b));
    let many = Container {
        sections: vec![Section::new(*b"AAAA", Codec::Raw, b""); MAX_SECTIONS + 1],
    };
    assert!(many.to_bytes().is_err());
}

#[test]
fn declared_lengths_are_bounded_before_allocating() {
    let s = Section::new(*b"AAAA", Codec::Lz4, &[0; 4096]);
    assert_eq!(s.data_with_limit(4096).unwrap().len(), 4096);
    assert!(matches!(
        s.data_with_limit(4095),
        Err(DocError::Decompress(_))
    ));
    let mut b = Container { sections: vec![s] }.to_bytes().unwrap();
    for raw in [u64::MAX, MAX_DECODED_BYTES + 1, 1 << 40, 4097, 4095] {
        b[12 + 20..12 + 28].copy_from_slice(&raw.to_le_bytes());
        let c = Container::from_bytes(&b).unwrap();
        assert!(matches!(c.sections[0].data(), Err(DocError::Decompress(_))));
    }
}

fn load_parts(tree: &str) -> Result<LoadedDocument> {
    let manifest = br#"{"app_version":"0","kind":"part","schema_version":1,
        "units":{},"tolerance":{"linear":1e-5,"angular":1e-11}}"#;
    let c = Container {
        sections: vec![
            Section::new(*b"MANI", Codec::Raw, manifest),
            Section::new(*b"TREE", Codec::Lz4, tree.as_bytes()),
        ],
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("j.mfd");
    c.save(&path).unwrap();
    load_document(&path)
}

#[test]
fn exhausted_node_ids_are_refused() {
    let tree = format!(
        r#"{{"name":"p","root":1,"next_id":{},"nodes":[{{"id":1,"kind":"part","name":"p"}}]}}"#,
        u64::MAX
    );
    assert!(matches!(
        load_parts(&tree),
        Err(DocError::InvalidDocument(_))
    ));
}

#[test]
fn deeply_nested_json_is_an_error_not_a_stack_overflow() {
    let tree = "[".repeat(1_000_000);
    assert!(matches!(load_parts(&tree), Err(DocError::Json(_))));
    let tree = format!(r#"{{"x":{tree}"#);
    assert!(matches!(load_parts(&tree), Err(DocError::Json(_))));
}
