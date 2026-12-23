//! References in words: the one place where faces, edges and vertices are
//! named for people, both in messages and in the lists of a panel.

use mf_diag::i18n;
use mf_doc::NodeId;
use mf_topo::{FaceName, Role, SubShapeName};

/// The English of each key, registered for translation.
pub(crate) const STRINGS: [(&str, &str); 17] = [
    ("pick.face.primitive", "face {number}"),
    ("pick.face.start", "start face"),
    ("pick.face.end", "end face"),
    ("pick.face.side", "side face {number}"),
    ("pick.face.blend", "fillet face"),
    ("pick.face.chamfer", "chamfer face"),
    ("pick.face.other", "face {number}"),
    ("ref.feature", "feature #{number}"),
    ("ref.on", "{feature} / {face}"),
    ("ref.copy", "{face} (copy ({i}, {j}) by {feature})"),
    ("ref.copy_again", "{face} (a copy of a copy)"),
    ("ref.face", "the face {face}"),
    ("ref.edge", "the edge between {a} and {b}"),
    ("ref.vertex", "the vertex where {list} and {last} meet"),
    ("ref.lost", "{what} no longer exists"),
    (
        "ref.ambiguous",
        "ambiguous reference: {what} matches {count} candidates about equally well: {candidates}",
    ),
    (
        "ref.reattached",
        "{what} was re-attached to the nearest match",
    ),
];

/// The text of `key` with its `{name}`s filled in.
pub(crate) fn text(key: &str, args: &[(&str, &str)]) -> String {
    let mut out = i18n::tr(key);
    if out == key
        && let Some((_, english)) = STRINGS.iter().find(|s| s.0 == key)
    {
        (*english).clone_into(&mut out);
    }
    for (name, value) in args {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

/// What a face is on its feature: "side face 4".
pub fn face_role(face: &FaceName) -> String {
    let key = match face.origin.role {
        Role::Primitive => "pick.face.primitive",
        Role::StartCap => "pick.face.start",
        Role::EndCap => "pick.face.end",
        Role::Side => "pick.face.side",
        Role::Blend | Role::FILLET => "pick.face.blend",
        Role::CHAMFER => "pick.face.chamfer",
        Role::Other(_) => "pick.face.other",
    };
    let number = match face.origin.role {
        Role::Primitive => face.origin.element + 1,
        _ => face.origin.element,
    };
    let mut out = text(key, &[("number", &number.to_string())]);
    if face.piece > 0 {
        out = format!("{out}.{}", face.piece);
    }
    out
}

/// A face with its feature: "Pad.1 / side face 4". Without a name the feature
/// is called by number.
fn face(f: &FaceName, feature: &dyn Fn(NodeId) -> Option<String>) -> String {
    let called = |id: u64| {
        feature(NodeId(id)).unwrap_or_else(|| text("ref.feature", &[("number", &id.to_string())]))
    };
    let role = face_role(f);
    let on = text(
        "ref.on",
        &[("feature", &called(f.origin.feature)), ("face", &role)],
    );
    match mf_topo::name::instance_parts(f.origin.instance) {
        Some((by, i, j)) => text(
            "ref.copy",
            &[
                ("face", &on),
                ("i", &i.to_string()),
                ("j", &j.to_string()),
                ("feature", &called(by)),
            ],
        ),
        None if f.origin.instance != 0 => text("ref.copy_again", &[("face", &on)]),
        None => on,
    }
}

/// "the edge between Pad.1 / side face 4 and Pad.1 / side face 5".
pub fn words(name: &SubShapeName, feature: &dyn Fn(NodeId) -> Option<String>) -> String {
    let piece = |mut out: String, piece: u32| {
        if piece > 0 {
            out = format!("{out} ({piece})");
        }
        out
    };
    match name {
        SubShapeName::Face(f) => text("ref.face", &[("face", &face(f, feature))]),
        SubShapeName::Edge(e) => {
            let (a, b) = (face(&e.faces[0], feature), face(&e.faces[1], feature));
            piece(text("ref.edge", &[("a", &a), ("b", &b)]), e.piece)
        }
        SubShapeName::Vertex(v) => {
            let mut faces: Vec<String> = v.faces.iter().map(|f| face(f, feature)).collect();
            let last = faces.pop().unwrap_or_default();
            let list = faces.join(", ");
            piece(
                text("ref.vertex", &[("list", &list), ("last", &last)]),
                v.piece,
            )
        }
    }
}

/// Most candidates an ambiguous reference names.
const NAMED_CANDIDATES: usize = 6;

/// The message for a reference that several sub-shapes answer to.
pub(super) fn ambiguous(what: &str, candidates: &[SubShapeName]) -> String {
    let mut list: Vec<String> = candidates
        .iter()
        .take(NAMED_CANDIDATES)
        .map(|c| words(c, &|_| None))
        .collect();
    if candidates.len() > NAMED_CANDIDATES {
        list.push("\u{2026}".to_owned());
    }
    text(
        "ref.ambiguous",
        &[
            ("what", what),
            ("count", &candidates.len().to_string()),
            ("candidates", &list.join("; ")),
        ],
    )
}

/// Puts feature names in the place of the numbers of a message.
pub fn named(message: &str, feature: &dyn Fn(NodeId) -> Option<String>) -> String {
    // The text before the number, in the language of the message.
    let stem = text("ref.feature", &[("number", "")]);
    let mut out = String::new();
    let mut rest = message;
    while let Some(at) = rest.find(&stem).filter(|_| !stem.is_empty()) {
        let after = &rest[at + stem.len()..];
        let digits = after.len() - after.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let name = after[..digits]
            .parse()
            .ok()
            .and_then(|n| feature(NodeId(n)));
        out.push_str(&rest[..at]);
        match name {
            Some(name) => out.push_str(&name),
            None => out.push_str(&rest[at..at + stem.len() + digits]),
        }
        rest = &after[digits..];
    }
    out.push_str(rest);
    out
}
