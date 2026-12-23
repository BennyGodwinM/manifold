//! Keyboard operation and accessibility: where the focus is, where it goes,
//! and the ring that shows it.
//!
//! Each frame starts with [`begin`] (keys that move the focus or close the
//! top-most window) and ends with [`end`] (focus requests, arrow-key locks and
//! the focus ring).

mod keys;
pub mod node;
pub mod picking;

use egui::{Context, EventFilter, Id, Popup, Response, Stroke, StrokeKind, Ui};

pub(crate) use keys::plain;

use crate::state::{AppState, Invocation};
use crate::theme::Look;

/// Frames for which a wanted focus is asked for; the first may be a sizing pass.
const TRIES: u8 = 4;

/// The parts of the main window that a shortcut moves between, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Region {
    TopBar,
    Tree,
    Viewport,
    ActionBar,
    Panel,
}

const REGIONS: usize = 5;

/// Widgets the arrow keys move between.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    DocumentTabs,
    Sections,
    Actions,
    Pages,
    Files,
}

const GROUPS: usize = 5;

/// A window that Escape closes and that hands the focus back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    Panel,
    Properties,
    Help,
    Log,
    Crash,
    Recovery,
    Confirm,
    Preferences,
    Browser,
}

/// What was drawn this frame.
#[derive(Debug, Default)]
struct Drawn {
    regions: [Vec<Id>; REGIONS],
    /// Where the region shortcut lands.
    entry: [Option<Id>; REGIONS],
    groups: [Vec<Id>; GROUPS],
    /// The group member that stands for the current choice.
    current: [Option<Id>; GROUPS],
    /// Buttons in one row of the action bar.
    per_row: usize,
}

#[derive(Debug, Default)]
pub struct Focus {
    now: Drawn,
    last: Drawn,
    /// Open windows, the newest last, with the focus each took over.
    stack: Vec<(Overlay, Option<Id>)>,
    /// Keyboard picking mode has taken the keys.
    pub(crate) picking: bool,
    /// The window waiting to place the focus on its first control.
    initial: Option<(Overlay, u8)>,
    /// A widget to focus, and how often it has been asked for.
    want: Option<(Id, u8)>,
    /// Regions to move by, from the region shortcut.
    pub cycle: i32,
    /// The focus while no menu was open.
    before_menu: Option<Id>,
    menu_was_open: bool,
    /// The widget whose context menu was opened by keyboard.
    pub(crate) keyboard_menu: Option<Id>,
    /// The next menu entry drawn takes the focus.
    menu_first: u8,
    /// The pass in which a menu entry last asked for the keyboard.
    menu_pass: u64,
    /// Title bars drawn this frame, which the arrows move.
    title_bars: Vec<Id>,
    /// Set by the search field while its result list shows.
    pub search_open: bool,
}

impl Focus {
    /// Asks for the focus to move to `id`.
    pub fn want(&mut self, id: Id) {
        self.want = Some((id, TRIES));
    }

    /// Records a focusable widget of a region.
    pub fn region(&mut self, region: Region, id: Id) {
        self.now.regions[region as usize].push(id);
    }

    /// Where the region shortcut puts the focus.
    pub fn entry(&mut self, region: Region, id: Id) {
        self.now.entry[region as usize].get_or_insert(id);
    }

    pub(crate) fn movable(&mut self, title_bar: Id) {
        self.title_bars.push(title_bar);
    }

    pub fn member(&mut self, group: Group, id: Id) {
        self.now.groups[group as usize].push(id);
    }

    pub fn current(&mut self, group: Group, id: Id) {
        self.now.current[group as usize] = Some(id);
    }

    pub fn per_row(&mut self, count: usize) {
        self.now.per_row = count;
    }

    /// True if `id` was drawn as part of `region` in the last frame.
    /// The window on top, which has the keys.
    pub fn top(&self) -> Option<Overlay> {
        self.stack.last().map(|s| s.0)
    }

    pub fn in_region(&self, region: Region, id: Id) -> bool {
        self.last.regions[region as usize].contains(&id)
            || self.now.regions[region as usize].contains(&id)
    }

    /// Gives the first control of a newly opened window the focus.
    pub fn initial(&mut self, overlay: Overlay, response: &Response) {
        let Some((wanted, tries)) = self.initial else {
            return;
        };
        if wanted != overlay {
            return;
        }
        if response.has_focus() || tries == 0 {
            self.initial = None;
        } else {
            response.request_focus();
            self.initial = Some((wanted, tries - 1));
        }
    }

    /// Records a window that takes the focus in the frame it opens, with the
    /// focus it took over from.
    pub fn opened(&mut self, overlay: Overlay, opener: Option<Id>) {
        if !self.stack.iter().any(|(o, _)| *o == overlay) {
            self.stack.push((overlay, opener));
        }
    }

    /// The next menu to be drawn starts on its first entry.
    pub fn enter_menu(&mut self) {
        self.menu_first = TRIES;
    }

    /// Call for every entry of a menu, in order.
    pub fn menu_entry(&mut self, response: &Response) {
        // Only the first entry of a pass asks; a later one would take it over.
        let pass = response.ctx.cumulative_pass_nr();
        if self.menu_first == 0 || self.menu_pass == pass {
            return;
        }
        self.menu_pass = pass;
        if response.has_focus() {
            self.menu_first = 0;
        } else {
            response.request_focus();
            self.menu_first -= 1;
        }
    }
}

/// Keeps Tab and Shift+Tab inside the window being drawn.
pub fn trap(ui: &Ui) {
    let layer = ui.layer_id();
    ui.ctx().memory_mut(|m| m.set_modal_layer(layer));
}

