//! Display units. Internally lengths are millimetres and angles radians.

use mf_diag::msg::NumberFormat;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// A length unit offered for display and entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LengthUnit {
    /// Millimetre (internal unit).
    #[default]
    Mm,
    /// Centimetre.
    Cm,
    /// Metre.
    M,
    /// International inch (25.4 mm).
    In,
    /// International foot (304.8 mm).
    Ft,
    /// Micrometre.
    Um,
}

impl LengthUnit {
    /// Every length unit, in menu order.
    pub const ALL: [LengthUnit; 6] = [Self::Mm, Self::Cm, Self::M, Self::In, Self::Ft, Self::Um];

    /// Millimetres in one of this unit.
    pub fn millimetres(self) -> f64 {
        // A micrometre, by definition.
        const MICROMETRE: f64 = 0.001;
        match self {
            Self::Mm => 1.0,
            Self::Cm => 10.0,
            Self::M => 1000.0,
            Self::In => 25.4,
            Self::Ft => 304.8,
            Self::Um => MICROMETRE,
        }
    }

    /// Unit symbol as shown to the user.
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Mm => "mm",
            Self::Cm => "cm",
            Self::M => "m",
            Self::In => "in",
            Self::Ft => "ft",
            Self::Um => "µm",
        }
    }

    /// Unit for a symbol; `um` is accepted for `µm`.
    pub fn from_symbol(symbol: &str) -> Option<Self> {
        if symbol == "um" {
            return Some(Self::Um);
        }
        Self::ALL.into_iter().find(|u| u.symbol() == symbol)
    }

    /// Converts a value given in this unit to millimetres.
    pub fn to_mm(self, value: f64) -> f64 {
        value * self.millimetres()
    }

    /// Converts millimetres to this unit.
    pub fn from_mm(self, mm: f64) -> f64 {
        mm / self.millimetres()
    }

    /// Formats a millimetre value in this unit, e.g. `"25.40 mm"`.
    pub fn format(self, mm: f64, decimals: usize) -> String {
        format_number(self.from_mm(mm), decimals) + " " + self.symbol()
    }
}

/// An angle unit offered for display and entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AngleUnit {
    /// Degree.
    #[default]
    Deg,
    /// Radian (internal unit).
    Rad,
}

impl AngleUnit {
    /// Every angle unit, in menu order.
    pub const ALL: [AngleUnit; 2] = [Self::Deg, Self::Rad];

    /// Radians in one of this unit.
    pub fn radians(self) -> f64 {
        match self {
            Self::Deg => PI / 180.0,
            Self::Rad => 1.0,
        }
    }

    /// Unit symbol as shown to the user.
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Deg => "deg",
            Self::Rad => "rad",
        }
    }

    /// Unit for a symbol.
    pub fn from_symbol(symbol: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|u| u.symbol() == symbol)
    }

    /// Converts a value given in this unit to radians.
    pub fn to_rad(self, value: f64) -> f64 {
        value * self.radians()
    }

    /// Converts radians to this unit.
    pub fn from_rad(self, rad: f64) -> f64 {
        rad / self.radians()
    }

    /// Formats a radian value in this unit, e.g. `"90.0 deg"`.
    pub fn format(self, rad: f64, decimals: usize) -> String {
        format_number(self.from_rad(rad), decimals) + " " + self.symbol()
    }
}

/// Fixed-point formatting that never prints a negative zero.
fn format_number(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    match text.strip_prefix('-') {
        Some(rest) if rest.chars().all(|c| c == '0' || c == '.') => rest.to_owned(),
        _ => text,
    }
}

/// Per-document display settings.
///
/// Defaults: millimetres with 3 decimals, degrees with 2 decimals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Units {
    /// Length display unit.
    pub length: LengthUnit,
    /// Angle display unit.
    pub angle: AngleUnit,
    /// Decimal places for lengths.
    pub length_decimals: u8,
    /// Decimal places for angles.
    pub angle_decimals: u8,
}

impl Default for Units {
    fn default() -> Self {
        Self {
            length: LengthUnit::Mm,
            angle: AngleUnit::Deg,
            length_decimals: 3,
            angle_decimals: 2,
        }
    }
}

impl Units {
    /// How messages write numbers for a document with these units.
    pub fn number_format(&self) -> NumberFormat {
        NumberFormat {
            length_millimetres: self.length.millimetres(),
            length_symbol: self.length.symbol(),
            length_decimals: self.length_decimals,
            angle_radians: self.angle.radians(),
            angle_symbol: self.angle.symbol(),
            angle_decimals: self.angle_decimals,
        }
    }

    /// Formats a millimetre length with these settings.
    pub fn format_length(&self, mm: f64) -> String {
        self.length.format(mm, usize::from(self.length_decimals))
    }

    /// Formats a radian angle with these settings.
    pub fn format_angle(&self, rad: f64) -> String {
        self.angle.format(rad, usize::from(self.angle_decimals))
    }
}
