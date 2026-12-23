//! The `.mfd` container and document persistence.
//!
//! Layout (little-endian): magic `MFLD`, version `u32`, section count `u32`,
//! then per section `{tag [u8;4], offset u64, stored_len u64, raw_len u64,
//! crc32 u32, codec u8}`, then the section payloads. Offsets count from the
//! start of the file; the CRC32 covers the stored (possibly compressed)
//! bytes; codec 1 is an LZ4 block. Payloads follow the table in table order
//! without overlapping, and there are at most [`MAX_SECTIONS`] of them.

use crate::document::{DocKind, Document, Tolerance};
use crate::error::{DocError, Result};
use crate::migrations::Migrations;
use crate::node::{Node, NodeId};
use crate::product::check_instance_path;
use crate::sequence::{IN_WORK, Sequences};
use crate::units::Units;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// File magic.
pub const MAGIC: [u8; 4] = *b"MFLD";
/// Container version written and read by this build.
pub const CONTAINER_VERSION: u32 = 1;
/// Manifest section tag.
pub const MANIFEST_TAG: [u8; 4] = *b"MANI";
/// Document tree section tag.
pub const TREE_TAG: [u8; 4] = *b"TREE";

const HEADER_LEN: u64 = 12;
const ENTRY_LEN: u64 = 33;
/// Most sections a container may hold.
pub const MAX_SECTIONS: usize = 1024;
/// Largest decoded section [`Section::data`] accepts, whatever the file says.
pub const MAX_DECODED_BYTES: u64 = 1 << 30;
/// Largest decoded manifest.
const MAX_MANIFEST_BYTES: u64 = 1 << 20;
/// Highest `next_id` accepted from a file, leaving room to count upwards.
const MAX_NEXT_ID: u64 = 1 << 62;
/// An LZ4 block cannot expand by more than about this factor.
const LZ4_MAX_RATIO: u64 = 255;
/// Attempts to replace a file that another program (indexer, virus scanner)
/// briefly holds open, and the pause between them.
const RENAME_ATTEMPTS: u32 = 10;
const RENAME_PAUSE: Duration = Duration::from_millis(20);

/// How a section payload is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    /// Stored as is (codec byte 0).
    Raw,
    /// LZ4 block (codec byte 1).
    Lz4,
}

impl Codec {
    /// The codec byte.
    pub fn byte(self) -> u8 {
        match self {
            Self::Raw => 0,
            Self::Lz4 => 1,
        }
    }
}

fn tag_text(tag: [u8; 4]) -> String {
    String::from_utf8_lossy(&tag).into_owned()
}

/// One section, held in its stored form so that unknown sections survive a
/// re-save byte for byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    tag: [u8; 4],
    codec: u8,
    raw_len: u64,
    stored: Vec<u8>,
}

impl Section {
    /// Encodes `data` with the codec.
    pub fn new(tag: [u8; 4], codec: Codec, data: &[u8]) -> Self {
        let stored = match codec {
            Codec::Raw => data.to_vec(),
            Codec::Lz4 => lz4_flex::block::compress(data),
        };
        Self {
            tag,
            codec: codec.byte(),
            raw_len: data.len() as u64,
            stored,
        }
    }

    /// Four-byte tag.
    pub fn tag(&self) -> [u8; 4] {
        self.tag
    }

    /// Codec byte as stored.
    pub fn codec_byte(&self) -> u8 {
        self.codec
    }

    /// Payload bytes as stored.
    pub fn stored(&self) -> &[u8] {
        &self.stored
    }

    /// The decoded payload, at most [`MAX_DECODED_BYTES`].
    ///
    /// # Errors
    /// [`DocError::UnknownCodec`] or [`DocError::Decompress`].
    pub fn data(&self) -> Result<Vec<u8>> {
        self.data_with_limit(MAX_DECODED_BYTES)
    }

