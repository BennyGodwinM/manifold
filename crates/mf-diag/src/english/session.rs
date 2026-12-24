//! English text of `mf-session`: commands, documents and files.

pub(super) const ENGLISH: &[(&str, &str)] = &[
    ("session.unknown_command", "unknown command '{command}'"),
    (
        "session.bad_argument",
        "{command}: argument '{name}': {cause}",
    ),
    ("session.no_document", "no document is open"),
    ("session.unknown_document", "document {id} is not open"),
    (
        "session.unsaved",
        "'{name}' has unsaved changes; save it or close with discard",
    ),
    ("session.io", "I/O error: {reason}"),
    ("session.parameter", "parameter '{name}': {cause}"),
    ("session.at_command", "{command}: {cause}"),
    ("session.at_op", "{command}: op {index} ({op}): {cause}"),
    ("session.at_name", "'{name}': {cause}"),
    ("session.at_formula", "formula: {cause}"),
    (
        "session.not_json_object",
        "command arguments must be a JSON object",
    ),
    // Arguments of commands.
    ("session.arg.unknown", "is not an argument of this command"),
    ("session.arg.required", "is required"),
    ("session.arg.text", "must be text"),
    ("session.arg.flag", "must be true or false"),
    ("session.arg.whole", "must be a whole number"),
    ("session.arg.object", "must be an object"),
    ("session.arg.list", "must be a list"),
    ("session.arg.nodes", "must be a list of node ids"),
    ("session.arg.transform", "must be a list of 16 numbers"),
    ("session.arg.numbers", "must be {count} numbers"),
    ("session.arg.triple", "three numbers"),
    ("session.arg.large", "is too large"),
    ("session.arg.recover", "give a path, a journal, or both"),
    (
        "session.arg.dependents",
        "must be \"refuse\", \"delete\" or \"keep\"",
    ),
    (
        "session.arg.at_or_point",
        "give either 'at' [u, v] or 'point' [x, y, z]",
    ),
    ("session.arg.places_finite", "positions must be finite"),
    ("session.arg.needed", "is needed"),
    ("session.arg.type", "is not a parameter type"),
    ("session.arg.formula_value", "cannot be given with a value"),
    (
        "session.arg.param_name",
        "is another word for 'name'; give one of them",
    ),
    ("session.arg.json", "{reason}"),
    // Editing the tree.
    (
        "session.name.unusable",
        "a name must be 1 to {limit} printable characters",
    ),
    (
        "session.placement_rigid",
        "placement must be a rigid motion",
    ),
    ("session.used_by", "'{name}' is used by {users}"),
    (
        "session.cycle",
        "'{from}' cannot depend on '{to}': that is a cycle",
    ),
    (
        "session.delete.used",
        "{nodes} is used by {users}; delete those too (dependents \"delete\") or keep them with \
         missing references (dependents \"keep\")",
    ),
    (
        "session.delete.instances",
        "{instances} cannot exist without {nodes}; delete them too",
    ),
    ("session.no_parameter", "{kind} has no parameter '{name}'"),
    (
        "session.parameter_required",
        "parameter '{name}' is required",
    ),
    ("session.no_body", "there is no body; give a parent"),
    ("session.no_features", "'{name}' cannot hold features"),
    ("session.unknown_kind", "unknown feature kind '{kind}'"),
    (
        "session.use_insert_instance",
        "use product.insert_instance to add instances",
    ),
    (
        "session.use_param_create",
        "use param.create to add parameters",
    ),
    ("session.no_root", "the document has no root"),
    ("session.no_preview", "there is no preview"),
    (
        "session.order.uses",
        "'{name}' uses '{other}' and cannot come before it",
    ),
    (
        "session.not_body_feature",
        "'{name}' is not a feature of a body",
    ),
    // Holes.
    ("session.hole.unavailable", "holes are not available"),
    (
        "session.hole.no_parameter",
        "a hole has no parameter '{name}'",
    ),
    (
        "session.hole.support",
        "the support of a hole must be a planar face",
    ),
    (
        "session.hole.support_no_solid",
        "the support feature has no solid",
    ),
    // Instances.
    (
        "session.instance.product_only",
        "instances can only be added to a product",
    ),
    (
        "session.instance.no_instances",
        "'{name}' cannot hold instances",
    ),
    (
        "session.instance.not_instantiable",
        "'{name}' cannot be instantiated",
    ),
    (
        "session.instance.cycle",
        "that would put '{name}' inside itself (a cycle)",
    ),
    ("session.instance.empty_path", "the path is empty"),
    (
        "session.instance.save_first",
        "save the product before adding file references",
    ),
    (
        "session.instance.definition_or_path",
        "give either a definition or a path",
    ),
    (
        "session.instance.out_of_range",
        "placed outside the modelling range of {range} (setting model.range)",
    ),
    (
        "session.instance.no_definition",
        "{node}: its definition does not exist",
    ),
    ("session.instance.too_many", "more than {limit} shapes"),
    // Referenced files.
    (
        "session.external.save_first",
        "save the product before using referenced files",
    ),
    ("session.external.itself", "'{path}' references itself"),
    (
        "session.external.deep",
        "'{path}': references are nested too deeply",
    ),
    (
        "session.external.missing",
        "referenced file '{path}' is missing",
    ),
    ("session.external.open", "cannot open '{path}': {cause}"),
    // Files and recovery.
    (
        "session.file.no_path",
        "the document has no file yet; use save as",
    ),
    ("session.file.open", "'{path}' is open"),
    ("session.file.thumbnail", "the thumbnail is not a PNG image"),
    (
        "session.file.journal_held",
        "another instance holds the recovery journal",
    ),
    (
        "session.recover.close_first",
        "close the document before recovering it",
    ),
    (
        "session.recover.not_journal_of",
        "not a journal of '{path}'",
    ),
    ("session.recover.nothing", "nothing to recover for '{path}'"),
    ("session.recover.not_journal", "not a recovery journal"),
    (
        "session.recover.editing",
        "another instance is editing this document",
    ),
    // Parameters and formulas.
    ("session.param.untypable", "cannot be typed in"),
    ("session.param.number", "expected a number"),
    (
        "session.param.whole",
        "expected a whole number, not {value}",
    ),
    ("session.param.flag", "expected true or false"),
    ("session.param.text", "expected text"),
    (
        "session.param.name",
        "{name} is not a usable name: 1 to {limit} characters without backslashes, backquotes \
         or control characters, not starting '{member}' or '{member_name}'",
    ),
    (
        "session.param.driven",
        "'{path}' is driven by the formula '{formula}'; clear or change the formula instead",
    ),
    (
        "session.param.no_limits",
        "parameter '{name}' cannot have limits",
    ),
    (
        "session.param.comment",
        "a comment must be text of at most {limit} bytes",
    ),
    ("session.param.missing", "there is no parameter '{name}'"),
    (
        "session.param.exists",
        "a parameter named '{name}' already exists",
    ),
    (
        "session.param.clear_first",
        "'{name}' is driven by the formula '{formula}'; clear the formula first \
         (param.clear_formula) or change it",
    ),
    ("session.param.no_formula", "'{name}' has no formula"),
    (
        "session.formula.not_scalar",
        "'{name}' cannot be driven by a formula",
    ),
    (
        "session.formula.plane",
        "'{name}' cannot be driven by a formula; a formula gives one number, not a position or \
         direction: make the plane an offset plane (set 'reference' to a plane or planar face) \
         and drive 'offset'",
    ),
    (
        "session.formula.unknown_name",
        "formula: unknown name '{name}'",
    ),
    // Sketches.
    ("session.sketch.not_sketch", "'{name}' is not a sketch"),
    (
        "session.sketch.no_dimension",
        "'{name}' has no dimension {constraint}",
    ),
    (
        "session.sketch.not_dimension",
        "constraint {id} is not a dimension",
    ),
    (
        "session.sketch.not_a_dimension",
        "that constraint is not a dimension",
    ),
    (
        "session.sketch.reference_driven",
        "a reference dimension cannot be driven",
    ),
    (
        "session.sketch.dimension_no_formula",
        "dimension {id} has no formula",
    ),
    (
        "session.sketch.name_number",
        "a dimension name cannot be a number",
    ),
    (
        "session.sketch.name_taken",
        "another dimension is named '{name}'",
    ),
    (
        "session.sketch.too_many_ops",
        "{command}: at most {limit} operations",
    ),
    ("session.sketch.number_range", "a number is out of range"),
    (
        "session.sketch.out_of_range",
        "the sketch would reach outside the modelling range of {range} (setting model.range)",
    ),
    (
        "session.sketch.too_many_entities",
        "a sketch may hold {limit} entities",
    ),
    (
        "session.sketch.driven",
        "dimension {id} is driven by the formula '{formula}'; clear it first",
    ),
    (
        "session.sketch.used",
        "dimension {id} of '{name}' is used by the formula of {users}",
    ),
    (
        "session.sketch.under",
        "under-constrained: {count} degrees of freedom",
    ),
    (
        "session.sketch.support_missing",
        "the support of '{name}' is missing",
    ),
    // Measuring and showing.
    (
        "session.measure.too_large",
        "the definition is too large to measure",
    ),
    (
        "session.measure.own_file",
        "measure '{name}' in its own file",
    ),
    (
        "session.measure.shape",
        "a referenced shape could not be built",
    ),
    (
        "session.measure.no_solid",
        "'{name}' has no solid to measure",
    ),
    (
        "session.measure.placement",
        "'{name}': a placement is not rigid",
    ),
    (
        "session.measure.failed",
        "'{name}': it could not be measured ({reason})",
    ),
    ("session.no_solid", "'{name}' has no solid"),
    ("session.no_face", "no face there"),
    ("session.face_unnamed", "that face cannot be referred to"),
    ("session.on_target", "on '{name}' {cause}"),
    ("session.stress.detail", "detail must be 1 to {limit}"),
    (
        "session.stress.size",
        "need 1 to {shapes} shapes and at most {instances} instances",
    ),
    // Steps of the undo history; the history keeps the words after "undo.",
    // with spaces for the underscores.
    ("undo.check_formula", "check formula"),
    ("undo.clear_formula", "clear formula"),
    ("undo.create_parameter", "create parameter"),
    ("undo.define_in_work", "define in work"),
    ("undo.delete", "delete"),
    ("undo.delete_parameter", "delete parameter"),
    ("undo.edit_parameter", "edit parameter"),
    ("undo.edit_sketch", "edit sketch"),
    ("undo.hole", "hole"),
    ("undo.insert", "insert"),
    ("undo.insert_instance", "insert instance"),
    ("undo.name_dimension", "name dimension"),
    ("undo.rename", "rename"),
    ("undo.rename_parameter", "rename parameter"),
    ("undo.reorder", "reorder"),
    ("undo.set_formula", "set formula"),
    ("undo.set_parameter", "set parameter"),
    ("undo.suppress", "suppress"),
    ("undo.upgrade", "upgrade"),
    ("undo.visibility", "visibility"),
    // A node error that was read back from a file.
    ("node.error", "{text}"),
];
