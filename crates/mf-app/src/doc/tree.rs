//! The specification tree as the layout shows it: the session's tree kept as a
//! flat list in reading order, which branches are open and the rows that are
//! therefore visible. The visible rows are listed only when something opens,
//! closes or changes, so a frame costs the same at ten rows and at ten
//! thousand.

use std::collections::{BTreeMap, HashMap, HashSet};

use mf_doc::NodeId;
use mf_doc::Units;
use mf_feat::kinds;
use mf_session::{DocId, Session, TreeNode, TreeState};

use crate::knowledge::Item;

/// One node in reading order.
struct Entry {
    /// Without its children; they follow in the list.
    node: TreeNode,
    parent: Option<usize>,
    depth: usize,
    /// Index after the last node below this one.
    end: usize,
    /// Position among its siblings, from 1, and their number.
    place: (usize, usize),
}

/// One visible line.
pub struct Row<'a> {
    pub node: &'a TreeNode,
    pub depth: usize,
    pub open: bool,
    pub has_children: bool,
    /// For each level of the indent, whether a later sibling continues its
    /// connector line.
    pub lines: Vec<bool>,
}

/// A keyboard movement in the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Up,
    Down,
    /// Close the branch, or go to the parent.
    Left,
    /// Open the branch, or go to its first child.
    Right,
    Home,
    End,
}

#[derive(Default)]
pub struct TreeView {
    entries: Vec<Entry>,
    by_id: HashMap<NodeId, usize>,
    /// Indices into `entries` of the visible rows, ascending.
    visible: Vec<usize>,
    document: Option<DocId>,
    epoch: Option<u64>,
    /// Branches the user has toggled away from their default, per document.
    toggled: BTreeMap<DocId, HashSet<NodeId>>,
    /// Node being renamed and the text so far.
    pub renaming: Option<(NodeId, String)>,
    pub rename_focused: bool,
    /// Bring this row into view.
    pub reveal: Option<NodeId>,
    /// The row under the pointer.
    pub hovered: Option<NodeId>,
    /// Vertical scroll position of the last frame.
    pub scroll: f32,
    /// The chosen row, when it is a parameter or relation and not a node.
    pub chosen: Option<NodeId>,
    items: HashMap<NodeId, Item>,
    /// Whether parameters and relations are listed.
    listed: (bool, bool),
}

fn open_by_default(node: &TreeNode, depth: usize) -> bool {
    depth == 0
        || node.kind == kinds::PART_BODY
        || node.kind == mf_doc::PARAMETERS_KIND
        || node.kind == crate::knowledge::RELATIONS_ROW
}

/// The scroll position that brings row `index` into a view `height` high, or
/// `None` if the row is wholly in view. A far row is centred.
pub fn scroll_to(offset: f32, height: f32, row: f32, index: usize) -> Option<f32> {
    let top = index as f32 * row;
    if top >= offset && top + row <= offset + height {
        return None;
    }
    Some((top - (height - row) / 2.0).max(0.0))
}

impl TreeView {
    /// Rebuild when the document or its content (`epoch`) changed.
    pub fn sync(&mut self, session: &mut Session, epoch: u64, listed: (bool, bool), units: Units) {
        let document = session.active().map(|d| d.id());
        if self.document == document && self.epoch == Some(epoch) && self.listed == listed {
            return;
        }
        self.listed = listed;
        if self.document != document {
            self.renaming = None;
        }
        self.document = document;
        self.epoch = Some(epoch);
        let mut root = match document {
            Some(_) => session.tree().map_err(|e| log::warn!("tree: {e}")).ok(),
            None => None,
        };
        self.items = match &mut root {
            Some(root) => crate::knowledge::augment(session, root, listed, units),
            None => HashMap::new(),
        };
        self.load(root);
        self.chosen = self.chosen.filter(|id| self.by_id.contains_key(id));
    }

    /// What a row that is no node stands for.
    pub fn item(&self, id: NodeId) -> Option<&Item> {
        self.items.get(&id)
    }

    /// Takes over a tree.
    fn load(&mut self, root: Option<TreeNode>) {
        self.entries.clear();
        self.by_id.clear();
        if let Some(root) = root {
            self.push(root, None, 0);
        }
        self.list_visible();
    }

