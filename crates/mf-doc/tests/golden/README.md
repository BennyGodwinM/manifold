# Golden files

One or more `.mfd` files per released schema version, loaded by
`tests/golden.rs` forever.

**Files here are never regenerated or edited.** A format change adds a
migration from the previous version and a new golden file for the new one; the
old files and their tests stay and must keep passing.

| File | Schema | Contents |
|---|---|---|
| `v1_part.mfd` | 1 | Part with every `Value` variant, limits, formula, hidden and suppressed nodes, ordered features |
| `v1_product.mfd` | 1 | Product with embedded sub-assemblies nested two deep and external parts |

The root `.gitattributes` marks `*.mfd` as binary.
| `v2_part_points.mfd` | 2 | Part with `Points2` and `Points3` parameters |
| `v3_part_sequence.mfd` | 3 | Part with a feature sequence: in-work object, suppressed feature, reference between features |
| `v3_product_sequence.mfd` | 3 | Product instancing a body with a feature sequence |
