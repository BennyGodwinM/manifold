//! English text of `mf-expr`: formulas, parameters and their units.

pub(super) const ENGLISH: &[(&str, &str)] = &[
    // Reading a formula.
    ("expr.parse.at", "line {line}, column {column}: {cause}"),
    (
        "expr.parse.too_long",
        "the formula is longer than {limit} bytes",
    ),
    ("expr.parse.unmatched", "unmatched ')'"),
    (
        "expr.parse.comma",
        "unexpected ','; write decimals with '.', as in 1.5",
    ),
    (
        "expr.parse.expected_operator",
        "expected an operator or the end of the formula",
    ),
    (
        "expr.parse.too_deep",
        "the formula is nested too deeply (limit {limit})",
    ),
    ("expr.parse.wrap_not", "put 'not ...' in parentheses here"),
    (
        "expr.parse.chained",
        "comparisons cannot be chained; join them with 'and'",
    ),
    (
        "expr.parse.ends_early",
        "the formula ends where a value is expected",
    ),
    ("expr.parse.plus", "a value cannot start with '+'"),
    (
        "expr.parse.value_before",
        "expected a value before '{token}'",
    ),
    (
        "expr.parse.close",
        "expected ')' to close '(' at column {column}",
    ),
    (
        "expr.parse.close_line",
        "expected ')' to close '(' at line {line}, column {column}",
    ),
    (
        "expr.parse.close_list",
        "expected ',' or ')' to close '(' at column {column}",
    ),
    (
        "expr.parse.close_list_line",
        "expected ',' or ')' to close '(' at line {line}, column {column}",
    ),
    ("expr.parse.unknown_function", "unknown function '{name}'"),
    ("expr.parse.if_paren", "expected '(' after 'if'"),
    (
        "expr.parse.args_one",
        "{function} takes 1 argument, not {given}",
    ),
    (
        "expr.parse.args",
        "{function} takes {count} arguments, not {given}",
    ),
    (
        "expr.parse.args_least",
        "{function} takes at least {count} arguments, not {given}",
    ),
    (
        "expr.parse.args_either",
        "{function} takes {count} or {other} arguments, not {given}",
    ),
    (
        "expr.parse.not_a_unit",
        "'{name}' is not a unit; write '*' to multiply by a parameter",
    ),
    ("expr.parse.unit_range", "this unit is out of range"),
    ("expr.parse.quantity_large", "this quantity is too large"),
    (
        "expr.parse.unit_power",
        "a unit power must be from -9 to 9 and not 0",
    ),
    (
        "expr.parse.decimal_digit",
        "expected a digit after the decimal point",
    ),
    (
        "expr.parse.two_points",
        "a number can have only one decimal point",
    ),
    ("expr.parse.number_large", "this number is too large"),
    ("expr.parse.name_after_path", "expected a name after '\\'"),
    (
        "expr.parse.name_control",
        "a quoted name cannot contain line breaks or control characters",
    ),
    (
        "expr.parse.name_open",
        "expected '`' to end the quoted name",
    ),
    ("expr.parse.name_empty", "a quoted name cannot be empty"),
    ("expr.parse.text_open", "expected '\"' to end the text"),
    (
        "expr.parse.escape",
        "unknown escape; use \\\" \\\\ \\n \\r or \\t",
    ),
    ("expr.parse.use_equals", "use '==' to compare"),
    ("expr.parse.use_and", "use 'and'"),
    ("expr.parse.use_or", "use 'or'"),
    ("expr.parse.use_not", "use 'not'"),
    ("expr.parse.character", "unexpected character '{character}'"),
    // What a value is.
    ("expr.kind.number", "a number"),
    ("expr.kind.length", "a length"),
    ("expr.kind.area", "an area"),
    ("expr.kind.volume", "a volume"),
    ("expr.kind.angle", "an angle"),
    ("expr.kind.mass", "a mass"),
    ("expr.kind.time", "a time"),
    ("expr.kind.density", "a density"),
    ("expr.kind.other", "a quantity of {dimension}"),
    ("expr.kind.boolean", "a true/false value"),
    ("expr.kind.text", "text"),
    ("expr.kind.whole", "a whole number"),
    ("expr.kind.inexact", "a number too large to be exact"),
    (
        "expr.kind.fraction",
        "{value}; round it with round(), floor() or ceil()",
    ),
    // Computing a formula.
    ("expr.eval.operation", "{op}: {cause}"),
    ("expr.eval.needs_number", "needs a number, not {found}"),
    (
        "expr.eval.needs_boolean",
        "needs a true/false value, not {found}",
    ),
    ("expr.eval.combine", "cannot combine {first} and {second}"),
    ("expr.eval.compare", "cannot compare {first} with {second}"),
    ("expr.eval.if_arguments", "takes 3 arguments"),
    ("expr.eval.dimension_range", "the dimension is out of range"),
    (
        "expr.eval.exponent",
        "the exponent must be a number, not {found}",
    ),
    (
        "expr.eval.fractional_power",
        "a negative number cannot take a fractional power",
    ),
    (
        "expr.eval.power_dimension",
        "{base} to the power {power} has no whole-number dimension",
    ),
    ("expr.eval.one_argument", "needs an argument"),
    ("expr.eval.two_arguments", "needs two arguments"),
    ("expr.eval.needs", "needs {wanted}, not {found}"),
    (
        "expr.eval.needs_unit",
        "needs {wanted}, not {found}; write a unit, as in 30deg or 0.5rad",
    ),
    ("expr.eval.unit_range", "the argument must be from -1 to 1"),
    ("expr.eval.positive", "the argument must be greater than 0"),
    (
        "expr.eval.negative_root",
        "cannot take the square root of a negative value",
    ),
    ("expr.eval.no_root", "{found} has no square root"),
    (
        "expr.eval.no_direction",
        "the direction of (0, 0) is undefined",
    ),
    (
        "expr.eval.step",
        "give the step to round {found} to, as in {function}(x, 1mm)",
    ),
    ("expr.eval.if_values", "needs a condition and two values"),
    (
        "expr.eval.branches",
        "the branches give {first} and {second}",
    ),
    (
        "expr.eval.mismatch",
        "{name} expects {expected}, the formula gives {found}",
    ),
    ("expr.eval.division_by_zero", "{op}: division by zero"),
    (
        "expr.eval.not_finite",
        "{op}: the result is too large or undefined",
    ),
    (
        "expr.eval.ambiguous",
        "{written} is ambiguous: {name} is also a parameter; write {spaced} \
         to use the parameter, or rename it",
    ),
    ("expr.eval.unknown_name", "unknown parameter {name}"),
    (
        "expr.eval.failed_dependency",
        "depends on failed parameter {name}",
    ),
    ("expr.eval.cycle", "circular definition: {cycle}"),
    ("expr.eval.too_deep", "the expression is nested too deeply"),
    ("expr.eval.unknown_unit", "unknown unit {unit}"),
    // A set of parameters.
    (
        "expr.set.invalid_name",
        "\"{name}\" is not a usable parameter name",
    ),
    (
        "expr.set.duplicate",
        "a parameter named {name} already exists",
    ),
    ("expr.set.unknown", "no parameter named {name}"),
    ("expr.set.formula", "formula of {name}: {cause}"),
    ("expr.set.too_long", "formula of {name} is too long"),
];
