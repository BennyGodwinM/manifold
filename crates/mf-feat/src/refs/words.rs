//! References in words: the one place where faces, edges and vertices are
//! named for people, both in messages and in the lists of a panel. The text
//! is in the string table; a feature without a name is `ref.feature`, which
//! [`named`] replaces by the name once it is known.

use mf_diag::msg;
use mf_diag::msg::{Arg, Msg};
use mf_doc::NodeId;
use mf_topo::{FaceName, Role, SubShapeName};

/// What a face is on its feature: "side face 4".
pub fn face_role(face: &FaceName) -> String {
    role_of(face).to_string()
}

fn role_of(face: &FaceName) -> Msg {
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
    let out = msg!(key, number = number);
    match face.piece {
        0 => out,
        piece => msg!("pick.face.piece", face = out, piece = piece),
    }
}

/// A face with its feature: "Pad.1 / side face 4". Without a name the feature
/// is called by number.
fn face(f: &FaceName, feature: &dyn Fn(NodeId) -> Option<String>) -> Msg {
    let called = |id: u64| match feature(NodeId(id)) {
        Some(name) => Arg::node(id, name),
        None => msg!("ref.feature", number = id).into(),
    };
    let on = msg!(
        "ref.on",
        feature = called(f.origin.feature),
        face = role_of(f)
    );
    match mf_topo::name::instance_parts(f.origin.instance) {
        Some((by, i, j)) => msg!("ref.copy", face = on, i = i, j = j, feature = called(by)),
        None if f.origin.instance != 0 => msg!("ref.copy_again", face = on),
        None => on,
    }
}

/// "the edge between Pad.1 / side face 4 and Pad.1 / side face 5".
pub fn words(name: &SubShapeName, feature: &dyn Fn(NodeId) -> Option<String>) -> String {
    in_words(name, feature).to_string()
}

/// [`words`] before it has a language.
pub(crate) fn in_words(name: &SubShapeName, feature: &dyn Fn(NodeId) -> Option<String>) -> Msg {
    let piece = |out: Msg, piece: u32| match piece {
        0 => out,
        piece => msg!("ref.piece", what = out, piece = piece),
    };
    match name {
        SubShapeName::Face(f) => msg!("ref.face", face = face(f, feature)),
        SubShapeName::Edge(e) => {
            let (a, b) = (face(&e.faces[0], feature), face(&e.faces[1], feature));
            piece(msg!("ref.edge", a = a, b = b), e.piece)
        }
        SubShapeName::Vertex(v) => {
            let mut faces: Vec<Arg> = v.faces.iter().map(|f| face(f, feature).into()).collect();
            let last = faces.pop().unwrap_or_else(|| Arg::Text(String::new()));
            piece(
                msg!("ref.vertex", list = Arg::List(faces), last = last),
                v.piece,
            )
        }
    }
}

/// Most candidates an ambiguous reference names.
const NAMED_CANDIDATES: usize = 6;

/// The message for a reference that several sub-shapes answer to.
pub(super) fn ambiguous(what: Msg, candidates: &[SubShapeName]) -> Msg {
    let mut list: Vec<Msg> = candidates
        .iter()
        .take(NAMED_CANDIDATES)
        .map(|c| in_words(c, &|_| None))
        .collect();
    if candidates.len() > NAMED_CANDIDATES {
        list.push(Msg::verbatim("\u{2026}"));
    }
    let joined = list
        .into_iter()
        .rev()
        .reduce(|rest, first| msg!("ref.candidates", first = first, rest = rest));
    msg!(
        "ref.ambiguous",
        what = what,
        count = candidates.len(),
        candidates = joined.unwrap_or_else(|| Msg::verbatim(""))
    )
}

/// Puts feature names in the place of the numbers of a message.
pub fn named(message: &Msg, feature: &dyn Fn(NodeId) -> Option<String>) -> Msg {
    message.replace(&|part| {
        if part.key() != "ref.feature" {
            return None;
        }
        let Some(Arg::Int(number)) = part.get("number") else {
            return None;
        };
        let id = u64::try_from(*number).ok()?;
        let name = |name| msg!("ref.named", name = Arg::node(id, name));
        feature(NodeId(id)).map(name)
    })
}
