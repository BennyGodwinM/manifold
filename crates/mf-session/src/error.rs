//! Error type of the crate.

use mf_diag::{msg, msg::Msg};

use crate::document::DocId;

/// Why a session operation failed. The document is unchanged after an error.
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    /// No command has this id.
    #[error("{}", self.msg())]
    UnknownCommand(String),
    /// A command argument is missing, unknown or of the wrong type.
    #[error("{}", self.msg())]
    BadArgument {
        /// Command id.
        command: String,
        /// Argument name.
        name: String,
        /// What is wrong.
        reason: Msg,
    },
    /// No document is open.
    #[error("{}", self.msg())]
    NoDocument,
    /// The id names no open document.
    #[error("{}", self.msg())]
    UnknownDocument(DocId),
    /// Closing would lose changes.
    #[error("{}", self.msg())]
    Unsaved(String),
    /// The operation is not possible.
    #[error("{}", self.msg())]
    Failed(Msg),
    /// The document model rejected it.
    #[error(transparent)]
    Doc(#[from] mf_doc::DocError),
    /// A feature, cache or template problem.
    #[error(transparent)]
    Feature(#[from] mf_feat::FeatError),
    /// File system failure.
    #[error("{}", self.msg())]
    Io(#[from] std::io::Error),
}

impl SessionError {
    /// The key and arguments of the message.
    pub fn msg(&self) -> Msg {
        match self {
            Self::UnknownCommand(command) => msg!("session.unknown_command", command = command),
            Self::BadArgument {
                command,
                name,
                reason,
            } => msg!(
                "session.bad_argument",
                command = command,
                name = name,
                cause = reason.clone()
            ),
            Self::NoDocument => msg!("session.no_document"),
            Self::UnknownDocument(id) => msg!("session.unknown_document", id = id.to_string()),
            Self::Unsaved(name) => msg!("session.unsaved", name = name),
            Self::Failed(message) => message.clone(),
            Self::Doc(e) => e.msg(),
            Self::Feature(e) => e.msg(),
            Self::Io(e) => msg!("session.io", reason = e.to_string()),
        }
    }
}

pub(crate) fn failed(message: Msg) -> SessionError {
    SessionError::Failed(message)
}
