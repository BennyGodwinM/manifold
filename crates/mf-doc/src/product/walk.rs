//! The walk over the occurrences of a product.

use super::*;

/// The children of one node still to be visited.
#[derive(Debug, Clone, Copy)]
struct Level {
    owner: NodeId,
    next: usize,
    world: [f64; 16],
    depth: usize,
    parent: Option<usize>,
    visible: bool,
    /// Instance that expanded `owner` as its definition.
    expanded_by: Option<NodeId>,
    entered: bool,
}

/// Pre-order walk over the occurrences of a product, using an explicit stack.
///
/// An instance yields itself, then the instances below it in the tree, then
/// those of its embedded definition. External sources are not opened.
/// Suppressed nodes hide their whole subtree. Iteration ends after the first
/// error.
#[derive(Debug, Clone)]
pub struct InstanceIter<'a> {
    doc: &'a Document,
    /// Children that are, or contain, instance nodes.
    children: HashMap<NodeId, Vec<NodeId>>,
    stack: Vec<Level>,
    /// Definitions currently being expanded.
    active: HashSet<NodeId>,
    yielded: usize,
    steps: usize,
    limit: usize,
}

impl<'a> InstanceIter<'a> {
    pub(super) fn new(doc: &'a Document) -> Self {
        let mut relevant = HashSet::new();
        for node in doc.nodes().filter(|n| n.kind == INSTANCE_KIND) {
            let mut up = Some(node.id);
            while let Some(id) = up {
                if !relevant.insert(id) {
                    break;
                }
                up = doc.node(id).and_then(|n| n.parent);
            }
        }
        let mut children = HashMap::new();
        for node in doc.nodes() {
            let kept: Vec<NodeId> = node
                .children
                .iter()
                .copied()
                .filter(|c| relevant.contains(c))
                .collect();
            if !kept.is_empty() {
                children.insert(node.id, kept);
            }
        }
        let root = Level {
            owner: doc.root(),
            next: 0,
            world: IDENTITY,
            depth: 0,
            parent: None,
            visible: true,
            expanded_by: None,
            entered: true,
        };
        Self {
            doc,
            children,
            stack: vec![root],
            active: HashSet::new(),
            yielded: 0,
            steps: 0,
            limit: DEFAULT_EXPANSION_LIMIT,
        }
    }

    /// Sets the step budget that guards against structures which multiply
    /// without bound. A step is one node visit or definition expansion.
    #[must_use]
    pub fn with_limit(mut self, limit: usize) -> Self {
        self.limit = limit;
        self
    }

    /// Steps taken so far, counted against the limit.
    pub fn steps(&self) -> usize {
        self.steps
    }

    fn step(&mut self) -> Result<()> {
        self.steps += 1;
        if self.steps > self.limit {
            Err(DocError::TooManyInstances { limit: self.limit })
        } else {
            Ok(())
        }
    }

    /// Queues the definition of an instance (and, if the definition is
    /// itself an instance, of that one) below `inner`.
    fn expand(&mut self, node: &Node, inner: Level) -> Result<()> {
        let doc = self.doc;
        let (mut user, mut target) = (node.id, embedded(node));
        while let Some(id) = target {
            self.step()?;
            let Some(definition) = doc.node(id).filter(|n| !n.is_suppressed()) else {
                break;
            };
            if self.children.contains_key(&id) {
                self.stack.push(Level {
                    owner: id,
                    expanded_by: Some(user),
                    entered: false,
                    ..inner
                });
            }
            user = id;
            target = embedded(definition);
        }
        Ok(())
    }

    fn advance(&mut self) -> Result<Option<Instance<'a>>> {
        let doc = self.doc;
        while let Some(top) = self.stack.last_mut() {
            if !top.entered {
                top.entered = true;
                let (owner, by) = (top.owner, top.expanded_by);
                if !self.active.insert(owner) {
                    return Err(DocError::InstanceCycle {
                        instance: by.unwrap_or(owner),
                        definition: owner,
                    });
                }
                continue;
            }
            let level = *top;
            let Some(&id) = self
                .children
                .get(&level.owner)
                .and_then(|c| c.get(level.next))
            else {
                if level.expanded_by.is_some() {
                    self.active.remove(&level.owner);
                }
                self.stack.pop();
                continue;
            };
            top.next += 1;
            self.step()?;
            let Some(node) = doc.node(id) else { continue };
            if node.is_suppressed() || node.kind == DEFINITIONS_KIND {
                continue;
            }
            let is_instance = node.kind == INSTANCE_KIND;
            let visible = level.visible && node.visible;
            let world = match node.params.value(PLACEMENT) {
                Some(Value::Transform(m)) if is_instance => compose(&level.world, m),
                _ => level.world,
            };
            let inner = Level {
                owner: id,
                next: 0,
                world,
                depth: level.depth + usize::from(is_instance),
                parent: if is_instance {
                    Some(self.yielded)
                } else {
                    level.parent
                },
                visible,
                expanded_by: None,
                entered: true,
            };
            if is_instance {
                // Pushed first so that it is walked after the own children.
                self.expand(node, inner)?;
            }
            self.stack.push(inner);
            if is_instance {
                self.yielded += 1;
                return Ok(Some(Instance {
                    node,
                    world,
                    depth: level.depth,
                    parent: level.parent,
                    visible,
                    source: source_of(node),
                }));
            }
        }
        Ok(None)
    }
}

impl<'a> Iterator for InstanceIter<'a> {
    type Item = Result<Instance<'a>>;

    fn next(&mut self) -> Option<Self::Item> {
        let next = self.advance();
        if next.is_err() {
            self.stack.clear();
        }
        next.transpose()
    }
}
