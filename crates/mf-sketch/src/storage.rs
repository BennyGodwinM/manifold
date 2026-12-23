//! Serialisation with validation on load.

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::constraint::{Constraint, ConstraintId};
use crate::entity::{Entity, EntityId};
use crate::error::SketchError;
use crate::sketch::Sketch;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Data {
    next_entity: u64,
    next_constraint: u64,
    entities: Vec<(EntityId, Entity)>,
    constraints: Vec<(ConstraintId, Constraint)>,
}

impl Serialize for Sketch {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        Data {
            next_entity: self.next_entity,
            next_constraint: self.next_constraint,
            entities: self.entities().map(|(i, e)| (i, e.clone())).collect(),
            constraints: self.constraints().map(|(i, c)| (i, c.clone())).collect(),
        }
        .serialize(s)
    }
}

fn build(d: Data) -> Result<Sketch, SketchError> {
    let mut s = Sketch {
        next_entity: d.next_entity,
        next_constraint: d.next_constraint,
        ..Sketch::default()
    };
    for (id, e) in d.entities {
        if id.0 >= d.next_entity || s.entities.insert(id, e).is_some() {
            return Err(SketchError::DuplicateId(id.0));
        }
    }
    for e in s.entities.values() {
        s.check_geometry(&e.geometry)?;
    }
    for (id, c) in d.constraints {
        s.check_constraint(&c.kind)?;
        if !c.driving && c.kind.value().is_none() {
            return Err(SketchError::Invalid("only dimensions can be non-driving"));
        }
        if id.0 >= d.next_constraint || s.constraints.insert(id, c).is_some() {
            return Err(SketchError::DuplicateId(id.0));
        }
    }
    Ok(s)
}

impl<'de> Deserialize<'de> for Sketch {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        build(Data::deserialize(d)?).map_err(D::Error::custom)
    }
}
