//! What a chosen file is for.

use super::DialogKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Open,
    SaveAs,
    /// An existing part to place in the product.
    Component,
}

/// A dialog a command has asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileRequest {
    pub purpose: Purpose,
}

impl FileRequest {
    pub fn new(purpose: Purpose) -> Self {
        Self { purpose }
    }

    pub fn kind(self) -> DialogKind {
        match self.purpose {
            Purpose::Open | Purpose::Component => DialogKind::Open,
            Purpose::SaveAs => DialogKind::Save,
        }
    }
}
