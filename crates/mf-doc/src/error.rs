//! Error type of the document crate.

use crate::node::NodeId;

/// Shorthand for results returned by this crate.
pub type Result<T, E = DocError> = std::result::Result<T, E>;

/// Everything that can go wrong in the document model and its files.
#[derive(Debug, thiserror::Error)]
pub enum DocError {
    /// The id does not name a node of this document.
    #[error("node {0} does not exist")]
    UnknownNode(NodeId),
    /// The node has no parameter of this name.
    #[error("node {node} has no parameter '{name}'")]
    UnknownParam {
        /// Node that was addressed.
        node: NodeId,
        /// Parameter name that was not found.
        name: String,
    },
    /// The root node cannot be removed, moved or suppressed.
    #[error("the root node cannot be removed, moved or suppressed")]
    RootImmutable,
    /// The change would make a node depend on itself.
    #[error("dependency cycle: node {from} would depend on node {to}, which depends on it")]
    Cycle {
        /// Node gaining the dependency.
        from: NodeId,
        /// Node it would depend on.
        to: NodeId,
    },
    /// The node cannot be removed while other nodes reference it.
    #[error("node {node} is referenced by {} other node(s)", dependents.len())]
    HasDependents {
        /// Node that was to be removed.
        node: NodeId,
        /// Nodes outside the removed set that reference it.
        dependents: Vec<NodeId>,
    },
    /// Something formulas use cannot be removed.
    #[error("'{what}' is used by the formula of {}", users.join(", "))]
    Referenced {
        /// Node or parameter that was to be removed.
        what: String,
        /// Paths of the parameters whose formulas use it.
        users: Vec<String>,
    },
    /// A node cannot be moved below itself.
    #[error("node {0} cannot be moved into its own subtree")]
    InvalidMove(NodeId),
    /// A value is not finite or its limits are inconsistent.
    #[error("invalid value: {0}")]
    InvalidValue(String),
    /// A numeric value lies outside the limits of its parameter.
    #[error("value {value} is outside the allowed range [{min:?}, {max:?}]")]
    OutOfRange {
        /// Rejected value.
        value: f64,
        /// Lower limit, if any.
        min: Option<f64>,
        /// Upper limit, if any.
        max: Option<f64>,
    },
    /// Raised by callers to abandon a transaction.
    #[error("transaction aborted: {0}")]
    Aborted(String),
    /// The section table is implausible.
    #[error("bad section table: {0}")]
    BadSectionTable(String),
    /// A referenced file path is absolute or leaves the document's folder.
    #[error("unsafe source path '{path}'{}: {reason}", node.map(|n| format!(" on node {n}")).unwrap_or_default())]
    UnsafePath {
        /// Instance node carrying the path, if it exists yet.
        node: Option<NodeId>,
        /// The rejected path.
        path: String,
        /// Why it was rejected.
        reason: &'static str,
    },
    /// An embedded sub-assembly contains itself.
    #[error("instance {instance} puts definition {definition} inside itself")]
    InstanceCycle {
        /// Instance whose source closes the loop.
        instance: NodeId,
        /// Definition that would contain itself.
        definition: NodeId,
    },
    /// Expanding the product structure exceeded the step budget.
    #[error("product structure needs more than {limit} expansion steps")]
    TooManyInstances {
        /// Budget that was exhausted.
        limit: usize,
    },
    /// Operating system I/O failure.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// JSON encoding or decoding failure.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    /// The file does not start with the `MFLD` magic.
    #[error("not a Manifold file (bad magic)")]
    BadMagic,
    /// The container was written by a newer program.
    #[error("container version {found} is newer than the supported version {supported}")]
    NewerContainer {
        /// Version found in the file.
        found: u32,
        /// Highest version this build reads.
        supported: u32,
    },
    /// The container version number is not one that ever existed.
    #[error("unsupported container version {0}")]
    UnsupportedContainer(u32),
    /// The file ends before the data its header announces.
    #[error("file is truncated: {0}")]
    Truncated(String),
    /// Stored bytes of a section do not match their checksum.
    #[error("checksum mismatch in section '{0}'")]
    CrcMismatch(String),
    /// A section that must be decoded uses a codec this build does not know.
    #[error("section '{tag}' uses unknown codec {codec}")]
    UnknownCodec {
        /// Section tag.
        tag: String,
        /// Codec byte found in the file.
        codec: u8,
    },
    /// A compressed section cannot be decoded.
    #[error("section '{0}' cannot be decompressed")]
    Decompress(String),
    /// Two sections share a tag.
    #[error("duplicate section '{0}'")]
    DuplicateSection(String),
    /// A caller passed a section the document writer produces itself.
    #[error("section '{0}' is written by the document and cannot be supplied")]
    ReservedSection(String),
    /// A required section is absent.
    #[error("missing section '{0}'")]
    MissingSection(String),
    /// The document schema was written by a newer program.
    #[error("schema version {found} is newer than the supported version {supported}")]
    NewerSchema {
        /// Version found in the manifest.
        found: u32,
        /// Highest version this build reads.
        supported: u32,
    },
    /// No migration step leads on from this schema version.
    #[error("no migration from schema version {0}")]
    NoMigration(u32),
    /// The stored document breaks a structural rule.
    #[error("invalid document: {0}")]
    InvalidDocument(String),
}
