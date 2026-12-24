//! Documents to and from containers.

use super::*;
use mf_diag::msg;
use mf_diag::msg::Msg;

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
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    messages: BTreeMap<NodeId, &'a Msg>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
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
    /// The message each node's error text was made from. Read one by one, so
    /// that a record from another build does not spoil the file.
    #[serde(default)]
    messages: BTreeMap<NodeId, Json>,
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
        messages: doc.error_messages(),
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
        .ok_or_else(|| DocError::InvalidDocument(msg!("doc.file.no_schema")))?;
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
        serde_json::from_slice(&tree_bytes).map_err(unknown_field)?
    } else {
        let mut data = serde_json::Map::new();
        data.insert("manifest".into(), manifest);
        data.insert("tree".into(), serde_json::from_slice(&tree_bytes)?);
        let mut data = migrations.apply(version, Json::Object(data))?;
        let mut take = |key: &str| {
            data.get_mut(key).map(Json::take).ok_or_else(|| {
                DocError::InvalidDocument(msg!("doc.file.migration_dropped", key = key))
            })
        };
        manifest = take("manifest")?;
        serde_json::from_value(take("tree")?).map_err(unknown_field)?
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

/// A field this build does not know would be lost on the next save, so a file
/// holding one is refused, naming it.
fn unknown_field(error: serde_json::Error) -> DocError {
    let text = error.to_string();
    let field = text
        .strip_prefix("unknown field `")
        .and_then(|rest| rest.split_once('`'));
    match field {
        Some((field, _)) => {
            DocError::InvalidDocument(msg!("doc.file.unknown_field", field = field))
        }
        None => error.into(),
    }
}

/// Checks every structural rule before building the document.
fn assemble(manifest: &Manifest, tree: TreeIn) -> Result<Document> {
    let bad = DocError::InvalidDocument;
    manifest.tolerance.validate()?;
    if tree.next_id > MAX_NEXT_ID {
        return Err(bad(msg!("doc.file.next_id", value = tree.next_id)));
    }
    let mut nodes = BTreeMap::new();
    for node in tree.nodes {
        let id = node.id;
        if nodes.insert(id, node).is_some() {
            return Err(bad(msg!("doc.file.twice", node = id.to_string())));
        }
    }
    if nodes.get(&tree.root).is_none_or(|n| n.parent.is_some()) {
        return Err(bad(msg!("doc.file.root")));
    }
    if nodes[&tree.root].is_suppressed() {
        return Err(bad(msg!("doc.file.root_suppressed")));
    }
    let mut reached = HashSet::from([tree.root]);
    let mut stack = vec![tree.root];
    while let Some(id) = stack.pop() {
        for child in &nodes[&id].children {
            let ok = nodes.get(child).is_some_and(|c| c.parent == Some(id));
            if !ok || !reached.insert(*child) {
                return Err(bad(msg!(
                    "doc.file.child",
                    child = child.to_string(),
                    parent = id.to_string()
                )));
            }
            stack.push(*child);
        }
    }
    if reached.len() != nodes.len() {
        return Err(bad(msg!("doc.file.orphans")));
    }
    for node in nodes.values() {
        if node.id.0 >= tree.next_id {
            return Err(bad(msg!(
                "doc.file.id_past_next",
                node = node.id.to_string()
            )));
        }
        let mut names = HashSet::new();
        for (name, param) in node.params.iter() {
            if !names.insert(name) {
                return Err(bad(msg!(
                    "doc.file.repeated_param",
                    node = node.id.to_string(),
                    name = name
                )));
            }
            param.validate()?;
            check_instance_path(&node.kind, name, &param.value, Some(node.id))?;
            // A damaged in-work reference is shown on the container by its
            // evaluator instead of refusing the whole file.
            if name == IN_WORK && tree.sequences.contains_key(&node.kind) {
                continue;
            }
            // A reference may name a node that was deleted since (ids are never
            // handed out twice), but never one that cannot have existed.
            let gone = |r: &&NodeId| !nodes.contains_key(r) && r.0 >= tree.next_id;
            if let Some(r) = param.value.refs().iter().find(gone) {
                return Err(bad(msg!(
                    "doc.file.missing_ref",
                    node = node.id.to_string(),
                    target = r.to_string()
                )));
            }
        }
    }
    let count = nodes.len();
    // The states are reset below, so the error texts are taken first.
    let errors: Vec<(NodeId, String, Msg)> = tree
        .messages
        .into_iter()
        .filter_map(|(id, record)| {
            let message = serde_json::from_value(record).ok()?;
            match &nodes.get(&id)?.state {
                NodeState::Error(text) => Some((id, text.clone(), message)),
                _ => None,
            }
        })
        .collect();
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
        return Err(bad(msg!("doc.file.cycle")));
    }
    doc.restore_errors(errors);
    // Formula states are not stored; values are kept as they were saved.
    doc.check_formulas();
    Ok(doc)
}
