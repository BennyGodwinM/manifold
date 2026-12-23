//! Error type of the crate.

/// Why a feature, cache or template operation failed.
#[derive(Debug, thiserror::Error)]
pub enum FeatError {
    /// A kind was registered twice.
    #[error("feature kind '{0}' is already registered")]
    DuplicateKind(String),
    /// No schema is registered for the kind.
    #[error("unknown feature kind '{0}'")]
    UnknownKind(String),
    /// A parameter value does not fit its schema.
    #[error("parameter '{name}': {reason}")]
    BadParam {
        /// Parameter name.
        name: String,
        /// What is wrong.
        reason: String,
    },
    /// The display cache cannot be read.
    #[error("display cache: {0}")]
    Display(String),
    /// The display cache was written by a newer program.
    #[error("display cache version {0} is not supported")]
    DisplayVersion(u32),
    /// A body cannot be hashed or meshed.
    #[error("shape: {0}")]
    Shape(String),
    /// The document model rejected an edit.
    #[error(transparent)]
    Doc(#[from] mf_doc::DocError),
}
