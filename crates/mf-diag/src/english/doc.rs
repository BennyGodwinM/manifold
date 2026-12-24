//! English text of `mf-doc`: the document, its formulas and its files.

pub(super) const ENGLISH: &[(&str, &str)] = &[
    ("doc.unknown_node", "node {node} does not exist"),
    ("doc.unknown_param", "node {node} has no parameter '{name}'"),
    (
        "doc.root_immutable",
        "the root node cannot be removed, moved or suppressed",
    ),
    (
        "doc.cycle",
        "dependency cycle: node {from} would depend on node {to}, which depends on it",
    ),
    (
        "doc.has_dependents",
        "node {node} is referenced by {count} other node(s)",
    ),
    (
        "doc.referenced",
        "'{what}' is used by the formula of {users}",
    ),
    (
        "doc.invalid_move",
        "node {node} cannot be moved into its own subtree",
    ),
    ("doc.invalid_value", "invalid value: {cause}"),
    (
        "doc.out_of_range",
        "value {value} is outside the allowed range [{min}, {max}]",
    ),
    ("doc.no_limit", "no limit"),
    ("doc.aborted", "transaction aborted: {cause}"),
    ("doc.bad_section_table", "bad section table: {cause}"),
    ("doc.unsafe_path", "unsafe source path '{path}': {reason}"),
    (
        "doc.unsafe_path_node",
        "unsafe source path '{path}' on node {node}: {reason}",
    ),
    (
        "doc.instance_cycle",
        "instance {instance} puts definition {definition} inside itself",
    ),
    (
        "doc.too_many_instances",
        "product structure needs more than {limit} expansion steps",
    ),
    ("doc.io", "I/O error: {reason}"),
    ("doc.json", "JSON error: {reason}"),
    ("doc.bad_magic", "not a Manifold file (bad magic)"),
    (
        "doc.newer_container",
        "container version {found} is newer than the supported version {supported}",
    ),
    (
        "doc.unsupported_container",
        "unsupported container version {found}",
    ),
    ("doc.truncated", "file is truncated: {cause}"),
    ("doc.truncated.header", "header"),
    ("doc.truncated.table", "section table"),
    ("doc.truncated.section", "section '{tag}'"),
    ("doc.crc", "checksum mismatch in section '{tag}'"),
    (
        "doc.unknown_codec",
        "section '{tag}' uses unknown codec {codec}",
    ),
    ("doc.decompress", "section '{tag}' cannot be decompressed"),
    ("doc.duplicate_section", "duplicate section '{tag}'"),
    (
        "doc.reserved_section",
        "section '{tag}' is written by the document and cannot be supplied",
    ),
    ("doc.missing_section", "missing section '{tag}'"),
    (
        "doc.newer_schema",
        "schema version {found} is newer than the supported version {supported}",
    ),
    (
        "doc.no_migration",
        "no migration from schema version {found}",
    ),
    ("doc.invalid_document", "invalid document: {cause}"),
    // Reasons of the above.
    ("doc.value.sub_refs", "at most {limit} sub-shape references"),
    ("doc.value.not_finite", "number is not finite"),
    (
        "doc.value.points",
        "a point list holds at most {limit} points",
    ),
    (
        "doc.value.one_per_reference",
        "every sub-shape reference needs one value",
    ),
    ("doc.value.name_too_long", "sub-shape name is too long"),
    ("doc.value.limit_not_finite", "limit is not finite"),
    ("doc.value.limits", "minimum exceeds maximum"),
    (
        "doc.value.tolerance",
        "tolerances must be finite and positive",
    ),
    (
        "doc.value.formula_name",
        "the formula of {path} could not name '{name}' any more; names used in formulas must be \
         unique and without backquotes",
    ),
    ("doc.value.formula_long", "a formula would become too long"),
    (
        "doc.value.name_taken",
        "a parameter named '{name}' already exists",
    ),
    ("doc.value.ids_exhausted", "node ids are exhausted"),
    ("doc.value.id_large", "node id too large"),
    ("doc.path.relative", "path must be relative"),
    ("doc.path.control", "control character"),
    ("doc.path.leaves", "leaves the document folder"),
    ("doc.path.trailing", "name ends in a dot or space"),
    ("doc.path.device", "reserved device name"),
    ("doc.path.no_file", "names no file"),
    (
        "doc.file.journal_numbers",
        "kept journal numbers are exhausted",
    ),
    ("doc.file.no_name", "path has no file name"),
    ("doc.file.too_many_sections", "too many sections"),
    ("doc.value.point_list", "a list of at most {limit} points"),
    ("doc.value.points_long", "point list is too long"),
    ("doc.value.point_finite", "point is not finite"),
    ("doc.file.no_schema", "manifest has no schema_version"),
    ("doc.file.migration_dropped", "migration dropped '{key}'"),
    (
        "doc.file.unknown_field",
        "the file has a field '{field}' that this version does not know; it needs a newer version \
         of Manifold",
    ),
    ("doc.file.next_id", "next_id {value} is out of range"),
    ("doc.file.twice", "node {node} appears twice"),
    ("doc.file.root", "root is missing or has a parent"),
    ("doc.file.root_suppressed", "root is suppressed"),
    (
        "doc.file.child",
        "node {child} is not a proper child of {parent}",
    ),
    ("doc.file.orphans", "some nodes are not part of the tree"),
    (
        "doc.file.id_past_next",
        "next_id does not exceed node {node}",
    ),
    (
        "doc.file.repeated_param",
        "node {node} repeats parameter '{name}'",
    ),
    (
        "doc.file.missing_ref",
        "node {node} references missing {target}",
    ),
    ("doc.file.cycle", "dependencies contain a cycle"),
    (
        "doc.file.sections",
        "{count} sections; the limit is {limit}",
    ),
    ("doc.file.overlap", "section '{tag}' overlaps earlier data"),
    // Why a node was not built.
    ("doc.blocked.missing", "depends on missing node {node}"),
    ("doc.blocked.failed", "depends on failed node '{name}'"),
    (
        "doc.blocked.suppressed",
        "depends on suppressed node '{name}'",
    ),
    // Formulas.
    ("doc.formula.of", "formula of {path} ('{formula}'): {cause}"),
    ("doc.formula.cycle", "circular definition: {cycle}"),
    (
        "doc.formula.failed_dependency",
        "depends on failed parameter {path}",
    ),
    ("doc.formula.no_dimension", "the dimension no longer exists"),
    ("doc.formula.none", "there is no formula"),
    (
        "doc.formula.not_drivable",
        "this parameter cannot take a formula",
    ),
    (
        "doc.formula.below",
        "the result {value} is below the minimum {limit}",
    ),
    (
        "doc.formula.above",
        "the result {value} is above the maximum {limit}",
    ),
    ("doc.formula.text_long", "the resulting text is too long"),
    ("doc.formula.unknown_parameter", "unknown parameter {name}"),
    (
        "doc.formula.ambiguous_name",
        "{name} names more than one parameter; write more of its path",
    ),
];