    /// The decoded payload, refusing to produce more than `limit` bytes.
    ///
    /// # Errors
    /// As [`Section::data`]; a declared length that is over the limit,
    /// impossible for the stored bytes or cannot be allocated is
    /// [`DocError::Decompress`].
    pub fn data_with_limit(&self, limit: u64) -> Result<Vec<u8>> {
        let bad = || DocError::Decompress(tag_text(self.tag));
        let stored = self.stored.len() as u64;
        let possible = match self.codec {
            0 => stored,
            1 => stored.saturating_mul(LZ4_MAX_RATIO).saturating_add(16),
            codec => {
                return Err(DocError::UnknownCodec {
                    tag: tag_text(self.tag),
                    codec,
                });
            }
        };
        if self.raw_len > possible.min(limit) || (self.codec == 0 && self.raw_len != stored) {
            return Err(bad());
        }
        let len = usize::try_from(self.raw_len).map_err(|_| bad())?;
        let mut data = Vec::new();
        data.try_reserve_exact(len).map_err(|_| bad())?;
        if self.codec == 0 {
            data.extend_from_slice(&self.stored);
        } else {
            data.resize(len, 0);
            let written =
                lz4_flex::block::decompress_into(&self.stored, &mut data).map_err(|_| bad())?;
            if written != len {
                return Err(bad());
            }
        }
        Ok(data)
    }
}

#[derive(Debug, Clone, Copy)]
struct Entry {
    tag: [u8; 4],
    offset: u64,
    stored_len: u64,
    raw_len: u64,
    crc: u32,
    codec: u8,
}

fn read_exact(r: &mut impl Read, buf: &mut [u8], what: &str) -> Result<()> {
    r.read_exact(buf).map_err(|e| {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            DocError::Truncated(what.to_owned())
        } else {
            e.into()
        }
    })
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    let mut a = [0; 4];
    a.copy_from_slice(&b[at..at + 4]);
    u32::from_le_bytes(a)
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    let mut a = [0; 8];
    a.copy_from_slice(&b[at..at + 8]);
    u64::from_le_bytes(a)
}

/// Reads and checks the header and section table.
fn read_table(r: &mut (impl Read + Seek)) -> Result<Vec<Entry>> {
    let file_len = r.seek(SeekFrom::End(0))?;
    r.seek(SeekFrom::Start(0))?;
    let mut head = [0u8; HEADER_LEN as usize];
    let have = file_len.min(HEADER_LEN) as usize;
    read_exact(r, &mut head[..have], "header")?;
    let magic_len = have.min(MAGIC.len());
    if head[..magic_len] != MAGIC[..magic_len] {
        return Err(DocError::BadMagic);
    }
    if file_len < HEADER_LEN {
        return Err(DocError::Truncated("header".into()));
    }
    let version = u32_at(&head, 4);
    if version > CONTAINER_VERSION {
        return Err(DocError::NewerContainer {
            found: version,
            supported: CONTAINER_VERSION,
        });
    }
    if version == 0 {
        return Err(DocError::UnsupportedContainer(version));
    }
    let count = u64::from(u32_at(&head, 8));
    if count > MAX_SECTIONS as u64 {
        return Err(DocError::BadSectionTable(format!(
            "{count} sections; the limit is {MAX_SECTIONS}"
        )));
    }
    let table_end = HEADER_LEN + count * ENTRY_LEN;
    if table_end > file_len {
        return Err(DocError::Truncated("section table".into()));
    }
    let mut entries = Vec::new();
    let mut tags = HashSet::new();
    // Payloads follow the table in table order, so that no byte is read
    // twice and the sections together cannot exceed the file.
    let mut free_from = table_end;
    for _ in 0..count {
        let mut b = [0u8; ENTRY_LEN as usize];
        read_exact(r, &mut b, "section table")?;
        let entry = Entry {
            tag: [b[0], b[1], b[2], b[3]],
            offset: u64_at(&b, 4),
            stored_len: u64_at(&b, 12),
            raw_len: u64_at(&b, 20),
            crc: u32_at(&b, 28),
            codec: b[32],
        };
        let Some(end) = entry
            .offset
            .checked_add(entry.stored_len)
            .filter(|&end| end <= file_len)
        else {
            return Err(DocError::Truncated(format!(
                "section '{}'",
                tag_text(entry.tag)
            )));
        };
        if entry.offset < free_from {
            return Err(DocError::BadSectionTable(format!(
                "section '{}' overlaps earlier data",
                tag_text(entry.tag)
            )));
        }
        free_from = end;
        if !tags.insert(entry.tag) {
            return Err(DocError::DuplicateSection(tag_text(entry.tag)));
        }
        entries.push(entry);
    }
    Ok(entries)
}

