//! The application context that commands act on.

use std::collections::HashMap;
use std::path::PathBuf;

use mf_cmd::{Args, UserConfig};

use crate::defaults::{FIRST_SECTIONS, THEMES};
use crate::diag::CrashNotice;
use crate::files::DialogKind;
use crate::layout::panels::CommandPanel;
use crate::strings::{tr, tr_args};
use crate::tree_model::{DemoTree, TreeModel};
use crate::viewport::demo::DemoScene;
use crate::viewport::source::SceneSource;
use crate::viewport::view::ViewState;

/// A command waiting to be executed after the frame is drawn.
pub type Invocation = (String, Args);

pub struct AppState {
    pub config: UserConfig,
    pub tree: Box<dyn TreeModel>,
    /// What the viewport shows.
    pub scene: Box<dyn SceneSource>,
    pub view: ViewState,
    pub log_open: bool,
    pub focus_search: bool,
    /// A file dialog a command has asked for.
    pub dialog: Option<DialogKind>,
    /// The report of an earlier crash, until dismissed.
    pub crash: Option<CrashNotice>,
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
        let scene = DemoScene::new(&config.settings, None).unwrap_or_else(|e| {
            log::error!("{e}");
            DemoScene::default()
        });
        let mut state = Self {
            config,
            scene: Box::new(scene),
            view: ViewState::default(),
            log_open: false,
            focus_search: false,
            dialog: None,
            crash: None,
            tree: Box::new(DemoTree::new()),
            documents: Vec::new(),
            active_document: 0,
            workbench: "part_design".to_owned(),
            sections: FIRST_SECTIONS
                .iter()
                .map(|(w, s)| ((*w).to_owned(), (*s).to_owned()))
                .collect(),
            prompt: tr("ui.prompt.idle"),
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
        let number = self.documents_made.to_string();
        self.documents
            .push(tr_args("doc.default_name", &[("number", &number)]));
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
