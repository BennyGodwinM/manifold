//! Typed coordinates: the fields of the current tool stage, and the values that
//! hold the next point.

use mf_doc::Units;
use mf_feat::UnitKind;

use crate::doc::units::parse;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Horizontal,
    Vertical,
    Length,
    Angle,
    Width,
    Height,
    Radius,
    Distance,
    /// The second chamfer length.
    Second,
    Factor,
    Copies,
}

impl Field {
    pub fn key(self) -> &'static str {
        match self {
            Self::Horizontal => "sketch.field.h",
            Self::Vertical => "sketch.field.v",
            Self::Length => "sketch.field.length",
            Self::Angle => "sketch.field.angle",
            Self::Width => "sketch.field.width",
            Self::Height => "sketch.field.height",
            Self::Radius => "sketch.field.radius",
            Self::Distance => "sketch.field.distance",
            Self::Second => "sketch.field.second",
            Self::Factor => "sketch.field.factor",
            Self::Copies => "sketch.field.copies",
        }
    }

    pub fn unit(self) -> UnitKind {
        match self {
            Self::Angle => UnitKind::Angle,
            Self::Factor | Self::Copies => UnitKind::None,
            _ => UnitKind::Length,
        }
    }
}

/// The values read from the fields, in millimetres and radians.
#[derive(Debug, Clone, Default)]
pub struct Locks(Vec<(Field, f64)>);

impl Locks {
    pub fn get(&self, field: Field) -> Option<f64> {
        self.0.iter().find(|(f, _)| *f == field).map(|&(_, v)| v)
    }

    pub fn any(&self) -> bool {
        !self.0.is_empty()
    }
}

/// What has been typed.
#[derive(Debug, Default)]
pub struct Typed {
    pub texts: Vec<(Field, String)>,
}

impl Typed {
    /// Keeps the fields of the current stage, with their text.
    pub fn show(&mut self, fields: &[Field]) {
        if self.texts.iter().map(|t| t.0).eq(fields.iter().copied()) {
            return;
        }
        self.texts = fields.iter().map(|&f| (f, String::new())).collect();
    }

    pub fn clear(&mut self) {
        self.texts.iter_mut().for_each(|t| t.1.clear());
    }

    pub fn locks(&self, units: Units) -> Locks {
        Locks(
            self.texts
                .iter()
                .filter_map(|(field, text)| Some((*field, parse(units, field.unit(), text)?)))
                .collect(),
        )
    }
}