fn read_section(r: &mut (impl Read + Seek), e: &Entry) -> Result<Section> {
    let what = format!("section '{}'", tag_text(e.tag));
    let len = usize::try_from(e.stored_len).map_err(|_| DocError::Truncated(what.clone()))?;
    r.seek(SeekFrom::Start(e.offset))?;
    // `len` was checked against the file size when the table was read.
    let mut stored = Vec::new();
    stored
        .try_reserve_exact(len)
        .map_err(|_| io::Error::from(io::ErrorKind::OutOfMemory))?;
    stored.resize(len, 0);
    read_exact(r, &mut stored, &what)?;
    if crc32fast::hash(&stored) != e.crc {
        return Err(DocError::CrcMismatch(tag_text(e.tag)));
    }
    Ok(Section {
        tag: e.tag,
        codec: e.codec,
        raw_len: e.raw_len,
        stored,
    })
}

fn write_sections(w: &mut (impl Write + ?Sized), sections: &[&Section]) -> io::Result<()> {
    let count = u32::try_from(sections.len())
        .ok()
        .filter(|&n| n as usize <= MAX_SECTIONS)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "too many sections"))?;
    w.write_all(&MAGIC)?;
    w.write_all(&CONTAINER_VERSION.to_le_bytes())?;
    w.write_all(&count.to_le_bytes())?;
    let mut offset = HEADER_LEN + u64::from(count) * ENTRY_LEN;
    for s in sections {
        let len = s.stored.len() as u64;
        w.write_all(&s.tag)?;
        w.write_all(&offset.to_le_bytes())?;
        w.write_all(&len.to_le_bytes())?;
        w.write_all(&s.raw_len.to_le_bytes())?;
        w.write_all(&crc32fast::hash(&s.stored).to_le_bytes())?;
        w.write_all(&[s.codec])?;
        offset += len;
    }
    for s in sections {
        w.write_all(&s.stored)?;
    }
    Ok(())
}

/// A whole container in memory.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Container {
    /// Sections in file order.
    pub sections: Vec<Section>,
}

impl Container {
    /// Reads every section and verifies its checksum.
    ///
    /// # Errors
    /// Any container error of [`DocError`].
    pub fn from_reader(mut r: impl Read + Seek) -> Result<Self> {
        let table = read_table(&mut r)?;
        let sections = table
            .iter()
            .map(|e| read_section(&mut r, e))
            .collect::<Result<_>>()?;
        Ok(Self { sections })
    }

    /// Parses a container from memory.
    ///
    /// # Errors
    /// As [`Container::from_reader`].
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        Self::from_reader(io::Cursor::new(bytes))
    }

    /// Reads a container file.
    ///
    /// # Errors
    /// As [`Container::from_reader`].
    pub fn open(path: &Path) -> Result<Self> {
        Self::from_reader(io::BufReader::new(File::open(path)?))
    }

    /// The serialized container.
    ///
    /// # Errors
    /// More than [`MAX_SECTIONS`] sections.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        write_sections(&mut out, &self.sections.iter().collect::<Vec<_>>())?;
        Ok(out)
    }

    /// Writes the container atomically.
    ///
    /// # Errors
    /// I/O failures; an existing file is then left as it was.
    pub fn save(&self, path: &Path) -> Result<()> {
        let refs: Vec<&Section> = self.sections.iter().collect();
        atomic_write(path, |w| write_sections(w, &refs))?;
        Ok(())
    }

    /// The section with this tag.
    pub fn section(&self, tag: [u8; 4]) -> Option<&Section> {
        self.sections.iter().find(|s| s.tag == tag)
    }
}

