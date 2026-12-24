//! Display units at the edge of the interface: the document holds millimetres
//! and radians.

use mf_doc::{AngleUnit, LengthUnit, Units};
use mf_feat::UnitKind;

/// Outside this range a fixed number of decimals cannot be read, so the value
/// is written with an exponent: a matter of the digits of an f64.
const PLAIN: std::ops::Range<f64> = 1e-3..1e9;

/// The number shown for a stored value, without a unit: at most the
/// document's decimals, trailing zeros dropped.
pub fn show(units: Units, kind: UnitKind, value: f64) -> String {
    let (shown, decimals) = match kind {
        UnitKind::Length => (units.length.from_mm(value), units.length_decimals),
        UnitKind::Angle => (units.angle.from_rad(value), units.angle_decimals),
        UnitKind::None => (value, 6),
    };
    let text = format!("{shown:.*}", usize::from(decimals));
    let text = match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.'),
        false => &text,
    };
    if text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

/// The unit written after a field.
pub fn symbol(units: Units, kind: UnitKind) -> &'static str {
    match kind {
        UnitKind::Length => units.length.symbol(),
        UnitKind::Angle => units.angle.symbol(),
        UnitKind::None => "",
    }
}

/// Reads typed text, in the document's unit unless it names another, and
/// returns the stored value.
pub fn parse(units: Units, kind: UnitKind, text: &str) -> Option<f64> {
    let text = text.trim();
    let split = text
        .rfind(|c: char| c.is_ascii_digit() || c == '.')
        .map_or(0, |at| at + 1);
    let (number, unit) = text.split_at(split);
    let number: f64 = number.trim().parse().ok()?;
    let unit = unit.trim();
    let value = match kind {
        UnitKind::Length => {
            let from = if unit.is_empty() {
                units.length
            } else {
                LengthUnit::from_symbol(unit)?
            };
            from.to_mm(number)
        }
        UnitKind::Angle => {
            let from = if unit.is_empty() {
                units.angle
            } else {
                AngleUnit::from_symbol(unit)?
            };
            from.to_rad(number)
        }
        UnitKind::None if unit.is_empty() => number,
        UnitKind::None => return None,
    };
    value.is_finite().then_some(value)
}

/// A length raised to `power` (area, volume, inertia), with its unit.
pub fn power(units: Units, mm: f64, power: u8) -> String {
    let scale = units.length.millimetres().powi(i32::from(power));
    let value = mm / scale;
    let symbol = units.length.symbol();
    let exponent = match power {
        1 => "",
        2 => "²",
        3 => "³",
        _ => "⁵",
    };
    // Large and tiny magnitudes stay readable.
    let text = if value != 0.0 && !PLAIN.contains(&value.abs()) {
        format!("{value:.6e}")
    } else {
        format!("{value:.*}", usize::from(units.length_decimals))
    };
    format!("{text} {symbol}{exponent}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_round_trip_through_display_units() {
        let mut units = Units::default();
        assert_eq!(show(units, UnitKind::Length, 10.0), "10");
        assert_eq!(parse(units, UnitKind::Length, "2.5 cm"), Some(25.0));
        assert_eq!(parse(units, UnitKind::Length, "1in"), Some(25.4));
        assert_eq!(parse(units, UnitKind::Length, "abc"), None);
        assert_eq!(parse(units, UnitKind::None, "3 mm"), None);
        units.length = LengthUnit::In;
        assert_eq!(show(units, UnitKind::Length, 25.4), "1");
        assert_eq!(parse(units, UnitKind::Length, "2"), Some(50.8));
        let quarter = parse(units, UnitKind::Angle, "90").unwrap();
        assert!((quarter - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert_eq!(power(Units::default(), 1000.0, 3), "1000.000 mm³");
    }
}
