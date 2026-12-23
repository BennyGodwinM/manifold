//! The unit table (data, extensible by the caller) and resolved units.

use crate::dimension::Dimension;
use std::f64::consts::PI;

/// Symbol, size in internal units, dimension.
const DEFAULT_UNITS: &[(&str, f64, Dimension)] = &[
    ("mm", 1.0, Dimension::LENGTH),
    ("cm", 10.0, Dimension::LENGTH),
    ("m", 1000.0, Dimension::LENGTH),
    ("um", 0.001, Dimension::LENGTH),
    ("µm", 0.001, Dimension::LENGTH),
    ("in", 25.4, Dimension::LENGTH),
    ("ft", 304.8, Dimension::LENGTH),
    ("rad", 1.0, Dimension::ANGLE),
    ("deg", PI / 180.0, Dimension::ANGLE),
    ("grad", PI / 200.0, Dimension::ANGLE),
    ("turn", 2.0 * PI, Dimension::ANGLE),
    ("kg", 1.0, Dimension::MASS),
    ("g", 0.001, Dimension::MASS),
    ("t", 1000.0, Dimension::MASS),
    ("lb", 0.453_592_37, Dimension::MASS),
    ("s", 1.0, Dimension::TIME),
    ("min", 60.0, Dimension::TIME),
    ("h", 3600.0, Dimension::TIME),
];

/// Words that can never be unit symbols.
pub(crate) const KEYWORDS: [&str; 8] = ["and", "or", "not", "true", "false", "if", "pi", "e"];

/// One named unit.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitDef {
    /// Symbol written after a number; letters only.
    pub symbol: String,
    /// Internal units (mm, rad, kg, s) in one of this unit.
    pub factor: f64,
    /// What the unit measures.
    pub dimension: Dimension,
}

/// The units a parser accepts.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitTable {
    units: Vec<UnitDef>,
}

impl Default for UnitTable {
    fn default() -> Self {
        let units = DEFAULT_UNITS
            .iter()
            .map(|&(symbol, factor, dimension)| UnitDef {
                symbol: symbol.to_owned(),
                factor,
                dimension,
            })
            .collect();
        Self { units }
    }
}

impl UnitTable {
    /// Adds or replaces a unit. Returns false, changing nothing, if the symbol is
    /// not all letters, is a keyword, or the factor is not a positive number.
    pub fn define(&mut self, def: UnitDef) -> bool {
        let valid = !def.symbol.is_empty()
            && def.symbol.chars().all(char::is_alphabetic)
            && !KEYWORDS.contains(&def.symbol.as_str())
            && def.factor.is_finite()
            && def.factor > 0.0;
        if valid {
            self.units.retain(|u| u.symbol != def.symbol);
            self.units.push(def);
        }
        valid
    }

    /// The unit with this symbol.
    pub fn get(&self, symbol: &str) -> Option<&UnitDef> {
        self.units.iter().find(|u| u.symbol == symbol)
    }

    /// Every unit, in definition order.
    pub fn units(&self) -> &[UnitDef] {
        &self.units
    }
}

/// A resolved, possibly compound unit such as `kg/m^3`.
#[derive(Debug, Clone, PartialEq)]
pub struct Unit {
    /// Symbols with their signed powers, in written order.
    pub parts: Vec<(String, i8)>,
    /// Internal units in one of this unit.
    pub factor: f64,
    /// Combined dimension.
    pub dimension: Dimension,
}

impl Unit {
    /// Parameter names this unit could be mistaken for, with the index of the
    /// part. The first symbol follows its number and cannot be one; a later `s`
    /// to the power 2 matches both `s` and `s2`.
    pub(crate) fn shadow_names(&self) -> impl Iterator<Item = (usize, String)> + '_ {
        self.parts
            .iter()
            .enumerate()
            .skip(1)
            .flat_map(|(at, (symbol, power))| {
                let power = power.unsigned_abs();
                let digits = (power > 1).then(|| (at, format!("{symbol}{power}")));
                std::iter::once((at, symbol.clone())).chain(digits)
            })
    }

    /// Combines `(symbol, power)` pairs; `None` for an unknown symbol, no parts,
    /// or a result out of range.
    pub fn resolve(parts: Vec<(String, i8)>, table: &UnitTable) -> Option<Unit> {
        if parts.is_empty() {
            return None;
        }
        let mut factor = 1.0;
        let mut dimension = Dimension::NONE;
        for (symbol, power) in &parts {
            let def = table.get(symbol)?;
            factor *= def.factor.powi(i32::from(*power));
            let scaled = def.dimension.power(f64::from(*power), 0.0)?;
            dimension = dimension.product(scaled)?;
        }
        (factor.is_finite() && factor > 0.0).then_some(Unit {
            parts,
            factor,
            dimension,
        })
    }
}

impl std::fmt::Display for Unit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (index, (symbol, power)) in self.parts.iter().enumerate() {
            let shown = match index {
                0 => *power,
                _ => {
                    f.write_str(if *power < 0 { "/" } else { "*" })?;
                    power.saturating_abs()
                }
            };
            f.write_str(symbol)?;
            if shown != 1 {
                write!(f, "^{shown}")?;
            }
        }
        Ok(())
    }
}
