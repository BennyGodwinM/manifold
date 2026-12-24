//! Diagnostics for Manifold (see docs/ARCHITECTURE.md, "Enterprise bar").
//!
//! * [`logging`]: a rotating log file behind the `log` facade.
//! * [`crash`]: crash reports written by a panic hook or from an error.
//! * [`i18n`]: the string table every piece of user-visible text goes through.
//! * [`context`]: errors that say which operation failed, on what, and why.
//!
//! This crate depends on no other `mf-*` crate.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod context;
pub mod crash;
mod english;
pub mod i18n;
pub mod logging;
pub mod msg;
mod time;

#[cfg(test)]
mod testutil;

use std::path::PathBuf;

/// Errors reported by this crate.
#[derive(Debug, thiserror::Error)]
pub enum DiagError {
    /// A file or folder operation failed.
    #[error("cannot {action} {}: {source}", .path.display())]
    Io {
        /// What was being attempted, such as "write".
        action: &'static str,
        /// The file or folder involved.
        path: PathBuf,
        /// The operating system error.
        source: std::io::Error,
    },
    /// A file did not contain the expected JSON.
    #[error("invalid JSON in {}: {source}", .path.display())]
    Json {
        /// The file involved.
        path: PathBuf,
        /// The parser error.
        source: serde_json::Error,
    },
    /// A file is larger than the caller's limit and was not read.
    #[error("{} is larger than the limit of {limit} bytes", .path.display())]
    TooLarge {
        /// The file involved.
        path: PathBuf,
        /// The limit that was exceeded.
        limit: u64,
    },
    /// A configuration value or argument is out of range.
    #[error("invalid setting: {0}")]
    Invalid(String),
    /// Another `log` logger was installed first.
    #[error("a logger is already installed in this process")]
    AlreadyInitialised,
}

/// Result type of this crate.
pub type Result<T> = std::result::Result<T, DiagError>;

/// Reads a file of at most `max_bytes` bytes.
fn read_limited(path: &std::path::Path, max_bytes: u64) -> Result<Vec<u8>> {
    use std::io::Read;
    let io = |source| DiagError::Io {
        action: "read",
        path: path.to_path_buf(),
        source,
    };
    let file = std::fs::File::open(path).map_err(io)?;
    let mut bytes = Vec::new();
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(io)?;
    if bytes.len() as u64 > max_bytes {
        return Err(DiagError::TooLarge {
            path: path.to_path_buf(),
            limit: max_bytes,
        });
    }
    Ok(bytes)
}
