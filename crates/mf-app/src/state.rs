//! The application context that commands act on.

use std::collections::HashMap;
use std::path::PathBuf;

use mf_cmd::{Args, UserConfig};

use crate::defaults::{FIRST_SECTIONS, THEMES};
use crate::layout::panels::CommandPanel;
use crate::tree_model::{DemoTree, TreeModel};

/// A command waiting to be executed after the frame is drawn.
pub type Invocation = (String, Args);

pub const IDLE_PROMPT: &str = "Select an object or a command";

pub struct AppState {
    pub config: UserConfig,
    pub tree: Box<dyn TreeModel>,
    pub documents: Vec<String>,
    pub active_document: usize,
    pub workbench: String,
    /// Active action-bar section per workbench.
    pub sections: HashMap<String, String>,
    pub prompt: String,
    pub panel: Option<CommandPanel>,
    pub prefs_open: bool,
    pub help_open: bool,
    pub quit: bool,
    pub recording: bool,
    pub clipboard: bool,
    /// File named on the command line; used once documents can be loaded.
    pub open_file: Option<PathBuf>,
    /// `--theme`: applies to this run only, until the theme is switched.
    pub theme_override: Option<String>,
    documents_made: usize,
}

impl AppState {
    pub fn new(config: UserConfig) -> Self {
        let mut state = Self {
            config,
            tree: Box::new(DemoTree::new()),
            documents: Vec::new(),
            active_document: 0,
            workbench: "part_design".to_owned(),
            sections: FIRST_SECTIONS
                .iter()
                .map(|(w, s)| ((*w).to_owned(), (*s).to_owned()))
                .collect(),
            prompt: IDLE_PROMPT.to_owned(),
            panel: None,
            prefs_open: false,
            help_open: false,
            quit: false,
            recording: false,
            clipboard: false,
            open_file: None,
            theme_override: None,
            documents_made: 0,
        };
        state.new_document();
        state
    }

    pub fn new_document(&mut self) {
        self.documents_made += 1;
        self.documents.push(format!("Part{}", self.documents_made));
        self.active_document = self.documents.len() - 1;
    }

    /// Close a tab; the last one stays.
    pub fn close_document(&mut self, index: usize) {
        if self.documents.len() > 1 && index < self.documents.len() {
            self.documents.remove(index);
            if self.active_document >= index {
                self.active_document = self.active_document.saturating_sub(1);
            }
        }
    }

    pub fn document_name(&self) -> &str {
        self.documents
            .get(self.active_document)
            .map_or("", String::as_str)
    }

    pub fn theme(&self) -> &str {
        self.theme_override
            .as_deref()
            .or_else(|| self.config.settings.get_str("ui.theme"))
            .unwrap_or(THEMES[0])
    }

    pub fn flag(&self, id: &str) -> bool {
        self.config.settings.get_bool(id).unwrap_or(true)
    }
}