    fn push(&mut self, mut node: TreeNode, parent: Option<usize>, depth: usize) {
        let at = self.entries.len();
        let children = std::mem::take(&mut node.children);
        self.by_id.insert(node.id, at);
        self.entries.push(Entry {
            node,
            parent,
            depth,
            end: at + 1,
            place: (1, 1),
        });
        let count = children.len();
        for (index, child) in children.into_iter().enumerate() {
            let below = self.entries.len();
            self.push(child, Some(at), depth + 1);
            self.entries[below].place = (index + 1, count);
        }
        self.entries[at].end = self.entries.len();
    }

    /// All nodes in reading order.
    #[cfg(test)]
    pub fn nodes(&self) -> impl Iterator<Item = &TreeNode> {
        self.entries.iter().map(|e| &e.node)
    }

    pub fn node(&self, id: NodeId) -> Option<&TreeNode> {
        Some(&self.entries.get(*self.by_id.get(&id)?)?.node)
    }

    fn has_children(&self, at: usize) -> bool {
        self.entries[at].end > at + 1
    }

    fn is_open(&self, at: usize) -> bool {
        let entry = &self.entries[at];
        let toggled = self
            .document
            .and_then(|d| self.toggled.get(&d))
            .is_some_and(|t| t.contains(&entry.node.id));
        open_by_default(&entry.node, entry.depth) != toggled
    }

    fn flip(&mut self, id: NodeId) {
        if let Some(document) = self.document {
            let toggled = self.toggled.entry(document).or_default();
            if !toggled.remove(&id) {
                toggled.insert(id);
            }
        }
    }

    pub fn toggle(&mut self, id: NodeId) {
        self.flip(id);
        self.list_visible();
    }

    /// Opens every branch above a node.
    pub fn open_to(&mut self, id: NodeId) {
        let Some(&found) = self.by_id.get(&id) else {
            return;
        };
        let mut at = self.entries[found].parent;
        let mut changed = false;
        while let Some(above) = at {
            if !self.is_open(above) {
                self.flip(self.entries[above].node.id);
                changed = true;
            }
            at = self.entries[above].parent;
        }
        if changed {
            self.list_visible();
        }
    }

    fn list_visible(&mut self) {
        let mut visible = std::mem::take(&mut self.visible);
        visible.clear();
        let mut at = 0;
        while at < self.entries.len() {
            visible.push(at);
            at = if self.has_children(at) && self.is_open(at) {
                at + 1
            } else {
                self.entries[at].end
            };
        }
        self.visible = visible;
    }

    pub fn begin_rename(&mut self, id: NodeId) {
        if let Some(node) = self.node(id) {
            self.renaming = Some((id, node.label.clone()));
            self.rename_focused = false;
        }
    }

    /// How many rows are visible.
    pub fn row_count(&self) -> usize {
        self.visible.len()
    }

    /// The nodes of the visible rows, from the top.
    pub fn visible_nodes(&self) -> impl Iterator<Item = NodeId> {
        self.visible.iter().map(|&at| self.entries[at].node.id)
    }

    /// The position of a node among its siblings, from 1, and how many there are.
    pub fn place(&self, id: NodeId) -> (usize, usize) {
        let at = self.by_id.get(&id);
        at.map_or((1, 1), |&at| self.entries[at].place)
    }

    /// The row a node is shown in, if no branch above it is closed.
    pub fn row_of(&self, id: NodeId) -> Option<usize> {
        self.visible.binary_search(self.by_id.get(&id)?).ok()
    }

    /// The visible row at a position from the top.
    pub fn row(&self, index: usize) -> Option<Row<'_>> {
        let &at = self.visible.get(index)?;
        let entry = &self.entries[at];
        let mut lines = vec![false; entry.depth];
        let mut below = at;
        for line in lines.iter_mut().rev() {
            let Some(parent) = self.entries[below].parent else {
                break;
            };
            *line = self.entries[below].end < self.entries[parent].end;
            below = parent;
        }
        let has_children = self.has_children(at);
        Some(Row {
            node: &entry.node,
            depth: entry.depth,
            open: has_children && self.is_open(at),
            has_children,
            lines,
        })
    }

    /// Moves from the row of `cursor`, opening or closing branches, and
    /// returns the node to select, if that changes.
    pub fn step(&mut self, cursor: Option<NodeId>, step: Step) -> Option<NodeId> {
        let last = self.visible.len().checked_sub(1)?;
        let current = cursor.and_then(|c| self.row_of(c));
        let target = match (step, current) {
            (Step::Home, _) | (Step::Down, None) => 0,
            (Step::End, _) | (Step::Up, None) => last,
            (Step::Up, Some(row)) => row.saturating_sub(1),
            (Step::Down, Some(row)) => (row + 1).min(last),
            (Step::Left | Step::Right, None) => return None,
            (Step::Left, Some(row)) => {
                let at = self.visible[row];
                if self.has_children(at) && self.is_open(at) {
                    self.toggle(self.entries[at].node.id);
                    return None;
                }
                let parent = self.entries[at].parent?;
                self.visible.binary_search(&parent).ok()?
            }
            (Step::Right, Some(row)) => {
                let at = self.visible[row];
                if !self.has_children(at) {
                    return None;
                }
                if !self.is_open(at) {
                    self.toggle(self.entries[at].node.id);
                    return None;
                }
                row + 1
            }
        };
        let id = self.entries[*self.visible.get(target)?].node.id;
        (cursor != Some(id)).then_some(id)
    }
}

