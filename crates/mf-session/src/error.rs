//! Error type of the crate.

use crate::document::DocId;

/// Why a session operation failed. The document is unchanged after an error.
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    /// No command has this id.
    #[error("unknown command '{0}'")]
    UnknownCommand(String),
    /// A command argument is missing, unknown or of the wrong type.
    #[error("{command}: argument '{name}': {reason}")]
    BadArgument {
        /// Command id.
        command: String,
        /// Argument name.
        name: String,
        /// What is wrong.
        reason: String,
    },
    /// No document is open.
    #[error("no document is open")]
    NoDocument,
    /// The id names no open document.
    #[error("document {0} is not open")]
    UnknownDocument(DocId),
    /// Closing would lose changes.
    #[error("'{0}' has unsaved changes; save it or close with discard")]
    Unsaved(String),
    /// The operation is not possible.
    #[error("{0}")]
    Failed(String),
    /// The document model rejected it.
    #[error(transparent)]
    Doc(#[from] mf_doc::DocError),
    /// A feature, cache or template problem.
    #[error(transparent)]
    Feature(#[from] mf_feat::FeatError),
    /// File system failure.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub(crate) fn failed(message: impl Into<String>) -> SessionError {
    SessionError::Failed(message.into())
}
