//! Error type of the document crate.

use mf_diag::msg;
use mf_diag::msg::{Arg, Msg};

use crate::node::NodeId;

/// Shorthand for results returned by this crate.
pub type Result<T, E = DocError> = std::result::Result<T, E>;

/// Everything that can go wrong in the document model and its files.
#[derive(Debug, thiserror::Error)]
pub enum DocError {
    /// The id does not name a node of this document.
    #[error("{}", self.msg())]
    UnknownNode(NodeId),
    /// The node has no parameter of this name.
    #[error("{}", self.msg())]
    UnknownParam {
        /// Node that was addressed.
        node: NodeId,
        /// Parameter name that was not found.
        name: String,
    },
    /// The root node cannot be removed, moved or suppressed.
    #[error("{}", self.msg())]
    RootImmutable,
    /// The change would make a node depend on itself.
    #[error("{}", self.msg())]
    Cycle {
        /// Node gaining the dependency.
        from: NodeId,
        /// Node it would depend on.
        to: NodeId,
    },
    /// The node cannot be removed while other nodes reference it.
    #[error("{}", self.msg())]
    HasDependents {
        /// Node that was to be removed.
        node: NodeId,
        /// Nodes outside the removed set that reference it.
        dependents: Vec<NodeId>,
    },
    /// Something formulas use cannot be removed.
    #[error("{}", self.msg())]
    Referenced {
        /// Node or parameter that was to be removed.
        what: String,
        /// Paths of the parameters whose formulas use it.
        users: Vec<String>,
    },
    /// A node cannot be moved below itself.
    #[error("{}", self.msg())]
    InvalidMove(NodeId),
    /// A value is not finite or its limits are inconsistent.
    #[error("{}", self.msg())]
    InvalidValue(Msg),
    /// A numeric value lies outside the limits of its parameter.
    #[error("{}", self.msg())]
    OutOfRange {
        /// Rejected value.
        value: f64,
        /// Lower limit, if any.
        min: Option<f64>,
        /// Upper limit, if any.
        max: Option<f64>,
    },
    /// Raised by callers to abandon a transaction.
    #[error("{}", self.msg())]
    Aborted(Msg),
    /// The section table is implausible.
    #[error("{}", self.msg())]
    BadSectionTable(Msg),
    /// A referenced file path is absolute or leaves the document's folder.
    #[error("{}", self.msg())]
    UnsafePath {
        /// Instance node carrying the path, if it exists yet.
        node: Option<NodeId>,
        /// The rejected path.
        path: String,
        /// String key of why it was rejected.
        reason: &'static str,
    },
    /// An embedded sub-assembly contains itself.
    #[error("{}", self.msg())]
    InstanceCycle {
        /// Instance whose source closes the loop.
        instance: NodeId,
        /// Definition that would contain itself.
        definition: NodeId,
    },
    /// Expanding the product structure exceeded the step budget.
    #[error("{}", self.msg())]
    TooManyInstances {
        /// Budget that was exhausted.
        limit: usize,
    },
    /// Operating system I/O failure.
    #[error("{}", self.msg())]
    Io(#[from] std::io::Error),
    /// JSON encoding or decoding failure.
    #[error("{}", self.msg())]
    Json(#[from] serde_json::Error),
    /// The file does not start with the `MFLD` magic.
    #[error("{}", self.msg())]
    BadMagic,
    /// The container was written by a newer program.
    #[error("{}", self.msg())]
    NewerContainer {
        /// Version found in the file.
        found: u32,
        /// Highest version this build reads.
        supported: u32,
    },
    /// The container version number is not one that ever existed.
    #[error("{}", self.msg())]
    UnsupportedContainer(u32),
    /// The file ends before the data its header announces.
    #[error("{}", self.msg())]
    Truncated(Msg),
    /// Stored bytes of a section do not match their checksum.
    #[error("{}", self.msg())]
    CrcMismatch(String),
    /// A section that must be decoded uses a codec this build does not know.
    #[error("{}", self.msg())]
    UnknownCodec {
        /// Section tag.
        tag: String,
        /// Codec byte found in the file.
        codec: u8,
    },
    /// A compressed section cannot be decoded.
    #[error("{}", self.msg())]
    Decompress(String),
    /// Two sections share a tag.
    #[error("{}", self.msg())]
    DuplicateSection(String),
    /// A caller passed a section the document writer produces itself.
    #[error("{}", self.msg())]
    ReservedSection(String),
    /// A required section is absent.
    #[error("{}", self.msg())]
    MissingSection(String),
    /// The document schema was written by a newer program.
    #[error("{}", self.msg())]
    NewerSchema {
        /// Version found in the manifest.
        found: u32,
        /// Highest version this build reads.
        supported: u32,
    },
    /// No migration step leads on from this schema version.
    #[error("{}", self.msg())]
    NoMigration(u32),
    /// The stored document breaks a structural rule.
    #[error("{}", self.msg())]
    InvalidDocument(Msg),
}

impl DocError {
    /// The message, with its stable code: that of the reason, for an invalid
    /// value or document.
    pub fn msg(&self) -> Msg {
        let limit = |v: &Option<f64>| match v {
            Some(v) => Arg::Number(*v),
            None => Arg::from(Msg::new("doc.no_limit")),
        };
        match self {
            Self::UnknownNode(node) => msg!("doc.unknown_node", node = node.to_string()),
            Self::UnknownParam { node, name } => {
                msg!("doc.unknown_param", node = node.to_string(), name = name)
            }
            Self::RootImmutable => msg!("doc.root_immutable"),
            Self::Cycle { from, to } => {
                msg!("doc.cycle", from = from.to_string(), to = to.to_string())
            }
            Self::HasDependents { node, dependents } => msg!(
                "doc.has_dependents",
                node = node.to_string(),
                count = dependents.len()
            ),
            Self::Referenced { what, users } => {
                msg!("doc.referenced", what = what, users = users.join(", "))
            }
            Self::InvalidMove(node) => msg!("doc.invalid_move", node = node.to_string()),
            Self::InvalidValue(reason) => msg!("doc.invalid_value", cause = reason.clone()),
            Self::OutOfRange { value, min, max } => msg!(
                "doc.out_of_range",
                value = *value,
                min = limit(min),
                max = limit(max)
            ),
            Self::Aborted(reason) => msg!("doc.aborted", cause = reason.clone()),
            Self::BadSectionTable(reason) => {
                msg!("doc.bad_section_table", cause = reason.clone())
            }
            Self::UnsafePath { node, path, reason } => {
                let reason = Msg::new(*reason);
                match node {
                    Some(node) => msg!(
                        "doc.unsafe_path_node",
                        path = path,
                        node = node.to_string(),
                        reason = reason
                    ),
                    None => msg!("doc.unsafe_path", path = path, reason = reason),
                }
            }
            Self::InstanceCycle {
                instance,
                definition,
            } => msg!(
                "doc.instance_cycle",
                instance = instance.to_string(),
                definition = definition.to_string()
            ),
            Self::TooManyInstances { limit } => msg!("doc.too_many_instances", limit = *limit),
            Self::Io(e) => msg!("doc.io", reason = e.to_string()),
            Self::Json(e) => msg!("doc.json", reason = e.to_string()),
            Self::BadMagic => msg!("doc.bad_magic"),
            Self::NewerContainer { found, supported } => msg!(
                "doc.newer_container",
                found = *found,
                supported = *supported
            ),
            Self::UnsupportedContainer(found) => {
                msg!("doc.unsupported_container", found = *found)
            }
            Self::Truncated(what) => msg!("doc.truncated", cause = what.clone()),
            Self::CrcMismatch(tag) => msg!("doc.crc", tag = tag),
            Self::UnknownCodec { tag, codec } => {
                msg!("doc.unknown_codec", tag = tag, codec = *codec)
            }
            Self::Decompress(tag) => msg!("doc.decompress", tag = tag),
            Self::DuplicateSection(tag) => msg!("doc.duplicate_section", tag = tag),
            Self::ReservedSection(tag) => msg!("doc.reserved_section", tag = tag),
            Self::MissingSection(tag) => msg!("doc.missing_section", tag = tag),
            Self::NewerSchema { found, supported } => {
                msg!("doc.newer_schema", found = *found, supported = *supported)
            }
            Self::NoMigration(found) => msg!("doc.no_migration", found = *found),
            Self::InvalidDocument(reason) => {
                msg!("doc.invalid_document", cause = reason.clone())
            }
        }
    }
}