/// Whether the tree shows the badge of a failed feature.
pub fn failed(node: &TreeNode) -> bool {
    node.state == TreeState::Error
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: u64, children: Vec<TreeNode>) -> TreeNode {
        TreeNode {
            id: NodeId(id),
            kind: "test".to_owned(),
            label: format!("n{id}"),
            icon: String::new(),
            state: TreeState::Ok,
            message: None,
            visible: true,
            selected: false,
            active: true,
            in_work: false,
            children,
        }
    }

    /// 1 { 2 { 3, 4 }, 5 }, with 2 closed by default.
    fn view() -> TreeView {
        let mut session = Session::default();
        session
            .execute("doc.new_part", &Default::default())
            .unwrap();
        let mut view = TreeView {
            document: session.active().map(|d| d.id()),
            ..TreeView::default()
        };
        let branch = node(2, vec![node(3, vec![]), node(4, vec![])]);
        view.load(Some(node(1, vec![branch, node(5, vec![])])));
        view
    }

    fn shown(view: &TreeView) -> Vec<u64> {
        (0..view.row_count())
            .filter_map(|i| view.row(i))
            .map(|r| r.node.id.0)
            .collect()
    }

    #[test]
    fn rows_follow_opening_and_closing() {
        let mut view = view();
        assert_eq!(shown(&view), [1, 2, 5]);
        view.toggle(NodeId(2));
        assert_eq!(shown(&view), [1, 2, 3, 4, 5]);
        assert_eq!(view.row(2).unwrap().lines, [true, true]);
        assert_eq!(view.row(3).unwrap().lines, [true, false]);
        assert_eq!(view.row(4).unwrap().lines, [false]);
        view.toggle(NodeId(2));
        assert_eq!(view.row_of(NodeId(4)), None);
        view.open_to(NodeId(4));
        assert_eq!(view.row_of(NodeId(4)), Some(3));
    }

    #[test]
    fn keyboard_steps() {
        let mut view = view();
        let n = |v: u64| Some(NodeId(v));
        assert_eq!(view.step(None, Step::Down), n(1));
        assert_eq!(view.step(None, Step::Up), n(5));
        assert_eq!(view.step(n(1), Step::Down), n(2));
        assert_eq!(view.step(n(5), Step::Down), None, "stays at the end");
        assert_eq!(view.step(n(1), Step::Up), None);
        assert_eq!(view.step(n(2), Step::End), n(5));
        assert_eq!(view.step(n(5), Step::Home), n(1));
        // Right opens, then enters; left leaves, then closes.
        assert_eq!(view.step(n(2), Step::Right), None);
        assert_eq!(shown(&view), [1, 2, 3, 4, 5]);
        assert_eq!(view.step(n(2), Step::Right), n(3));
        assert_eq!(view.step(n(3), Step::Right), None);
        assert_eq!(view.step(n(3), Step::Left), n(2));
        assert_eq!(view.step(n(2), Step::Left), None);
        assert_eq!(shown(&view), [1, 2, 5]);
        assert_eq!(view.step(n(2), Step::Left), n(1));
    }

    #[test]
    fn scrolling_only_when_the_row_is_out_of_view() {
        assert_eq!(scroll_to(0.0, 100.0, 20.0, 0), None);
        assert_eq!(scroll_to(0.0, 100.0, 20.0, 4), None);
        assert_eq!(scroll_to(0.0, 100.0, 20.0, 5), Some(60.0));
        assert_eq!(scroll_to(0.0, 100.0, 20.0, 5000), Some(99_960.0));
        assert_eq!(scroll_to(200.0, 100.0, 20.0, 1), Some(0.0));
    }
}
