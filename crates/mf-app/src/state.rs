//! The application context that commands act on.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

use mf_cmd::{Args, UserConfig};
use mf_doc::{NodeId, Units};
use mf_session::{DocId, Session, SessionOptions};

use crate::defaults::{FIRST_SECTIONS, THEMES};
use crate::diag::CrashNotice;
use crate::doc::journal::Journals;
use crate::doc::recent;
use crate::doc::scene::SceneView;
use crate::doc::tree::TreeView;
use crate::files::FileRequest;
use crate::layout::dialogs::{Confirm, Recoverable};
use crate::layout::notify::Notice;
use crate::panel::FeaturePanel;
use crate::perf::FrameTimes;
use crate::script::Macro;
use crate::strings::{tr, tr_args};
use crate::viewport::view::{Request, ViewState};

/// A command waiting to be executed after the frame is drawn.
pub type Invocation = (String, Args);

pub struct AppState {
    /// Where the keyboard is and goes.
    pub focus: crate::a11y::Focus,
    pub config: UserConfig,
    pub session: Session,
    /// The viewport's copy of the scene.
    pub scene: SceneView,
    pub tree: TreeView,
    /// The node under the pointer in the viewport.
    pub view_hover: Option<NodeId>,
    pub view: ViewState,
    pub log_open: bool,
    pub focus_search: bool,
    /// A file dialog a command has asked for.
    pub request: Option<FileRequest>,
    /// The report of an earlier crash, until dismissed.
    pub crash: Option<CrashNotice>,
    pub workbench: String,
    /// Active action-bar section per workbench.
    pub sections: HashMap<String, String>,
    pub prompt: String,
    pub panel: Option<FeaturePanel>,
    /// A panel waiting for its profile to be sketched.
    pub panel_stash: Option<crate::panel::Stash>,
    /// The open parameter window.
    pub knowledge: Option<crate::knowledge::dialog::Dialog>,
    /// The sketch being edited in the Sketcher workbench.
    pub sketch: Option<Box<crate::sketcher::Sketcher>>,
    /// The Sketch command is waiting for a plane or planar face.
    pub sketch_pick: bool,
    /// Sub-elements hovered and selected.
    pub picks: crate::pick::Picks,
    /// Node whose properties are shown.
    pub properties: Option<crate::layout::properties::Properties>,
    pub confirm: Option<Confirm>,
    /// Journals offered for recovery.
    pub recovery: Vec<Recoverable>,
    pub notices: Vec<Notice>,
    pub prefs_open: bool,
    pub help_open: bool,
    pub quit: bool,
    /// Closing documents one by one on the way out.
    pub quitting: bool,
    /// Close this document once its save succeeds.
    pub close_after_save: Option<DocId>,
    pub recording: Option<Macro>,
    /// Text of the last finished macro.
    pub last_macro: Option<String>,
    /// `--theme`: applies to this run only, until the theme is switched.
    pub theme_override: Option<String>,
    /// Frames until a lightweight document is taken into design mode.
    pub design_wait: Option<(DocId, u8)>,
    /// PNG of the view, taken for the save about to run.
    pub thumbnail: Option<Vec<u8>>,
    /// False while a script runs: nothing asks questions then.
    pub interactive: bool,
    /// Bumped by every command that may change a document.
    pub epoch: u64,
    /// Failures already announced.
    pub announced: BTreeSet<(DocId, NodeId, String)>,
    pub journals: Journals,
    /// Timings of the last frame.
    pub frame_times: FrameTimes,
    pub config_dir: Option<PathBuf>,
    /// The active document last time, to notice a switch.
    shown: Option<DocId>,
    made: [u32; 2],
}

/// Session options from the settings; unsaved work is journaled in the
/// settings folder unless the user chose another place.
pub fn session_options(config: &UserConfig, dir: Option<&std::path::Path>) -> SessionOptions {
    let mut options = SessionOptions::from_settings(&config.settings);
    let chosen = config.settings.get_str("files.recovery_dir").unwrap_or("");
    if let Some(dir) = dir.filter(|_| chosen.is_empty()) {
        options.recovery_dir = dir.join("recovery");
    }
    options
}

impl AppState {
    /// A state with no document open.
    pub fn new(config: UserConfig, config_dir: Option<PathBuf>) -> Self {
        let session = Session::new(session_options(&config, config_dir.as_deref()));
        Self {
            focus: Default::default(),
            config,
            session,
            scene: SceneView::default(),
            tree: TreeView::default(),
            view_hover: None,
            view: ViewState::default(),
            log_open: false,
            focus_search: false,
            request: None,
            crash: None,
            workbench: "part_design".to_owned(),
            sections: FIRST_SECTIONS
                .iter()
                .map(|(w, s)| ((*w).to_owned(), (*s).to_owned()))
                .collect(),
            prompt: tr("ui.prompt.idle"),
            panel: None,
            panel_stash: None,
            knowledge: None,
            sketch: None,
            sketch_pick: false,
            picks: Default::default(),
            properties: None,
            confirm: None,
            recovery: Vec::new(),
            notices: Vec::new(),
            prefs_open: false,
            help_open: false,
            quit: false,
            quitting: false,
            close_after_save: None,
            recording: None,
            last_macro: None,
            theme_override: None,
            design_wait: None,
            thumbnail: None,
            interactive: true,
            epoch: 0,
            announced: BTreeSet::new(),
            journals: Journals::default(),
            frame_times: FrameTimes::default(),
            config_dir,
            shown: None,
            made: [0; 2],
        }
    }

    /// The default name of the next new part (0) or product (1).
    pub fn next_name(&mut self, product: bool) -> String {
        self.made[usize::from(product)] += 1;
        let key = if product {
            "doc.default_product"
        } else {
            "doc.default_name"
        };
        let number = self.made[usize::from(product)].to_string();
        tr_args(key, &[("number", &number)])
    }

    /// Brings the scene and the tree up to date with the session.
    pub fn refresh(&mut self) {
        let id = self.session.active().map(|d| d.id());
        if id != self.shown {
            self.shown = id;
            self.view.request(Request::FitAll);
            self.properties = None;
            if let Some(open) = self.session.active() {
                let product = open.document().kind() == mf_doc::DocKind::Product;
                let bench = if product {
                    "assembly_design"
                } else {
                    "part_design"
                };
                self.workbench = bench.to_owned();
            }
        }
        crate::sketcher::sync(self);
        self.scene.sync(&mut self.session);
        let shown = (
            self.flag("tree.show_parameters"),
            self.flag("tree.show_relations"),
        );
        let units = self.units();
        self.tree.sync(&mut self.session, self.epoch, shown, units);
        crate::pick::warm(self);
        crate::pick::prune(self);
    }

    /// Everything changed, for instance after a failed command.
    pub fn refresh_all(&mut self) {
        self.epoch += 1;
        self.refresh();
    }

    /// Units of the active document, or of new documents.
    pub fn units(&self) -> Units {
        self.session
            .active()
            .map_or_else(|| self.session.options().units, |d| d.document().units())
    }

    pub fn selection(&self) -> Vec<NodeId> {
        crate::doc::selection(&self.session)
    }

    pub fn add_recent(&mut self, path: &std::path::Path) {
        recent::add(&mut self.config.settings, path);
    }

    pub fn notify(&mut self, text: String) {
        Notice::push(&mut self.notices, text, false);
    }

    pub fn notify_error(&mut self, text: String) {
        Notice::push(&mut self.notices, text, true);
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