/// A container opened for lazy reading: only the table is read up front.
#[derive(Debug)]
pub struct ContainerFile {
    file: File,
    table: Vec<Entry>,
}

impl ContainerFile {
    /// Opens a file and reads its section table.
    ///
    /// # Errors
    /// I/O and header errors.
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path)?;
        let table = read_table(&mut file)?;
        Ok(Self { file, table })
    }

    /// Tags present, in file order.
    pub fn tags(&self) -> impl Iterator<Item = [u8; 4]> + '_ {
        self.table.iter().map(|e| e.tag)
    }

    /// Reads and verifies one section; `None` if absent.
    ///
    /// # Errors
    /// I/O, truncation or checksum errors.
    pub fn section(&mut self, tag: [u8; 4]) -> Result<Option<Section>> {
        match self.table.iter().find(|e| e.tag == tag) {
            Some(e) => read_section(&mut self.file, e).map(Some),
            None => Ok(None),
        }
    }
}

fn temp_path(path: &Path) -> io::Result<PathBuf> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    let mut temp = std::ffi::OsString::from(".");
    temp.push(name);
    temp.push(format!(
        ".{}.{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    Ok(path.with_file_name(temp))
}

fn replace(from: &Path, to: &Path) -> io::Result<()> {
    let mut attempt = 1;
    loop {
        match fs::rename(from, to) {
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied && attempt < RENAME_ATTEMPTS => {
                attempt += 1;
                std::thread::sleep(RENAME_PAUSE);
            }
            other => return other,
        }
    }
}

/// Writes a file so that readers see either the old or the new content:
/// temporary file in the same folder, flush, sync, rename.
///
/// # Errors
/// Errors of `write` or the file system; the target is then untouched and the
/// temporary file removed.
pub fn atomic_write(
    path: &Path,
    write: impl FnOnce(&mut dyn Write) -> io::Result<()>,
) -> io::Result<()> {
    let temp = temp_path(path)?;
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let result = (|| {
        let mut w = BufWriter::new(file);
        write(&mut w)?;
        let file = w.into_inner().map_err(io::IntoInnerError::into_error)?;
        file.sync_all()?;
        drop(file);
        replace(&temp, path)
    })();
    if result.is_err()
        && let Err(e) = fs::remove_file(&temp)
    {
        log::warn!("could not remove {}: {e}", temp.display());
    }
    result
}

// ---- documents ------------------------------------------------------------

/// Contents of the `MANI` section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    /// Version of the program that wrote the file.
    pub app_version: String,
    /// Document kind.
    pub kind: DocKind,
    /// Schema version of `TREE` and this manifest.
    pub schema_version: u32,
    /// Display units.
    pub units: Units,
    /// Modelling tolerance.
    pub tolerance: Tolerance,
}

#[derive(Serialize)]
struct TreeOut<'a> {
    name: &'a str,
    root: NodeId,
    next_id: u64,
    order_dependent: &'a BTreeSet<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    sequences: &'a Sequences,
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    migration_log: &'a [String],
    nodes: Vec<&'a Node>,
}

#[derive(Deserialize)]
struct TreeIn {
    name: String,
    root: NodeId,
    next_id: u64,
    #[serde(default)]
    order_dependent: BTreeSet<String>,
    #[serde(default)]
    sequences: Sequences,
    #[serde(default)]
    migration_log: Vec<String>,
    nodes: Vec<Node>,
}

