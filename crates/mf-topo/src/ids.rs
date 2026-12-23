//! Typed arena indices.

use std::fmt;

use serde::{Deserialize, Serialize};

macro_rules! id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub u32);

        impl $name {
            /// Position in the arena.
            pub fn index(self) -> usize {
                self.0 as usize
            }

            /// Id of the given arena position (saturating).
            pub fn from_index(i: usize) -> Self {
                $name(u32::try_from(i).unwrap_or(u32::MAX))
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.0)
            }
        }
    };
}

id!(
    /// Vertex index.
    VertexId
);
id!(
    /// Edge index.
    EdgeId
);
id!(
    /// Coedge index.
    CoedgeId
);
id!(
    /// Loop index.
    LoopId
);
id!(
    /// Face index.
    FaceId
);
id!(
    /// Shell index.
    ShellId
);

/// Any entity of a body, used to name the subject of a defect or error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entity {
    /// The body as a whole.
    Body,
    /// A vertex.
    Vertex(VertexId),
    /// An edge.
    Edge(EdgeId),
    /// A coedge.
    Coedge(CoedgeId),
    /// A loop.
    Loop(LoopId),
    /// A face.
    Face(FaceId),
    /// A shell.
    Shell(ShellId),
}

impl fmt::Display for Entity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Entity::Body => write!(f, "body"),
            Entity::Vertex(i) => write!(f, "vertex {i}"),
            Entity::Edge(i) => write!(f, "edge {i}"),
            Entity::Coedge(i) => write!(f, "coedge {i}"),
            Entity::Loop(i) => write!(f, "loop {i}"),
            Entity::Face(i) => write!(f, "face {i}"),
            Entity::Shell(i) => write!(f, "shell {i}"),
        }
    }
}