/// Page Up and Page Down scroll the list being drawn.
pub fn scroll_by_page(ui: &mut Ui, page: f32) {
    let ctx = ui.ctx().clone();
    let pages =
        keys::plain(&ctx, egui::Key::PageUp) as f32 - keys::plain(&ctx, egui::Key::PageDown) as f32;
    if pages != 0.0 {
        ui.scroll_with_delta(egui::vec2(0.0, pages * page));
    }
}

/// Names the bars of a scroll area, which egui leaves unnamed.
pub fn name_scroll_bars(ui: &Ui, scroll: Id) {
    for axis in 0..2usize {
        let id = scroll.with(axis);
        if ui.ctx().has_accesskit_node(id) {
            let name = crate::strings::tr("ui.a11y.scroll_bar");
            ui.ctx()
                .accesskit_node_builder(id, |n| n.set_label(name.as_str()));
        }
    }
}

/// The open windows, in the order that new ones are stacked.
fn open_windows(state: &AppState, browser: bool) -> Vec<Overlay> {
    [
        (Overlay::Panel, state.panel.is_some()),
        (Overlay::Properties, state.properties.is_some()),
        (Overlay::Help, state.help_open),
        (Overlay::Log, state.log_open),
        (Overlay::Crash, state.crash.is_some()),
        (Overlay::Recovery, !state.recovery.is_empty()),
        (Overlay::Confirm, state.confirm.is_some()),
        (Overlay::Preferences, state.prefs_open),
        (Overlay::Browser, browser),
    ]
    .into_iter()
    .filter_map(|(o, open)| open.then_some(o))
    .collect()
}

/// Follows windows opening and closing.
fn track(ctx: &Context, focus: &mut Focus, open: &[Overlay]) {
    let focused = ctx.memory(|m| m.focused());
    let mut back = None;
    focus.stack.retain(|(overlay, opener)| {
        let stays = open.contains(overlay);
        if !stays {
            // The oldest closed window's opener is the one still drawn.
            back = back.or(*opener);
        }
        stays
    });
    if let Some(id) = back {
        focus.want(id);
    }
    for &overlay in open {
        if !focus.stack.iter().any(|(o, _)| *o == overlay) {
            let opener = back.or(focused).or(focus.before_menu);
            focus.stack.push((overlay, opener));
            focus.initial = Some((overlay, TRIES));
        }
    }
    if focus.initial.is_some_and(|(o, _)| !open.contains(&o)) {
        focus.initial = None;
    }
}

/// Before the widgets: handles the keys that move the focus.
pub fn begin(
    ctx: &Context,
    state: &mut AppState,
    queue: &mut Vec<Invocation>,
    browser: bool,
    capturing: bool,
) {
    let focus = &mut state.focus;
    focus.last = std::mem::take(&mut focus.now);
    focus.title_bars.clear();
    let open = open_windows(state, browser);
    track(ctx, &mut state.focus, &open);
    if capturing {
        return;
    }
    picking::begin(ctx, state, queue);
    crate::panel::keys::begin(ctx, state);
    keys::escape(ctx, state, queue);
    keys::arrows(ctx, &mut state.focus);
    keys::regions(ctx, state);
}

/// After the widgets: moves the focus and paints the ring around it.
pub fn end(ctx: &Context, state: &mut AppState, look: &Look) {
    let renaming = state.tree.renaming.is_some();
    let focus = &mut state.focus;
    let menu_open = Popup::is_any_open(ctx);
    let focused = ctx.memory(|m| m.focused());
    // True if nothing but an entry of the menu that just closed has the focus.
    let stranded = focused.is_none_or(|id| {
        ctx.read_response(id)
            .is_none_or(|r| r.layer_id.order == egui::Order::Foreground)
    });
    if focus.menu_was_open && !menu_open && stranded && focus.want.is_none() {
        let keyboard = ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::Key { .. }))
        });
        if let Some(id) = focus.before_menu.filter(|_| keyboard) {
            focus.want(id);
        }
    }
    focus.menu_was_open = menu_open;
    if !menu_open {
        focus.keyboard_menu = None;
        focus.menu_first = 0;
    }
    if let Some((id, tries)) = focus.want {
        ctx.memory_mut(|m| m.request_focus(id));
        focus.want = (tries > 1 && focused != Some(id)).then_some((id, tries - 1));
        ctx.request_repaint();
    }
    let focused = ctx.memory(|m| m.focused());
    if !menu_open {
        focus.before_menu = focused;
    }
    let Some(id) = focused else { return };
    let locked = !renaming
        && (focus.title_bars.contains(&id)
            || focus.now.groups.iter().any(|g| g.contains(&id))
            || focus.now.regions[Region::Tree as usize].contains(&id)
            || focus.now.regions[Region::Viewport as usize].first() == Some(&id));
    if locked {
        let filter = EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            ..Default::default()
        };
        ctx.memory_mut(|m| m.set_focus_lock_filter(id, filter));
    }
    ring(ctx, look, id);
}

fn ring(ctx: &Context, look: &Look, id: Id) {
    let Some(response) = ctx.read_response(id) else {
        return;
    };
    let width = look.s.focus_ring;
    let rect = response
        .interact_rect
        .expand(width)
        .intersect(ctx.content_rect());
    if rect.is_positive() {
        ctx.layer_painter(response.layer_id).rect_stroke(
            rect,
            look.radius(),
            Stroke::new(width, look.c.focus),
            StrokeKind::Inside,
        );
    }
}