/// Result of loading a document.
#[derive(Debug, Clone)]
pub struct LoadedDocument {
    /// The document; all nodes dirty, history empty.
    pub document: Document,
    /// Manifest as stored (before migration only in `schema_version`).
    pub manifest: Manifest,
    /// Every other section; pass back to [`save_document`] to keep them.
    pub extra_sections: Vec<Section>,
}

fn document_sections(doc: &Document) -> Result<[Section; 2]> {
    let manifest = Manifest {
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        kind: doc.kind(),
        schema_version: crate::migrations::CURRENT_SCHEMA_VERSION,
        units: doc.units(),
        tolerance: doc.tolerance(),
    };
    let tree = TreeOut {
        name: doc.name(),
        root: doc.root,
        next_id: doc.next_id,
        order_dependent: &doc.ordered,
        sequences: &doc.sequences,
        migration_log: &doc.migration_log,
        nodes: doc.nodes.values().collect(),
    };
    Ok([
        Section::new(MANIFEST_TAG, Codec::Raw, &serde_json::to_vec(&manifest)?),
        Section::new(TREE_TAG, Codec::Lz4, &serde_json::to_vec(&tree)?),
    ])
}

/// Writes a document and extra sections atomically, without touching
/// recovery journals.
pub(crate) fn write_document(path: &Path, doc: &Document, extra: &[Section]) -> Result<()> {
    let own = document_sections(doc)?;
    let mut tags: HashSet<[u8; 4]> = own.iter().map(Section::tag).collect();
    for s in extra {
        if s.tag == MANIFEST_TAG || s.tag == TREE_TAG {
            return Err(DocError::ReservedSection(tag_text(s.tag)));
        }
        if !tags.insert(s.tag) {
            return Err(DocError::DuplicateSection(tag_text(s.tag)));
        }
    }
    let all: Vec<&Section> = own.iter().chain(extra).collect();
    atomic_write(path, |w| write_sections(w, &all))?;
    Ok(())
}

/// Saves a document atomically and then deletes its recovery journal.
///
/// # Errors
/// Reserved or duplicate extra tags and I/O failures; an existing file is
/// then left as it was.
pub fn save_document(path: &Path, doc: &Document, extra_sections: &[Section]) -> Result<()> {
    write_document(path, doc, extra_sections)?;
    // The save succeeded; a journal that cannot be removed only causes a
    // needless recovery offer, so it is not an error.
    if let Err(e) = crate::autosave::discard_recovery(path) {
        log::warn!("could not remove recovery journal: {e}");
    }
    Ok(())
}

/// Loads a document using the built-in migrations.
///
/// # Errors
/// Container, schema and consistency errors.
pub fn load_document(path: &Path) -> Result<LoadedDocument> {
    load_document_with(path, &Migrations::default())
}

