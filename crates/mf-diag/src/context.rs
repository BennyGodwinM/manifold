//! Errors that say which operation failed, on which node and document, and why.

use std::error::Error;
use std::fmt;

use crate::i18n::{self, StringTable};

/// The messages of an error and all its sources, outermost first.
///
/// Stops after [`MAX_CHAIN`] links so that a cyclic chain cannot hang the program.
pub fn chain(error: &dyn Error) -> Vec<String> {
    std::iter::successors(Some(error), |&e| e.source())
        .take(MAX_CHAIN)
        .map(ToString::to_string)
        .collect()
}

/// Longest cause chain that [`chain`] follows.
pub const MAX_CHAIN: usize = 64;

/// What was being done when something failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorContext {
    /// Name of the operation as the user knows it, such as "Pad".
    pub operation: String,
    /// Stable identifier of the node involved.
    pub node_id: Option<u64>,
    /// Tree name of the node involved, such as "Pad.1".
    pub node_name: Option<String>,
    /// Name or identifier of the document.
    pub document: Option<String>,
    /// Causes, outermost first; the last one is the root cause.
    pub causes: Vec<String>,
}

impl ErrorContext {
    /// A context for `operation`.
    pub fn new(operation: impl Into<String>) -> Self {
        Self {
            operation: operation.into(),
            node_id: None,
            node_name: None,
            document: None,
            causes: Vec::new(),
        }
    }

    /// Names the node involved.
    #[must_use]
    pub fn node(mut self, id: u64, name: impl Into<String>) -> Self {
        self.node_id = Some(id);
        self.node_name = Some(name.into());
        self
    }

    /// Names the document involved.
    #[must_use]
    pub fn document(mut self, name: impl Into<String>) -> Self {
        self.document = Some(name.into());
        self
    }

    /// Adds a cause below the ones already there.
    #[must_use]
    pub fn cause(mut self, cause: impl Into<String>) -> Self {
        self.causes.push(cause.into());
        self
    }

    /// Adds an error and all its sources.
    #[must_use]
    pub fn error(mut self, error: &dyn Error) -> Self {
        self.causes.extend(chain(error));
        self
    }

    /// One translated sentence for the user: operation, node, document, root cause.
    pub fn user_message_in(&self, table: &StringTable) -> String {
        let cause = match self.causes.last() {
            Some(cause) => cause.clone(),
            None => table.tr("diag.error.unknown_cause"),
        };
        let node = match (&self.node_name, self.node_id) {
            (Some(name), _) => Some(name.clone()),
            (None, Some(id)) => Some(format!("#{id}")),
            (None, None) => None,
        };
        let key = match (&node, &self.document) {
            (Some(_), Some(_)) => "diag.error.node_document",
            (Some(_), None) => "diag.error.node",
            (None, Some(_)) => "diag.error.document",
            (None, None) => "diag.error.plain",
        };
        table.tr_args(
            key,
            &[
                ("operation", &self.operation),
                ("node", node.as_deref().unwrap_or_default()),
                ("document", self.document.as_deref().unwrap_or_default()),
                ("cause", &cause),
            ],
        )
    }

    /// [`Self::user_message_in`] with the process-wide string table.
    pub fn user_message(&self) -> String {
        self.user_message_in(i18n::table())
    }

    /// Everything, in English, for the log.
    pub fn log_message(&self) -> String {
        let mut out = format!("operation={:?}", self.operation);
        if let Some(id) = self.node_id {
            out.push_str(&format!(" node_id={id}"));
        }
        if let Some(name) = &self.node_name {
            out.push_str(&format!(" node={name:?}"));
        }
        if let Some(document) = &self.document {
            out.push_str(&format!(" document={document:?}"));
        }
        if !self.causes.is_empty() {
            out.push_str(&format!(" causes: {}", self.causes.join(" <- caused by: ")));
        }
        out
    }

    /// Writes [`Self::log_message`] as an error record.
    pub fn log(&self) {
        log::error!("{}", self.log_message());
    }
}

impl fmt::Display for ErrorContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.log_message())
    }
}

impl Error for ErrorContext {}

/// Attaches an [`ErrorContext`] to a failed result.
pub trait ResultContext<T> {
    /// `context` is only built on failure.
    fn with_error_context(self, context: impl FnOnce() -> ErrorContext) -> Result<T, ErrorContext>;
}

impl<T, E: Error> ResultContext<T> for Result<T, E> {
    fn with_error_context(self, context: impl FnOnce() -> ErrorContext) -> Result<T, ErrorContext> {
        self.map_err(|e| context().error(&e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, thiserror::Error)]
    #[error("profile rejected")]
    struct Rejected(#[source] std::io::Error);

    fn failed() -> Result<(), Rejected> {
        Err(Rejected(std::io::Error::other("the profile is open")))
    }

    fn sample() -> ErrorContext {
        failed()
            .with_error_context(|| {
                ErrorContext::new("Pad")
                    .node(42, "Pad.1")
                    .document("Bracket")
            })
            .unwrap_err()
    }

    #[test]
    fn user_message_names_operation_node_and_root_cause() {
        assert_eq!(
            sample().user_message_in(&StringTable::new()),
            "Pad failed on Pad.1 in Bracket: the profile is open"
        );
    }

    #[test]
    fn log_message_has_identifiers_and_the_whole_chain() {
        let text = sample().to_string();
        for part in [
            "\"Pad\"",
            "node_id=42",
            "\"Pad.1\"",
            "\"Bracket\"",
            "profile rejected <- caused by: the profile is open",
        ] {
            assert!(text.contains(part), "{part} not in {text}");
        }
    }

    #[test]
    fn works_without_node_or_cause() {
        let table = StringTable::new();
        assert_eq!(
            ErrorContext::new("Save").user_message_in(&table),
            "Save failed: no cause was reported"
        );
        assert_eq!(
            ErrorContext::new("Save")
                .document("A")
                .cause("disk full")
                .user_message_in(&table),
            "Save failed in A: disk full"
        );
    }

    #[test]
    fn user_message_is_translatable() {
        let table = StringTable::new();
        table
            .add(
                "de",
                [(
                    "diag.error.node".to_owned(),
                    "{node}: {operation} fehlgeschlagen ({cause})".to_owned(),
                )],
            )
            .unwrap();
        table.set_language("de").unwrap();
        let context = ErrorContext::new("Block").node(1, "Block.1").cause("x");
        assert_eq!(
            context.user_message_in(&table),
            "Block.1: Block fehlgeschlagen (x)"
        );
    }
}
