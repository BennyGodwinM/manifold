//! Which features made the faces of a name.

use mf_diag::{msg, msg::Msg};
use mf_doc::{Document, Inputs, Node, NodeId, Value};
use mf_topo::{FaceName, SubShapeName};

use super::parse_name;
use super::words::in_words;

/// For each face of a name, the feature that the face first exists after: the
/// one that made it, or for a copy the pattern or mirror that copied it.
pub fn makers(name: &SubShapeName) -> Vec<NodeId> {
    let maker = |f: &FaceName| {
        let by = mf_topo::name::instance_parts(f.origin.instance).map(|(by, ..)| by);
        NodeId(by.unwrap_or(f.origin.feature))
    };
    match name {
        SubShapeName::Face(f) => vec![maker(f)],
        SubShapeName::Edge(e) => e.faces.iter().map(maker).collect(),
        SubShapeName::Vertex(v) => v.faces.iter().map(maker).collect(),
    }
}

/// Where a node stands in the tree, for comparing tree order.
fn place(doc: &Document, id: NodeId) -> Option<Vec<usize>> {
    let mut node = doc.node(id)?;
    let mut path = Vec::new();
    while let Some(parent) = node.parent.and_then(|p| doc.node(p)) {
        path.push(parent.children.iter().position(|&c| c == node.id)?);
        node = parent;
    }
    path.reverse();
    Some(path)
}

/// The feature that generated a sub-shape, which is what a new reference to it
/// records: of the makers of its faces, the last in the tree. `None` if one of
/// them is not a node of the document.
pub fn maker(doc: &Document, name: &SubShapeName) -> Option<NodeId> {
    let mut placed = makers(name)
        .into_iter()
        .map(|id| Some((place(doc, id)?, id)))
        .collect::<Option<Vec<_>>>()?;
    placed.sort_unstable();
    placed.pop().map(|(_, id)| id)
}

/// Why references of `node` into its body cannot be found, when it is because
/// a feature that made them is suppressed or gone.
pub(crate) fn missing_maker(node: &Node, inputs: &Inputs) -> Option<Msg> {
    let references = node.params.iter().flat_map(|(_, p)| match &p.value {
        Value::SubShape(r) => std::slice::from_ref(r),
        Value::SubShapes(list) | Value::ValuedSubShapes { list, .. } => list.items(),
        _ => &[],
    });
    for r in references.filter(|r| inputs.is_soft(r.node)) {
        let Ok(name) = parse_name(&r.name) else {
            continue;
        };
        let why = makers(&name)
            .into_iter()
            .find_map(|id| match inputs.member(id) {
                None => Some(msg!("ref.deleted", number = id.0)),
                Some((made_by, true)) => Some(msg!("ref.suppressed", name = made_by)),
                Some(_) => None,
            });
        if let Some(why) = why {
            let what = in_words(&name, &|_| None);
            return Some(msg!("ref.missing", what = what, why = why));
        }
    }
    None
}
