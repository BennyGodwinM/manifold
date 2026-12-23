//! English text of Part Design: picking, panel references and formulas, and
//! the parameters and relations of the tree.

const ENGLISH: &[(&str, &str)] = &[
    ("pick.edge", "edge of {faces}"),
    ("pick.vertex", "corner of {faces}"),
    ("pick.prompt.selected", "Selected {name}"),
    (
        "pick.prompt.hover",
        "{name}: Enter selects, Shift+Enter adds, arrows step, Esc ends",
    ),
    (
        "pick.prompt.kept",
        "Selected {name}. Arrows step on, Esc ends",
    ),
    ("pick.error.nothing", "There is no element to highlight"),
    ("pick.error.not_flat", "A sketch needs a flat face"),
    ("pick.filter.label", "Selection filter"),
    ("pick.filter.faces", "Faces"),
    ("pick.filter.edges", "Edges"),
    ("pick.filter.vertices", "Vertices"),
    ("pick.filter.features", "Features"),
    (
        "pick.filter.products",
        "Picking faces, edges and vertices in products comes with the Assembly workbench",
    ),
    (
        "panel.error.own_element",
        "That element is made by this feature; pick one of the solid before it",
    ),
    (
        "panel.error.not_taken",
        "No field of this panel takes that element",
    ),
    ("panel.formula.edit", "Edit formula"),
    ("panel.formula.clear", "Clear formula"),
    ("panel.formula.button", "Formula for {name}"),
    ("panel.ref.empty", "Pick in view or tree"),
    ("panel.ref.field", "{name}: {value}"),
    ("panel.ref.count", "{count} picked"),
    ("panel.ref.axis", "{axis} axis"),
    ("panel.ref.axis_back", "{axis} axis, reversed"),
    ("panel.ref.remove", "Remove"),
    ("panel.ref.remove_name", "Remove {value}"),
    ("panel.ref.new_sketch", "New sketch"),
    ("panel.ref.thickness", "Thickness of {name} ({unit})"),
    (
        "panel.loops.hint",
        "Curve numbers that pick which profiles to sweep; empty sweeps all.",
    ),
    ("panel.axis.line", "Line #{id}"),
    ("panel.axis.construction", "Line #{id} (construction)"),
    ("panel.axis.none", "Sketch line\u{2026}"),
    ("panel.axis.name", "Axis sketch line: {value}"),
    ("tree.relations", "Relations"),
    ("tree.menu.new_parameter", "New parameter"),
    ("tree.menu.clear_formula", "Clear formula"),
    ("knowledge.default_name", "Parameter"),
    ("knowledge.new_title", "New Parameter"),
    ("knowledge.name", "Name"),
    ("knowledge.type", "Type"),
    ("knowledge.value", "Value or formula"),
    ("knowledge.hint", "Start with = to type a formula."),
    ("knowledge.error.gone", "There is no parameter '{name}'"),
    ("knowledge.type.length", "Length"),
    ("knowledge.type.angle", "Angle"),
    ("knowledge.type.real", "Real"),
    ("knowledge.type.integer", "Integer"),
    ("knowledge.type.boolean", "Boolean"),
    ("knowledge.type.string", "Text"),
    ("knowledge.type.mass", "Mass"),
    ("knowledge.type.area", "Area"),
    ("knowledge.type.volume", "Volume"),
    ("knowledge.type.density", "Density"),
];

pub fn register() {
    mf_diag::i18n::register(ENGLISH);
}
