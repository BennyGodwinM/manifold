//! Saved form of a parameter set: formulas as text, re-validated on load.

use crate::error::SetError;
use crate::options::Options;
use crate::set::{ParameterSet, Source};
use crate::value::{ParamType, Value};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Saved source of one parameter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceData {
    /// A typed-in value.
    Value(Value),
    /// Canonical formula text.
    Formula(String),
}

/// Saved parameter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParameterData {
    /// Name.
    pub name: String,
    /// Type.
    #[serde(rename = "type")]
    pub ty: ParamType,
    /// Value or formula.
    pub source: SourceData,
}

/// Saved parameter set, in insertion order.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SetData {
    /// The parameters.
    pub parameters: Vec<ParameterData>,
}

impl ParameterSet {
    /// The saved form.
    pub fn to_data(&self) -> SetData {
        let parameters = self
            .entries()
            .map(|e| ParameterData {
                name: e.name.clone(),
                ty: e.ty,
                source: match &e.source {
                    Source::Literal(v) => SourceData::Value(v.clone()),
                    Source::Formula(x) => SourceData::Formula(x.to_string()),
                },
            })
            .collect();
        SetData { parameters }
    }

    /// Rebuilds a set, checking every name, value and formula. Values are not
    /// computed until the set is evaluated. Use this rather than `Deserialize`
    /// when the options differ from the defaults, for instance added units.
    pub fn from_data(data: SetData, options: Options) -> Result<Self, SetError> {
        let mut set = Self::new(options);
        for p in data.parameters {
            match p.source {
                SourceData::Value(v) => set.add_literal(&p.name, p.ty, v)?,
                SourceData::Formula(text) => set.add_formula(&p.name, p.ty, &text)?,
            }
        }
        Ok(set)
    }
}

impl Serialize for ParameterSet {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.to_data().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for ParameterSet {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let data = SetData::deserialize(deserializer)?;
        Self::from_data(data, Options::default()).map_err(D::Error::custom)
    }
}
