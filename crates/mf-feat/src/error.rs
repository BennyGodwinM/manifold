//! Error type of the crate.

use mf_diag::{msg, msg::Msg};

/// Why a feature, cache or template operation failed.
#[derive(Debug, thiserror::Error)]
pub enum FeatError {
    /// A kind was registered twice.
    #[error("{}", self.msg())]
    DuplicateKind(String),
    /// No schema is registered for the kind.
    #[error("{}", self.msg())]
    UnknownKind(String),
    /// A parameter value does not fit its schema.
    #[error("{}", self.msg())]
    BadParam {
        /// Parameter name.
        name: String,
        /// What is wrong.
        reason: Msg,
    },
    /// The display cache cannot be read.
    #[error("{}", self.msg())]
    Display(Msg),
    /// The display cache was written by a newer program.
    #[error("{}", self.msg())]
    DisplayVersion(u32),
    /// A body cannot be hashed or meshed.
    #[error("{}", self.msg())]
    Shape(String),
    /// The document model rejected an edit.
    #[error(transparent)]
    Doc(#[from] mf_doc::DocError),
}

impl FeatError {
    /// The key and arguments of the message.
    pub fn msg(&self) -> Msg {
        match self {
            Self::DuplicateKind(kind) => msg!("feat.duplicate_kind", kind = kind),
            Self::UnknownKind(kind) => msg!("feat.unknown_kind", kind = kind),
            Self::BadParam { name, reason } => {
                msg!("feat.bad_param", name = name, cause = reason.clone())
            }
            Self::Display(reason) => msg!("feat.display", cause = reason.clone()),
            Self::DisplayVersion(version) => msg!("feat.display.version", version = *version),
            Self::Shape(reason) => msg!("feat.shape", reason = reason),
            Self::Doc(e) => e.msg(),
        }
    }
}