/// Loads a document with a given migration chain.
///
/// # Errors
/// As [`load_document`].
pub fn load_document_with(path: &Path, migrations: &Migrations) -> Result<LoadedDocument> {
    let container = Container::open(path)?;
    let bytes = |tag: [u8; 4], limit: u64| -> Result<Vec<u8>> {
        container
            .section(tag)
            .ok_or_else(|| DocError::MissingSection(tag_text(tag)))?
            .data_with_limit(limit)
    };
    let mut manifest: Json = serde_json::from_slice(&bytes(MANIFEST_TAG, MAX_MANIFEST_BYTES)?)?;
    let version = manifest
        .get("schema_version")
        .and_then(Json::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .ok_or_else(|| DocError::InvalidDocument("manifest has no schema_version".into()))?;
    // A newer file may not even parse, so check the version first.
    if version > migrations.target() {
        return Err(DocError::NewerSchema {
            found: version,
            supported: migrations.target(),
        });
    }
    let tree_bytes = bytes(TREE_TAG, MAX_DECODED_BYTES)?;
    let tree: TreeIn = if version == migrations.target() {
        // Parsed straight into the typed form: a generic JSON tree would
        // take many times the memory.
        serde_json::from_slice(&tree_bytes)?
    } else {
        let mut data = serde_json::Map::new();
        data.insert("manifest".into(), manifest);
        data.insert("tree".into(), serde_json::from_slice(&tree_bytes)?);
        let mut data = migrations.apply(version, Json::Object(data))?;
        let mut take = |key: &str| {
            data.get_mut(key)
                .map(Json::take)
                .ok_or_else(|| DocError::InvalidDocument(format!("migration dropped '{key}'")))
        };
        manifest = take("manifest")?;
        serde_json::from_value(take("tree")?)?
    };
    if let Some(m) = manifest.as_object_mut() {
        m.insert("schema_version".into(), migrations.target().into());
    }
    let manifest: Manifest = serde_json::from_value(manifest)?;
    let document = assemble(&manifest, tree)?;
    let extra_sections = container
        .sections
        .into_iter()
        .filter(|s| s.tag != MANIFEST_TAG && s.tag != TREE_TAG)
        .collect();
    Ok(LoadedDocument {
        document,
        manifest,
        extra_sections,
    })
}

/// Checks every structural rule before building the document.
fn assemble(manifest: &Manifest, tree: TreeIn) -> Result<Document> {
    let bad = |m: String| DocError::InvalidDocument(m);
    manifest.tolerance.validate()?;
    if tree.next_id > MAX_NEXT_ID {
        return Err(bad(format!("next_id {} is out of range", tree.next_id)));
    }
    let mut nodes = BTreeMap::new();
    for node in tree.nodes {
        let id = node.id;
        if nodes.insert(id, node).is_some() {
            return Err(bad(format!("node {id} appears twice")));
        }
    }
    if nodes.get(&tree.root).is_none_or(|n| n.parent.is_some()) {
        return Err(bad("root is missing or has a parent".into()));
    }
    if nodes[&tree.root].is_suppressed() {
        return Err(bad("root is suppressed".into()));
    }
    let mut reached = HashSet::from([tree.root]);
    let mut stack = vec![tree.root];
    while let Some(id) = stack.pop() {
        for child in &nodes[&id].children {
            let ok = nodes.get(child).is_some_and(|c| c.parent == Some(id));
            if !ok || !reached.insert(*child) {
                return Err(bad(format!("node {child} is not a proper child of {id}")));
            }
            stack.push(*child);
        }
    }
    if reached.len() != nodes.len() {
        return Err(bad("some nodes are not part of the tree".into()));
    }
    for node in nodes.values() {
        if node.id.0 >= tree.next_id {
            return Err(bad(format!("next_id does not exceed node {}", node.id)));
        }
        let mut names = HashSet::new();
        for (name, param) in node.params.iter() {
            if !names.insert(name) {
                return Err(bad(format!("node {} repeats parameter '{name}'", node.id)));
            }
            param.validate()?;
            check_instance_path(&node.kind, name, &param.value, Some(node.id))?;
            // A damaged in-work reference is shown on the container by its
            // evaluator instead of refusing the whole file.
            if name == IN_WORK && tree.sequences.contains_key(&node.kind) {
                continue;
            }
            // A sub-shape reference may name a node that was deleted since.
            let gone = |r: &&NodeId| {
                !nodes.contains_key(r) && !(param.value.names_sub_shapes() && r.0 < tree.next_id)
            };
            if let Some(r) = param.value.refs().iter().find(gone) {
                return Err(bad(format!("node {} references missing {r}", node.id)));
            }
        }
    }
    let count = nodes.len();
    let mut doc = Document::from_parts(
        manifest.kind,
        tree.name,
        manifest.units,
        manifest.tolerance,
        nodes,
        tree.root,
        tree.next_id,
        tree.order_dependent,
        tree.sequences,
    );
    doc.migration_log = tree.migration_log;
    if doc.topological_order().len() != count {
        return Err(bad("dependencies contain a cycle".into()));
    }
    // Formula states are not stored; values are kept as they were saved.
    doc.check_formulas();
    Ok(doc)
}
